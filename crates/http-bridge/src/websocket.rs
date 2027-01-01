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
use tokio::{runtime::Runtime, time::timeout};
use tokio_websockets::{ClientBuilder, Limits, Message};

const MAX_TEXT: usize = 1024 * 1024;
type WsError = tokio_websockets::Error;
trait Peer:
    futures_util::Stream<Item = Result<Message, WsError>>
    + futures_util::Sink<Message, Error = WsError>
    + Send
    + Unpin
{
}
impl<
    T: futures_util::Stream<Item = Result<Message, WsError>>
        + futures_util::Sink<Message, Error = WsError>
        + Send
        + Unpin,
> Peer for T
{
}
type Socket = Box<dyn Peer>;
static SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(64);
static NEXT: AtomicI64 = AtomicI64::new(-1);

struct Connection {
    _slot: tokio::sync::SemaphorePermit<'static>,
    stream: Option<Socket>,
    runtime: Arc<Runtime>,
    deadline: Duration,
}

// Closing must be observable without acquiring the I/O mutex. A watch value
// also covers cancellation between handle lookup and the first future poll.
struct Endpoint<T> {
    state: Mutex<T>,
    closing: tokio::sync::watch::Sender<bool>,
}

impl<T> Endpoint<T> {
    fn new(value: T) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(value),
            closing: tokio::sync::watch::channel(false).0,
        })
    }
}

async fn interruptible<T>(
    closing: &tokio::sync::watch::Sender<bool>,
    work: impl Future<Output = T>,
) -> Option<T> {
    use futures_util::future::{Either, select};
    let mut receiver = closing.subscribe();
    let stop = receiver.wait_for(|closed| *closed);
    match select(std::pin::pin!(stop), std::pin::pin!(work)).await {
        Either::Left(_) => None,
        Either::Right((value, _)) => Some(value),
    }
}

type Registry = HashMap<i64, Arc<Endpoint<Connection>>>;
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
    listeners().lock().map(|r| r.len() as i64).unwrap_or(1)
        + registry().lock().map(|r| r.len() as i64).unwrap_or(1)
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
    register(Box::new(stream), slot, runtime, deadline)
}

fn register(
    stream: Socket,
    slot: tokio::sync::SemaphorePermit<'static>,
    runtime: Arc<Runtime>,
    deadline: Duration,
) -> Result<i64, String> {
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
        .insert(id, Endpoint::new(conn));
    Ok(id)
}

struct Listener {
    socket: tokio::net::TcpListener,
    tls: Option<tokio_rustls::TlsAcceptor>,
    rt: Arc<Runtime>,
}
fn listeners() -> &'static Mutex<HashMap<i64, Arc<Endpoint<Listener>>>> {
    static SERVERS: OnceLock<Mutex<HashMap<i64, Arc<Endpoint<Listener>>>>> = OnceLock::new();
    SERVERS.get_or_init(Default::default)
}

pub fn listen(port: i64, tls: Option<tokio_rustls::TlsAcceptor>) -> Result<Vec<u8>, String> {
    let port = u16::try_from(port).map_err(|_| "invalid WebSocket port")?;
    let rt = runtime()?;
    let socket = rt
        .block_on(tokio::net::TcpListener::bind((
            std::net::Ipv4Addr::LOCALHOST,
            port,
        )))
        .map_err(|_| "WebSocket bind failed")?;
    let port = socket
        .local_addr()
        .map_err(|_| "cannot inspect listener")?
        .port();
    let mut registry = listeners()
        .lock()
        .map_err(|_| "listener registry poisoned")?;
    if registry.len() >= 16 {
        return Err("too many WebSocket listeners".into());
    }
    let handle = NEXT.fetch_sub(1, Ordering::Relaxed);
    registry.insert(handle, Endpoint::new(Listener { socket, tls, rt }));
    Ok(serde_json::json!({"handle":handle,"port":port})
        .to_string()
        .into_bytes())
}

