//! Synchronous bridge calls over bounded, persistent Tokio WebSocket streams.
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex, OnceLock, Weak,
        atomic::{AtomicI64, Ordering},
    },
    time::Duration,
};

use futures_util::{FutureExt, SinkExt, StreamExt};
use tokio::{net::TcpStream, runtime::Runtime, time::timeout};
use tokio_websockets::{ClientBuilder, Limits, MaybeTlsStream, Message, WebSocketStream};

const MAX_TEXT: usize = 1024 * 1024;
type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;
struct Connection {
    _slot: tokio::sync::SemaphorePermit<'static>,
    stream: Option<Socket>,
    runtime: Arc<Runtime>,
    deadline: Duration,
}

type Registry = HashMap<i64, Arc<Mutex<Connection>>>;
fn registry() -> &'static Mutex<Registry> {
    static SOCKETS: OnceLock<Mutex<Registry>> = OnceLock::new();
    SOCKETS.get_or_init(|| Mutex::new(HashMap::new()))
}

// Keep no runtime threads alive after the last socket closes.
fn runtime() -> Result<Arc<Runtime>, String> {
    static RUNTIME: Mutex<Weak<Runtime>> = Mutex::new(Weak::new());
    let mut weak = RUNTIME
        .lock()
        .map_err(|_| "WebSocket runtime lock poisoned")?;
    if let Some(runtime) = weak.upgrade() {
        return Ok(runtime);
    }
    let rt = Arc::new(crate::build_runtime()?);
    *weak = Arc::downgrade(&rt);
    Ok(rt)
}

pub fn active_count() -> i64 {
    registry().lock().map(|r| r.len() as i64).unwrap_or(1)
}

pub fn connect(url: &str, timeout_ms: i64) -> Result<i64, String> {
    if !(1..=120_000).contains(&timeout_ms) {
        return Err("WebSocket timeout must be 1 to 120000 ms".into());
    }
    let uri: http::Uri = url.parse().map_err(|_| "invalid WebSocket URL")?;
    if !matches!(uri.scheme_str(), Some("ws" | "wss"))
        || uri.host().is_none_or(str::is_empty)
        || uri.authority().is_some_and(|a| {
            a.as_str().contains('@')
                || (a.as_str() != a.host() && a.port_u16().is_none_or(|port| port == 0))
        })
        || url.contains('#')
    {
        return Err("expected a ws:// or wss:// URL without credentials or fragment".into());
    }
    static SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(64);
    let slot = SLOTS
        .try_acquire()
        .map_err(|_| "too many WebSocket connections")?;
    let deadline = Duration::from_millis(timeout_ms as u64);
    let builder = ClientBuilder::new()
        .uri(url)
        .map_err(|_| "invalid WebSocket URL")?
        .limits(Limits::default().max_payload_len(Some(MAX_TEXT)));
    let runtime = runtime()?;
    let (stream, _) = runtime.block_on(async {
        timeout(deadline, builder.connect())
            .await
            .map_err(|_| "WebSocket connect timed out")?
            .map_err(|_| "WebSocket connection or handshake failed")
    })?;
    // HTTP server handles are positive. Keep the two namespaces disjoint.
    static NEXT: AtomicI64 = AtomicI64::new(-1);
    let id = NEXT.fetch_sub(1, Ordering::Relaxed);
    let conn = Connection {
        stream: Some(stream),
        _slot: slot,
        runtime,
        deadline,
    };
    registry()
        .lock()
        .map_err(|_| "WebSocket registry lock poisoned")?
        .insert(id, Arc::new(Mutex::new(conn)));
    Ok(id)
}

fn with_socket<T>(
    id: i64,
    f: impl FnOnce(&mut Connection) -> Result<T, String>,
) -> Result<T, String> {
    let socket = registry()
        .lock()
        .map_err(|_| "WebSocket registry lock poisoned")?
        .get(&id)
        .cloned()
        .ok_or("invalid or closed WebSocket handle")?;
    let mut conn = socket.try_lock().map_err(|_| "WebSocket busy")?;
    let result = f(&mut conn);
    if conn.stream.is_none() {
        registry()
            .lock()
            .map_err(|_| "WebSocket registry lock poisoned")?
            .remove(&id);
    }
    result
}

