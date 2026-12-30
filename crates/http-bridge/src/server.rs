//! Loopback HTTP/1.1 server bridge for `packages/http`.
//!
//! Design invariants:
//! - Binds strictly to `127.0.0.1:<port>` (loopback-only default).
//! - Enforces a strict 1 MiB request body limit and bounded pending queue (256 requests).
//! - Zero hardcoded Rust routes: every request is delivered to Kurumi's main-thread router
//!   and answered via `http_server_respond`.
//! - Clean shutdown via `http_server_stop` with active handle tracking for safe `dlclose`.

use std::{
    collections::{HashMap, VecDeque},
    sync::{
        Arc, Condvar, Mutex, OnceLock,
        atomic::{AtomicI64, Ordering},
    },
    time::{Duration, Instant},
};

use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    runtime::Runtime,
    sync::oneshot,
};

const MAX_REQ_BYTES: usize = 1024 * 1024;
const MAX_PENDING_REQS: usize = 256;

struct PendingReq {
    id: i64,
    method: String,
    path: String,
    query: String,
    body: String,
}

type ResponseTx = oneshot::Sender<(u16, String, String)>;

struct ServerState {
    queue: Mutex<VecDeque<PendingReq>>,
    ready: Condvar,
    responders: Mutex<HashMap<i64, ResponseTx>>,
    next_req_id: AtomicI64,
    shutdown: Mutex<Option<oneshot::Sender<()>>>,
    runtime: Mutex<Option<Runtime>>,
    active_tasks: Mutex<usize>,
    drained: Condvar,
}

struct ActiveTask {
    state: Arc<ServerState>,
}

impl Drop for ActiveTask {
    fn drop(&mut self) {
        if let Ok(mut active) = self.state.active_tasks.lock() {
            *active = active.saturating_sub(1);
            self.state.drained.notify_all();
        }
    }
}

fn track_task(state: &Arc<ServerState>) -> Result<ActiveTask, String> {
    let mut active = state
        .active_tasks
        .lock()
        .map_err(|_| "server task lock poisoned".to_string())?;
    *active += 1;
    Ok(ActiveTask {
        state: Arc::clone(state),
    })
}

struct Registry {
    next_handle: AtomicI64,
    servers: Mutex<HashMap<i64, Arc<ServerState>>>,
}

fn registry() -> &'static Registry {
    static REG: OnceLock<Registry> = OnceLock::new();
    REG.get_or_init(|| Registry {
        next_handle: AtomicI64::new(1),
        servers: Mutex::new(HashMap::new()),
    })
}

pub fn active_server_count() -> i64 {
    registry()
        .servers
        .lock()
        .map(|m| m.len() as i64)
        .unwrap_or(0)
}

fn sanitize_content_type(raw: &str) -> String {
    let trimmed = raw.trim();
    let valid = !trimmed.is_empty()
        && trimmed.len() <= 256
        && trimmed.bytes().all(|b| (0x20..=0x7e).contains(&b));
    if valid {
        trimmed.to_string()
    } else {
        "text/plain; charset=utf-8".to_string()
    }
}

fn parse_http_request(raw: &[u8]) -> Option<(String, String, String, String)> {
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = std::str::from_utf8(&raw[..split]).ok()?;
    let mut lines = head.lines();
    let req_line = lines.next()?;
    let mut parts = req_line.split_whitespace();
    let method = parts.next()?.to_string();
    let target = parts.next()?;
    let (path, query) = match target.split_once('?') {
        Some((p, q)) => (p.to_string(), q.to_string()),
        None => (target.to_string(), String::new()),
    };
    let mut content_len: Option<usize> = None;
    for line in lines {
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        let key = k.trim();
        let value = v.trim();
        if key.eq_ignore_ascii_case("transfer-encoding") {
            // Chunked request bodies are not supported; reject them explicitly instead
            // of silently treating the body as empty.
            return None;
        }
        if key.eq_ignore_ascii_case("content-length") {
            let parsed = value.parse::<usize>().ok()?;
            if let Some(existing) = content_len
                && existing != parsed
            {
                return None;
            }
            content_len = Some(parsed);
        }
    }
    let content_len = content_len.unwrap_or(0);
    let body_start = split + 4;
    let body_end = (body_start + content_len).min(raw.len());
    let body = String::from_utf8_lossy(&raw[body_start..body_end]).to_string();
    Some((method, path, query, body))
}