pub fn stop(id: i64) -> Result<(), String> {
    let entry = listeners()
        .lock()
        .map_err(|_| "listener registry poisoned")?
        .get(&id)
        .cloned()
        .ok_or("invalid WebSocket listener")?;
    if entry.closing.send_replace(true) {
        return Err("listener closing".into());
    }
    let _idle = entry.state.lock().map_err(|_| "listener poisoned")?;
    listeners()
        .lock()
        .map_err(|_| "listener registry poisoned")?
        .remove(&id);
    Ok(())
}

pub fn accept(id: i64, timeout_ms: i64) -> Result<i64, String> {
    if !(1..=120_000).contains(&timeout_ms) {
        return Err("WebSocket timeout must be 1 to 120000 ms".into());
    }
    let listener = listeners()
        .lock()
        .map_err(|_| "listener registry poisoned")?
        .get(&id)
        .cloned()
        .ok_or("invalid WebSocket listener")?;
    let server = listener.state.try_lock().map_err(|_| "listener busy")?;
    let slot = SLOTS
        .try_acquire()
        .map_err(|_| "too many WebSocket connections")?;
    let deadline = Duration::from_millis(timeout_ms as u64);
    let stream = server
        .rt
        .block_on(interruptible(&listener.closing, async {
            timeout(deadline, async {
                let (tcp, _) = server
                    .socket
                    .accept()
                    .await
                    .map_err(|_| "WebSocket accept failed")?;
                let stream = crate::transport::accept(tcp, server.tls.clone()).await?;
                use tokio::io::AsyncReadExt;
                let (reader, writer) = tokio::io::split(stream);
                let stream = tokio::io::join(reader.take(32 * 1024), writer);
                let (_, mut socket) = tokio_websockets::ServerBuilder::new()
                    .limits(Limits::default().max_payload_len(Some(MAX_TEXT)))
                    .accept(stream)
                    .await
                    .map_err(|_| "WebSocket upgrade rejected")?;
                socket.get_mut().reader_mut().set_limit(u64::MAX);
                Ok::<_, String>(socket)
            })
            .await
            .map_err(|_| "WebSocket accept timed out")?
        }))
        .ok_or("WebSocket accept cancelled")??;
    register(Box::new(stream), slot, server.rt.clone(), deadline)
}

fn with_socket<T>(
    id: i64,
    f: impl FnOnce(&mut Connection, &tokio::sync::watch::Sender<bool>) -> Result<T, String>,
) -> Result<T, String> {
    let socket = registry()
        .lock()
        .map_err(|_| "WebSocket registry lock poisoned")?
        .get(&id)
        .cloned()
        .ok_or("invalid or closed WebSocket handle")?;
    let mut conn = socket.state.try_lock().map_err(|_| "WebSocket busy")?;
    if *socket.closing.borrow() {
        return Err("WebSocket closing".into());
    }
    let result = f(&mut conn, &socket.closing);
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
    send(id, Message::text(text.to_owned()))
}

pub fn send_bytes(id: i64, encoded: &str, ping: bool) -> Result<usize, String> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    if encoded.len() > 1_398_104 {
        return Err("WebSocket message exceeds 1 MiB".into());
    }
    let data = STANDARD
        .decode(encoded)
        .map_err(|_| "invalid encoded payload")?;
    let len = data.len();
    if len > MAX_TEXT || (ping && len > 125) {
        return Err("WebSocket payload too large".into());
    }
    send(
        id,
        if ping {
            Message::ping(data)
        } else {
            Message::binary(data)
        },
    )?;
    Ok(len)
}

fn send(id: i64, message: Message) -> Result<(), String> {
    with_socket(id, |conn, closing| {
        let stream = conn.stream.as_mut().ok_or("WebSocket closed")?;
        let result = conn.runtime.block_on(interruptible(closing, async {
            timeout(conn.deadline, stream.send(message)).await
        }));
        if matches!(result, Some(Ok(Ok(())))) {
            return Ok(());
        }
        // A cancelled write may already have sent part of the frame.
        conn.stream = None;
        Err(if result.is_none() {
            "WebSocket send cancelled"
        } else if matches!(result, Some(Err(_))) {
            "WebSocket send timed out"
        } else {
            "WebSocket send failed"
        }
        .into())
    })
}