pub fn send_text(id: i64, text: &str) -> Result<(), String> {
    if text.len() > MAX_TEXT {
        return Err("WebSocket text exceeds 1 MiB".into());
    }
    with_socket(id, |conn| {
        let stream = conn.stream.as_mut().ok_or("WebSocket closed")?;
        let result = conn.runtime.block_on(async {
            timeout(conn.deadline, stream.send(Message::text(text.to_owned()))).await
        });
        if matches!(result, Ok(Ok(()))) {
            return Ok(());
        }
        // A cancelled write may already have sent part of the frame.
        conn.stream = None;
        Err(if result.is_err() {
            "WebSocket send timed out"
        } else {
            "WebSocket send failed"
        }
        .into())
    })
}

pub fn receive_text(id: i64) -> Result<Vec<u8>, String> {
    receive(id, false)?.ok_or_else(|| "WebSocket receive timed out".into())
}

// Empty means pending. Prefix completed messages so an empty frame stays distinct.
pub fn poll_text(id: i64) -> Result<Vec<u8>, String> {
    Ok(match receive(id, true)? {
        None => Vec::new(),
        Some(mut bytes) => {
            bytes.insert(0, b'+');
            bytes
        }
    })
}

fn receive(id: i64, poll: bool) -> Result<Option<Vec<u8>>, String> {
    with_socket(id, |conn| {
        let stream = conn.stream.as_mut().ok_or("WebSocket closed")?;
        let result = conn.runtime.block_on(async {
            let read = async {
                while let Some(message) = stream.next().await {
                    let message =
                        message.map_err(|_| "WebSocket receive failed or message exceeds 1 MiB")?;
                    if let Some(text) = message.as_text() {
                        return Ok(text.as_bytes().to_vec());
                    }
                    if message.is_binary() {
                        return Err("expected a WebSocket text message");
                    }
                    if message.is_close() {
                        let _ = stream.flush().await;
                        break;
                    }
                    // Ping/pong handling is automatic. Keep a single deadline across control frames.
                }
                Err("WebSocket closed by peer")
            };
            if poll {
                read.now_or_never()
            } else {
                timeout(conn.deadline, read).await.ok()
            }
        });
        match result {
            None => Ok(None),
            Some(Err(e)) => {
                conn.stream = None;
                Err(e.into())
            }
            Some(Ok(bytes)) => Ok(Some(bytes)),
        }
    })
}

