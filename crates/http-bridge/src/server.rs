//! Loopback HTTP/1.1 server bridge for `packages/http`.
//!
//! Design invariants:
//! - Binds strictly to `127.0.0.1:<port>` (loopback-only default).
//! - Enforces a strict 1 MiB request body limit and bounded pending queue (256 requests).
//! - Zero hardcoded Rust routes: every request is delivered to Kurumi's main-thread router
//!   and answered via `http_server_respond`.
//! - Clean shutdown via `http_server_stop` with active handle tracking for safe `dlclose`.

use std::{
    collections::{BTreeMap, HashMap, VecDeque},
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
    headers: BTreeMap<String, String>,
    query_params: BTreeMap<String, String>,
    body: String,
}

enum Body {
    Fixed(String),
    Stream(tokio::sync::mpsc::Receiver<String>),
}
type ResponseTx = oneshot::Sender<(u16, String, Body)>;

struct ServerState {
    queue: Mutex<VecDeque<PendingReq>>,
    ready: Condvar,
    writers: Mutex<HashMap<i64, tokio::sync::mpsc::Sender<String>>>,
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

const MAX_HEAD: usize = 32 * 1024;

fn parse_head(raw: &[u8]) -> Result<(PendingReq, usize, usize), u16> {
    let mut slots = [httparse::EMPTY_HEADER; 128];
    let mut request = httparse::Request::new(&mut slots);
    let httparse::Status::Complete(start) = request.parse(raw).map_err(|_| 400u16)? else {
        return Err(400);
    };
    if start > MAX_HEAD {
        return Err(413);
    }
    let target = request.path.ok_or(400u16)?;
    if !target.starts_with('/') || target.contains('#') {
        return Err(400);
    }
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let mut length = None;
    let mut headers = BTreeMap::new();
    for header in request.headers {
        let key = header.name.to_ascii_lowercase();
        let value = std::str::from_utf8(header.value)
            .map_err(|_| 400u16)?
            .trim();
        if key == "transfer-encoding" {
            return Err(400);
        }
        if key == "content-length" {
            if length.is_some() || !value.bytes().all(|b| b.is_ascii_digit()) {
                return Err(400);
            }
            length = Some(value.parse::<usize>().map_err(|_| 400u16)?);
        }
        headers.entry(key).or_insert_with(|| value.to_owned());
    }
    let count = length.unwrap_or(0);
    if count > MAX_REQ_BYTES {
        return Err(413);
    }
    let mut query_params = BTreeMap::new();
    for (name, value) in url::form_urlencoded::parse(query.as_bytes()) {
        query_params
            .entry(name.into_owned())
            .or_insert_with(|| value.into_owned());
    }
    Ok((
        PendingReq {
            id: 0,
            method: request.method.ok_or(400u16)?.to_owned(),
            path: path.to_owned(),
            query: query.to_owned(),
            headers,
            query_params,
            body: String::new(),
        },
        start,
        count,
    ))
}

async fn read_request(stream: &mut crate::transport::Stream) -> Result<PendingReq, u16> {
    let mut raw = Vec::with_capacity(4096);
    let mut chunk = [0; 4096];
    loop {
        let previous = raw.len();
        let n = stream.read(&mut chunk).await.map_err(|_| 400u16)?;
        if n == 0 {
            return Err(400);
        }
        raw.extend_from_slice(&chunk[..n]);
        if raw[previous.saturating_sub(3)..]
            .windows(4)
            .any(|w| w == b"\r\n\r\n")
        {
            break;
        }
        if raw.len() >= MAX_HEAD {
            return Err(413);
        }
    }
    let (mut request, start, count) = parse_head(&raw)?;
    let received = raw.len();
    raw.resize(start + count, 0);
    if received < raw.len() {
        stream
            .read_exact(&mut raw[received..])
            .await
            .map_err(|_| 400u16)?;
    }
    request.body = String::from_utf8(raw.split_off(start)).map_err(|_| 400u16)?;
    Ok(request)
}

pub fn start_server(port: i64) -> Result<Vec<u8>, String> {
    listen(port, None)
}

pub fn listen(port: i64, tls: Option<tokio_rustls::TlsAcceptor>) -> Result<Vec<u8>, String> {
    static SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(16);
    let slot = SLOTS.try_acquire().map_err(|_| "too many HTTP listeners")?;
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
        writers: Mutex::new(HashMap::new()),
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
        let _slot=slot;
        let _accept_guard = accept_guard;
        let permits = Arc::new(tokio::sync::Semaphore::new(MAX_PENDING_REQS));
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
            let Ok((stream, _)) = accepted else {
                break;
            };
            let Ok(permit) = Arc::clone(&permits).try_acquire_owned() else {
                // Bound slow readers before allocating request buffers.
                drop(stream);
                continue;
            };
            let st = Arc::clone(&accept_state);
            let Ok(conn_guard) = track_task(&accept_state) else {
                break;
            };
            let tls=tls.clone();
            tokio::spawn(async move {
                let _conn_guard = conn_guard;
                let _permit = permit;
                let Ok(mut stream)=crate::transport::accept(stream,tls).await else{return};
                let read = tokio::time::timeout(Duration::from_secs(5), read_request(&mut stream));
                let mut request = match read.await {
                    Ok(Ok(req)) => req,
                    failure => {
                        let status = match failure {
                            Err(_) => "408 Request Timeout",
                            Ok(Err(413)) => "413 Payload Too Large",
                            _ => "400 Bad Request",
                        };
                        let reply = format!(
                            "HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        );
                        let _ = stream.write_all(reply.as_bytes()).await;
                        return;
                    }
                };
                let req_id = st.next_req_id.fetch_add(1, Ordering::Relaxed);
                let (resp_tx, resp_rx) = oneshot::channel();
                let queued = {
                    let Ok(mut q) = st.queue.lock() else {
                        return;
                    };
                    if q.len() >= MAX_PENDING_REQS || st.shutdown.lock().map_or(true,|sd|sd.is_none()) {
                        false
                    } else {
                        if let Ok(mut rm) = st.responders.lock() {
                            rm.insert(req_id, resp_tx);
                        }
                        request.id=req_id;
                        q.push_back(request);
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
                if !matches!(&response, Ok(Ok(_))) {
                    if let Ok(mut queue)=st.queue.lock(){queue.retain(|r|r.id!=req_id);}
                    if let Ok(mut rm)=st.responders.lock(){rm.remove(&req_id);}
                }
                let (status,ct,body)=response.ok().and_then(Result::ok).unwrap_or_else(||(504,"text/plain".into(),Body::Fixed("handler timeout".into())));
                let _=send_response(&mut stream,status,&ct,body).await;
                if let Ok(mut writers)=st.writers.lock(){writers.remove(&req_id);}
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
        "headers":serde_json::to_string(&req.headers).map_err(|_|"cannot encode request headers")?,
        "query_params":serde_json::to_string(&req.query_params).map_err(|_|"cannot encode query")?,
        "body": req.body,
    })
    .to_string()
    .into_bytes())
}

pub fn stream_write(handle: i64, request: i64, chunk: Option<&str>) -> Result<Vec<u8>, String> {
    let state = registry()
        .servers
        .lock()
        .map_err(|_| "server registry lock poisoned")?
        .get(&handle)
        .cloned()
        .ok_or("invalid HTTP server")?;
    let mut writers = state
        .writers
        .lock()
        .map_err(|_| "stream registry poisoned")?;
    if let Some(chunk) = chunk {
        if chunk.is_empty() || chunk.len() > 65536 {
            return Err("stream chunks must contain 1 to 65536 bytes".into());
        }
        writers
            .get(&request)
            .ok_or("stream already closed")?
            .try_send(chunk.to_owned())
            .map_err(|e| match e {
                tokio::sync::mpsc::error::TrySendError::Full(_) => {
                    "stream backpressure: retry after reading"
                }
                tokio::sync::mpsc::error::TrySendError::Closed(_) => "stream disconnected",
            })?;
    } else {
        writers.remove(&request).ok_or("stream already closed")?;
    }
    Ok(b"ok".to_vec())
}

// HTTP/1.1 close-delimited streaming. A bounded channel decouples the SDK producer
// from slow readers. Closing the sender drains queued chunks before TLS shutdown.
async fn send_response(
    stream: &mut crate::transport::Stream,
    status: u16,
    ct: &str,
    body: Body,
) -> std::io::Result<()> {
    use tokio::time::timeout;
    let reason = http::StatusCode::from_u16(status)
        .ok()
        .and_then(|s| s.canonical_reason())
        .unwrap_or("Unknown");
    let length = match &body {
        Body::Fixed(s) => format!("Content-Length: {}\r\n", s.len()),
        Body::Stream(_) => String::new(),
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {ct}\r\n{length}Connection: close\r\n\r\n"
    );
    let limit = Duration::from_secs(5);
    timeout(limit, stream.write_all(head.as_bytes())).await??;
    match body {
        Body::Fixed(s) => timeout(limit, stream.write_all(s.as_bytes())).await??,
        Body::Stream(mut rx) => {
            timeout(limit, stream.flush()).await??;
            while let Some(chunk) = timeout(Duration::from_secs(30), rx.recv()).await? {
                timeout(limit, async {
                    stream.write_all(chunk.as_bytes()).await?;
                    stream.flush().await
                })
                .await??;
            }
        }
    }
    timeout(limit, stream.shutdown()).await?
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

    let streaming = v["stream"] == true;
    if streaming && (status < 200 || matches!(status, 204 | 205 | 304)) {
        return Err("status does not allow a stream".into());
    }
    let tx = state
        .responders
        .lock()
        .map_err(|_| "responder map poisoned".to_string())?
        .remove(&req_id);
    let tx = tx.ok_or("request expired or already answered")?;
    if streaming {
        let (writer, reader) = tokio::sync::mpsc::channel(8);
        let mut writers = state
            .writers
            .lock()
            .map_err(|_| "stream registry poisoned")?;
        if state.shutdown.lock().map_or(true, |sd| sd.is_none()) {
            return Err("server closing".into());
        }
        tx.send((status, ct, Body::Stream(reader)))
            .map_err(|_| "request expired")?;
        writers.insert(req_id, writer);
    } else {
        tx.send((status, ct, Body::Fixed(body)))
            .map_err(|_| "request expired")?;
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
    if let Ok(mut writers) = state.writers.lock() {
        writers.clear();
    }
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
    use super::parse_head;
    fn parse_http_request(raw: &[u8]) -> Option<(String, String, String, String)> {
        let (r, start, len) = parse_head(raw).ok()?;
        let body = std::str::from_utf8(raw.get(start..start + len)?).ok()?;
        Some((r.method, r.path, r.query, body.into()))
    }

    #[test]
    fn bounds_and_ambiguous_lengths_are_rejected() {
        for raw in [
            "POST / HTTP/1.1\r\nContent-Length: 1\r\nContent-Length: 1\r\n\r\na",
            "POST / HTTP/1.1\r\nContent-Length: 18446744073709551615\r\n\r\n",
            "POST / HTTP/1.1\r\nContent-Length: 2\r\n\r\na",
        ] {
            assert!(parse_http_request(raw.as_bytes()).is_none());
        }
    }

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