pub fn receive_text(id: i64) -> Result<Vec<u8>, String> {
    receive(id, false, false)?.ok_or_else(|| "WebSocket receive timed out".into())
}

// Empty means pending. Prefix completed messages so an empty frame stays distinct.
pub fn poll_text(id: i64) -> Result<Vec<u8>, String> {
    Ok(match receive(id, true, false)? {
        None => Vec::new(),
        Some(mut bytes) => {
            bytes.insert(0, b'+');
            bytes
        }
    })
}

pub fn receive_bytes(id: i64) -> Result<Vec<u8>, String> {
    receive(id, false, true)?.ok_or_else(|| "WebSocket receive timed out".into())
}
fn receive(id: i64, poll: bool, binary: bool) -> Result<Option<Vec<u8>>, String> {
    with_socket(id, |conn, closing| {
        let stream = conn.stream.as_mut().ok_or("WebSocket closed")?;
        let result = conn
            .runtime
            .block_on(interruptible(closing, async {
                let read = async {
                    while let Some(message) = stream.next().await {
                        let message = message
                            .map_err(|_| "WebSocket receive failed or message exceeds 1 MiB")?;
                        if let Some(text) = message.as_text() {
                            if binary {
                                return Err("expected a WebSocket binary message");
                            }
                            return Ok(text.as_bytes().to_vec());
                        }
                        if message.is_binary() {
                            if binary {
                                return Ok(message.as_payload().to_vec());
                            }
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
            }))
            .ok_or("WebSocket receive cancelled")?;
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
    let entry = registry()
        .lock()
        .map_err(|_| "WebSocket registry lock poisoned")?
        .get(&id)
        .cloned()
        .ok_or("invalid or closed WebSocket handle")?;
    if entry.closing.send_replace(true) {
        return Err("WebSocket closing".into());
    }
    let mut conn = entry.state.lock().map_err(|_| "WebSocket lock poisoned")?;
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
    registry()
        .lock()
        .map_err(|_| "WebSocket registry lock poisoned")?
        .remove(&id);
    result.map_err(String::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{net::TcpListener, thread};
    use tokio::net::TcpStream;
    use tokio_websockets::{ServerBuilder, WebSocketStream};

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

    fn wait_busy(mut busy: impl FnMut() -> bool) {
        let start = std::time::Instant::now();
        while !busy() {
            assert!(start.elapsed() < Duration::from_secs(2));
            thread::yield_now();
        }
    }

    #[test]
    fn stop_interrupts_pending_accept() {
        let info: serde_json::Value = serde_json::from_slice(&listen(0, None).unwrap()).unwrap();
        let id = info["handle"].as_i64().unwrap();
        let port = info["port"].as_u64().unwrap() as u16;
        let waiting = thread::spawn(move || accept(id, 10000));
        wait_busy(|| listeners().lock().unwrap()[&id].closing.receiver_count() == 1);
        stop(id).unwrap();
        assert_eq!(
            waiting.join().unwrap().unwrap_err(),
            "WebSocket accept cancelled"
        );
        assert!(stop(id).is_err());
        let _rebound = TcpListener::bind(("127.0.0.1", port)).unwrap();
    }

    #[test]
    fn close_interrupts_pending_receive_and_completes_handshake() {
        let (url, peer) = serve(|mut socket| async move {
            assert!(socket.next().await.unwrap().unwrap().is_close());
            socket.flush().await.unwrap();
        });
        let id = connect(&url, 10000).unwrap();
        let waiting = thread::spawn(move || receive_text(id));
        wait_busy(|| registry().lock().unwrap()[&id].closing.receiver_count() == 1);
        close(id).unwrap();
        assert_eq!(
            waiting.join().unwrap().unwrap_err(),
            "WebSocket receive cancelled"
        );
        assert!(close(id).is_err());
        peer.join().unwrap();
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