pub fn close(id: i64) -> Result<(), String> {
    with_socket(id, |conn| {
        let result = if let Some(mut stream) = conn.stream.take() {
            conn.runtime.block_on(async {
                timeout(conn.deadline, stream.close())
                    .await
                    .map_err(|_| "WebSocket close timed out")?
                    .map_err(|_| "WebSocket close failed")
            })
        } else {
            Ok(())
        };
        result.map_err(String::from)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{net::TcpListener, thread};
    use tokio_websockets::ServerBuilder;

    fn serve<F, Fut>(f: F) -> (String, thread::JoinHandle<()>)
    where
        F: FnOnce(WebSocketStream<TcpStream>) -> Fut + Send + 'static,
        Fut: Future<Output = ()>,
    {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("ws://{}/echo?lang=tr", listener.local_addr().unwrap());
        listener.set_nonblocking(true).unwrap();
        let worker = thread::spawn(move || {
            let rt = crate::build_runtime().unwrap();
            rt.block_on(async {
                timeout(Duration::from_secs(5), async {
                    let listener = tokio::net::TcpListener::from_std(listener).unwrap();
                    let (tcp, _) = listener.accept().await.unwrap();
                    let (req, stream) = ServerBuilder::new().accept(tcp).await.unwrap();
                    assert_eq!(req.uri(), "/echo?lang=tr");
                    f(stream).await;
                })
                .await
                .unwrap();
            });
        });
        (url, worker)
    }

    #[test]
    fn round_trip_and_close_preserve_text_and_handle_lifetime() {
        let (url, worker) = serve(|mut socket| async move {
            let text = socket.next().await.unwrap().unwrap();
            assert_eq!(text.as_text(), Some("selam 🦀\n"));
            socket.send(Message::ping("probe")).await.unwrap();
            socket.send(text).await.unwrap();
            socket.send(Message::text("")).await.unwrap();
            assert!(socket.next().await.unwrap().unwrap().is_pong());
            assert!(socket.next().await.unwrap().unwrap().is_close());
            socket.flush().await.unwrap();
        });
        let id = connect(&url, 2000).unwrap();
        assert!(crate::kr_bridge_active_handles() > 0);
        assert!(send_text(id, &"x".repeat(MAX_TEXT + 1)).is_err());
        send_text(id, "selam 🦀\n").unwrap();
        assert_eq!(receive_text(id).unwrap(), "selam 🦀\n".as_bytes());
        assert_eq!(receive_text(id).unwrap(), b"");
        close(id).unwrap();
        assert!(send_text(id, "late").is_err());
        assert!(close(id).is_err());
        worker.join().unwrap();
    }

    #[test]
    fn unsupported_urls_and_invalid_timeouts_are_rejected_before_dialing() {
        for url in [
            "http://127.0.0.1",
            "ws://user@127.0.0.1",
            "ws://127.0.0.1/#frag",
            "ws://127.0.0.1:99999",
            "ws://127.0.0.1:bad",
        ] {
            assert!(connect(url, 1000).unwrap_err().contains("URL"));
        }
        for ms in [0, -1, 120001] {
            assert!(
                connect("ws://127.0.0.1", ms)
                    .unwrap_err()
                    .contains("timeout")
            );
        }
    }

    #[test]
    fn oversized_and_binary_messages_fail_closed() {
        for msg in [
            Message::binary("bytes"),
            Message::text("a".repeat(MAX_TEXT + 1)),
        ] {
            let (url, worker) = serve(move |mut socket| async move {
                let _ = socket.send(msg).await;
            });
            let id = connect(&url, 2000).unwrap();
            assert!(receive_text(id).is_err());
            assert!(send_text(id, "later").is_err());
            assert!(close(id).is_err());
            worker.join().unwrap();
        }
    }

    #[test]
    fn receive_deadline_allows_retry_and_close_timeout_releases_handle() {
        let (tx, rx) = std::sync::mpsc::channel();
        let (url, worker) = serve(move |mut socket| async move {
            use tokio::io::AsyncWriteExt;
            // Split a frame across a cancelled receive, including a partial payload.
            socket.get_mut().write_all(b"\x81\x05re").await.unwrap();
            rx.recv_timeout(Duration::from_secs(3)).unwrap();
            socket.get_mut().write_all(b"try").await.unwrap();
            rx.recv_timeout(Duration::from_secs(3)).unwrap();
        });
        let id = connect(&url, 250).unwrap();
        assert!(receive_text(id).unwrap_err().contains("timed out"));
        tx.send(()).unwrap();
        assert_eq!(receive_text(id).unwrap(), b"retry");
        assert!(close(id).unwrap_err().contains("timed out"));
        assert!(close(id).is_err());
        tx.send(()).unwrap();
        worker.join().unwrap();
    }
    #[test]
    fn secure_scheme_starts_tls_and_rejects_plaintext() {
        use std::io::{Read, Write};
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("wss://{}/?private=hidden", listener.local_addr().unwrap());
        let worker = thread::spawn(move || {
            let (mut tcp, _) = listener.accept().unwrap();
            tcp.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
            let mut prefix = [0; 3];
            tcp.read_exact(&mut prefix).unwrap();
            assert_eq!(&prefix[..2], &[22, 3]);
            tcp.write_all(b"HTTP/1.1 101 Switching Protocols\r\n\r\n")
                .unwrap();
        });
        let error = connect(&url, 2000).unwrap_err();
        assert!(!error.contains("hidden"));
        worker.join().unwrap();
    }

    #[test]
    fn connect_deadline_covers_the_upgrade_handshake() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("ws://{}", listener.local_addr().unwrap());
        assert!(connect(&url, 100).unwrap_err().contains("timed out"));
    }

    #[test]
    fn peer_close_is_acknowledged_and_other_socket_stays_usable() {
        let (first, worker_a) = serve(|mut socket| async move {
            socket.close().await.unwrap();
        });
        let (second, worker_b) = serve(|mut socket| async move {
            let text = socket.next().await.unwrap().unwrap();
            socket.send(text).await.unwrap();
            socket.close().await.unwrap();
        });
        let a = connect(&first, 2000).unwrap();
        let b = connect(&second, 2000).unwrap();
        assert_ne!(a, b);
        assert!(receive_text(a).unwrap_err().contains("closed by peer"));
        assert!(!registry().lock().unwrap().contains_key(&a));
        assert!(close(a).is_err());
        worker_a.join().unwrap();
        send_text(b, "working").unwrap();
        assert_eq!(receive_text(b).unwrap(), b"working");
        close(b).unwrap();
        worker_b.join().unwrap();
    }
}