pub fn start_server(port: i64) -> Result<Vec<u8>, String> {
    if !(0..=65535).contains(&port) {
        return Err("server port must be in 0..=65535".to_string());
    }
    let bind_addr = format!("127.0.0.1:{port}");
    let rt = crate::build_runtime()?;
    let listener = rt
        .block_on(TcpListener::bind(&bind_addr))
        .map_err(|e| format!("failed to bind {bind_addr}: {e}"))?;
    let bound_port = listener
        .local_addr()
        .map_err(|e| format!("cannot inspect bound address: {e}"))?
        .port();

    let (sd_tx, mut sd_rx) = oneshot::channel::<()>();
    let state = Arc::new(ServerState {
        queue: Mutex::new(VecDeque::new()),
        ready: Condvar::new(),
        responders: Mutex::new(HashMap::new()),
        next_req_id: AtomicI64::new(1),
        shutdown: Mutex::new(Some(sd_tx)),
        runtime: Mutex::new(Some(rt)),
        active_tasks: Mutex::new(0),
        drained: Condvar::new(),
    });

    let handle = registry().next_handle.fetch_add(1, Ordering::Relaxed);
    registry()
        .servers
        .lock()
        .map_err(|_| "server registry lock poisoned".to_string())?
        .insert(handle, Arc::clone(&state));

    let rt_handle = state
        .runtime
        .lock()
        .map_err(|_| "server runtime lock poisoned".to_string())?
        .as_ref()
        .ok_or_else(|| "server runtime already stopped".to_string())?
        .handle()
        .clone();
    let accept_state = Arc::clone(&state);
    let accept_guard = track_task(&accept_state)?;
    rt_handle.spawn(async move {
        let _accept_guard = accept_guard;
        loop {
            if sd_rx.try_recv().is_ok() {
                break;
            }
            let accepted = match tokio::time::timeout(Duration::from_millis(50), listener.accept())
                .await
            {
                Ok(res) => res,
                Err(_) => continue,
            };
            let Ok((mut stream, _)) = accepted else {
                break;
            };
            let st = Arc::clone(&accept_state);
            let Ok(conn_guard) = track_task(&accept_state) else {
                break;
            };
            tokio::spawn(async move {
                let _conn_guard = conn_guard;
                let mut buf = Vec::with_capacity(4096);
                let mut tmp = [0u8; 4096];
                let mut expected_total: Option<usize> = None;
                while buf.len() < MAX_REQ_BYTES {
                    let Ok(Ok(n)) =
                        tokio::time::timeout(Duration::from_secs(5), stream.read(&mut tmp)).await
                    else {
                        break;
                    };
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&tmp[..n]);
                    if expected_total.is_none()
                        && let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n")
                    {
                        let head = String::from_utf8_lossy(&buf[..pos]);
                        let cl = head
                            .lines()
                            .find_map(|l| {
                                let (k, v) = l.split_once(':')?;
                                k.eq_ignore_ascii_case("content-length")
                                    .then(|| v.trim().parse::<usize>().ok())
                                    .flatten()
                            })
                            .unwrap_or(0);
                        if pos + 4 + cl > MAX_REQ_BYTES {
                            let _ = stream
                                .write_all(b"HTTP/1.1 413 Payload Too Large\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                                .await;
                            return;
                        }
                        expected_total = Some(pos + 4 + cl);
                    }
                    if let Some(tot) = expected_total
                        && buf.len() >= tot
                    {
                        break;
                    }
                }

                let Some((method, path, query, body)) = parse_http_request(&buf) else {
                    let _ = stream
                        .write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                        .await;
                    return;
                };

                let req_id = st.next_req_id.fetch_add(1, Ordering::Relaxed);
                let (resp_tx, resp_rx) = oneshot::channel();
                let queued = {
                    let Ok(mut q) = st.queue.lock() else {
                        return;
                    };
                    if q.len() >= MAX_PENDING_REQS {
                        false
                    } else {
                        if let Ok(mut rm) = st.responders.lock() {
                            rm.insert(req_id, resp_tx);
                        }
                        q.push_back(PendingReq {
                            id: req_id,
                            method,
                            path,
                            query,
                            body,
                        });
                        st.ready.notify_one();
                        true
                    }
                };
                if !queued {
                    let _ = stream
                        .write_all(b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                        .await;
                    return;
                }

                let response = tokio::time::timeout(Duration::from_secs(30), resp_rx).await;
                if !matches!(&response, Ok(Ok(_)))
                    && let Ok(mut rm) = st.responders.lock()
                {
                    rm.remove(&req_id);
                }
                let (status, ct, resp_body) = match response {
                    Ok(Ok(r)) => r,
                    _ => (504, "text/plain".to_string(), "handler timeout".to_string()),
                };
                let reason = match status {
                    200 => "OK",
                    201 => "Created",
                    204 => "No Content",
                    400 => "Bad Request",
                    404 => "Not Found",
                    405 => "Method Not Allowed",
                    500 => "Internal Server Error",
                    _ => "OK",
                };
                let safe_ct = sanitize_content_type(&ct);
                let reply = format!(
                    "HTTP/1.1 {status} {reason}\r\nContent-Type: {safe_ct}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp_body}",
                    resp_body.len()
                );
                let _ = stream.write_all(reply.as_bytes()).await;
            });
        }
    });

    Ok(serde_json::json!({
        "handle": handle,
        "port": bound_port,
    })
    .to_string()
    .into_bytes())
}

pub fn poll_request(handle: i64, timeout_ms: i64) -> Result<Vec<u8>, String> {
    let state = registry()
        .servers
        .lock()
        .map_err(|_| "server registry lock poisoned".to_string())?
        .get(&handle)
        .cloned()
        .ok_or_else(|| "invalid http server handle".to_string())?;

    let wait = Duration::from_millis(timeout_ms.clamp(0, 60_000) as u64);
    let mut guard = state
        .queue
        .lock()
        .map_err(|_| "server queue lock poisoned".to_string())?;
    if guard.is_empty() && !wait.is_zero() {
        let (g, _) = state
            .ready
            .wait_timeout(guard, wait)
            .map_err(|_| "server condvar poisoned".to_string())?;
        guard = g;
    }
    let Some(req) = guard.pop_front() else {
        return Ok(Vec::new());
    };
    Ok(serde_json::json!({
        "id": req.id,
        "method": req.method,
        "path": req.path,
        "query": req.query,
        "body": req.body,
    })
    .to_string()
    .into_bytes())
}

pub fn respond_request(handle: i64, req_id: i64, resp_json: &str) -> Result<Vec<u8>, String> {
    let state = registry()
        .servers
        .lock()
        .map_err(|_| "server registry lock poisoned".to_string())?
        .get(&handle)
        .cloned()
        .ok_or_else(|| "invalid http server handle".to_string())?;

    let v: serde_json::Value =
        serde_json::from_str(resp_json).map_err(|e| format!("invalid response JSON: {e}"))?;
    let status = v
        .get("status")
        .and_then(|x| x.as_u64())
        .filter(|s| (100..=599).contains(s))
        .unwrap_or(200) as u16;
    let ct = sanitize_content_type(
        v.get("content_type")
            .and_then(|x| x.as_str())
            .unwrap_or("text/plain; charset=utf-8"),
    );
    let body = v
        .get("body")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();

    let tx = state
        .responders
        .lock()
        .map_err(|_| "responder map poisoned".to_string())?
        .remove(&req_id);
    if let Some(tx) = tx {
        let _ = tx.send((status, ct, body));
    }
    Ok(b"ok".to_vec())
}

pub fn stop_server(handle: i64) -> Result<Vec<u8>, String> {
    let state = registry()
        .servers
        .lock()
        .map_err(|_| "server registry lock poisoned".to_string())?
        .get(&handle)
        .cloned()
        .ok_or_else(|| "invalid http server handle".to_string())?;
    if let Ok(mut sd) = state.shutdown.lock()
        && let Some(tx) = sd.take()
    {
        let _ = tx.send(());
    }
    state.ready.notify_all();
    // Wake any in-flight request waiters so their connection tasks can finish
    // writing (or fail) instead of waiting for the full handler timeout.
    if let Ok(mut rm) = state.responders.lock() {
        rm.clear();
    }
    // Wait for the accept loop and connection tasks to drain before dropping the
    // runtime; dropping it earlier aborts in-flight response writes.
    let deadline = Instant::now() + Duration::from_secs(5);
    {
        let mut active = state
            .active_tasks
            .lock()
            .map_err(|_| "server task lock poisoned".to_string())?;
        while *active > 0 {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                break;
            }
            let (next, _) = state
                .drained
                .wait_timeout(active, remaining)
                .map_err(|_| "server drain lock poisoned".to_string())?;
            active = next;
        }
    }
    // Shut down this server's runtime on the caller thread and wait for its
    // worker threads/tasks to finish before reporting the handle as released.
    let runtime = state
        .runtime
        .lock()
        .map_err(|_| "server runtime lock poisoned".to_string())?
        .take();
    if let Some(rt) = runtime {
        drop(rt);
    }
    registry()
        .servers
        .lock()
        .map_err(|_| "server registry lock poisoned".to_string())?
        .remove(&handle);
    Ok(b"ok".to_vec())
}

#[cfg(test)]
mod tests {
    use super::parse_http_request;

    #[test]
    fn rejects_transfer_encoding_and_conflicting_content_length() {
        let chunked =
            b"POST /x HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n0\r\n\r\n";
        assert!(parse_http_request(chunked).is_none());
        let lower = b"POST /x HTTP/1.1\r\ntransfer-encoding: chunked\r\n\r\n";
        assert!(parse_http_request(lower).is_none());
        let conflict = b"POST /x HTTP/1.1\r\nContent-Length: 1\r\nContent-Length: 2\r\n\r\na";
        assert!(parse_http_request(conflict).is_none());
        let invalid = b"POST /x HTTP/1.1\r\nContent-Length: nope\r\n\r\n";
        assert!(parse_http_request(invalid).is_none());
    }

    #[test]
    fn parses_plain_content_length_request() {
        let raw = b"POST /echo?q=1 HTTP/1.1\r\nContent-Length: 5\r\n\r\nhello";
        let (method, path, query, body) = parse_http_request(raw).unwrap();
        assert_eq!(method, "POST");
        assert_eq!(path, "/echo");
        assert_eq!(query, "q=1");
        assert_eq!(body, "hello");
    }
}
