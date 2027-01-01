// Both listeners bind to loopback. TLS is explicit and never falls back to plaintext.
use rustls::pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject};
use std::{io::Read, sync::Arc, time::Duration};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::TcpStream,
};
use tokio_rustls::TlsAcceptor;
pub trait Transport: AsyncRead + AsyncWrite + Send + Unpin {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin> Transport for T {}
pub type Stream = Box<dyn Transport>;

fn pem(path: &str) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    let file = std::fs::File::open(path).map_err(|_| "TLS: cannot open PEM file")?;
    if !file.metadata().is_ok_and(|m| m.is_file()) {
        return Err("TLS: expected regular PEM file".into());
    }
    file.take(262145)
        .read_to_end(&mut bytes)
        .map_err(|_| "TLS: cannot read PEM file")?;
    if bytes.len() > 262144 {
        return Err("TLS: PEM file exceeds 256 KiB".into());
    }
    Ok(bytes)
}
pub fn tls(config: &str) -> Result<TlsAcceptor, String> {
    let value: serde_json::Value =
        serde_json::from_str(config).map_err(|_| "TLS: expected configuration")?;
    let chain = pem(value["certificate"]
        .as_str()
        .ok_or("TLS: missing certificate")?)?;
    let key = pem(value["key"].as_str().ok_or("TLS: missing key")?)?;
    let certs = CertificateDer::pem_slice_iter(&chain)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| "TLS: invalid certificate chain")?;
    let key = PrivateKeyDer::from_pem_slice(&key).map_err(|_| "TLS: invalid private key")?;
    #[allow(deprecated)] // Same ring provider as the HTTP client.
    let mut config = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|_| "TLS: invalid protocol configuration")?
    .with_no_client_auth()
    .with_single_cert(certs, key)
    .map_err(|_| "TLS: invalid or mismatched certificate and key")?;
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(TlsAcceptor::from(Arc::new(config)))
}
pub async fn accept(tcp: TcpStream, tls: Option<TlsAcceptor>) -> Result<Stream, String> {
    if let Some(acceptor) = tls {
        let stream = tokio::time::timeout(Duration::from_secs(5), acceptor.accept(tcp))
            .await
            .map_err(|_| "TLS: handshake timed out")?
            .map_err(|_| "TLS: handshake rejected")?;
        Ok(Box::new(stream))
    } else {
        Ok(Box::new(tcp))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{server, websocket as ws};
    use futures_util::{SinkExt, StreamExt};
    use rustls::{ClientConfig, ClientConnection, RootCertStore, pki_types::ServerName};
    use std::{fs, io::Write, process::Command, thread};
    use tokio_websockets::{ClientBuilder, Message};
    fn listener(info: Vec<u8>) -> (i64, u16) {
        let v: serde_json::Value = serde_json::from_slice(&info).unwrap();
        (
            v["handle"].as_i64().unwrap(),
            v["port"].as_u64().unwrap() as u16,
        )
    }

    #[test]
    fn verified_https_stream_and_wss_on_loopback() {
        let dir = std::env::temp_dir().join(format!(
            "kurumi-tls-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
        let cert = dir.join("cert.pem");
        let key = dir.join("key.pem");
        assert!(
            Command::new("openssl")
                .current_dir(&dir)
                .args([
                    "req",
                    "-x509",
                    "-newkey",
                    "rsa:2048",
                    "-nodes",
                    "-days",
                    "1",
                    "-subj",
                    "/CN=localhost",
                    "-addext",
                    "subjectAltName=DNS:localhost",
                    "-addext",
                    "basicConstraints=critical,CA:FALSE",
                    "-keyout",
                    "key.pem",
                    "-out",
                    "cert.pem"
                ])
                .output()
                .unwrap()
                .status
                .success()
        );
        let config = serde_json::json!({"certificate":cert,"key":key}).to_string();
        assert!(tls(&serde_json::json!({"certificate":cert,"key":cert}).to_string()).is_err());
        let tls = tls(&config).unwrap();
        let mut roots = RootCertStore::empty();
        roots
            .add(CertificateDer::from_pem_file(cert).unwrap())
            .unwrap();
        fs::remove_dir_all(dir).unwrap();
        let (h, port) = listener(server::listen(0, Some(tls.clone())).unwrap());
        #[allow(deprecated)]
        let trusted = Arc::new(
            ClientConfig::builder()
                .with_root_certificates(roots)
                .with_no_client_auth(),
        );
        let connect = |name: &'static str| {
            let tcp = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
            tcp.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            rustls::StreamOwned::new(
                ClientConnection::new(trusted.clone(), ServerName::try_from(name).unwrap())
                    .unwrap(),
                tcp,
            )
        };
        let mut invalid = connect("other.invalid");
        let error = invalid
            .write_all(b"GET / HTTP/1.1\r\nHost: other.invalid\r\n\r\n")
            .unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
        let mut https = connect("localhost");
        https
            .write_all(b"GET /feed HTTP/1.1\r\nHost: localhost\r\n\r\n")
            .unwrap();
        https.flush().unwrap();
        let request: serde_json::Value =
            serde_json::from_slice(&server::poll_request(h, 3000).unwrap()).unwrap();
        let id = request["id"].as_i64().unwrap();
        server::respond_request(h, id, r#"{"stream":true,"content_type":"text/plain"}"#).unwrap();
        server::stream_write(h, id, Some("first")).unwrap();
        let mut data = Vec::new();
        while !data.ends_with(b"first") {
            let mut buf = [0; 256];
            let read = https.read(&mut buf).unwrap();
            assert_ne!(read, 0);
            data.extend_from_slice(&buf[..read]);
        }
        assert!(data.starts_with(b"HTTP/1.1 200"));
        assert!(server::stream_write(h, id, Some(&"a".repeat(65537))).is_err());
        server::stream_write(h, id, Some("second")).unwrap();
        server::stream_write(h, id, None).unwrap();
        assert!(server::stream_write(h, id, Some("late")).is_err());
        let mut rest = String::new();
        https.read_to_string(&mut rest).unwrap();
        assert_eq!(rest, "second");
        server::stop_server(h).unwrap();

        let (listener, port) = listener(ws::listen(0, Some(tls)).unwrap());
        assert!(ws::accept(listener, 1).is_err());
        let untrusted =
            thread::spawn(move || ws::connect(&format!("wss://127.0.0.1:{port}"), 3000));
        assert!(ws::accept(listener, 3000).is_err());
        assert!(untrusted.join().unwrap().is_err());
        let peer = thread::spawn(move || {
            crate::build_runtime().unwrap().block_on(async {
                tokio::time::timeout(Duration::from_secs(8), async {
                    let tcp = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
                    let tls = tokio_rustls::TlsConnector::from(trusted)
                        .connect(ServerName::try_from("localhost").unwrap(), tcp)
                        .await
                        .unwrap();
                    let (mut socket, _) = ClientBuilder::new()
                        .uri(&format!("wss://localhost:{port}/echo"))
                        .unwrap()
                        .connect_on(tls)
                        .await
                        .unwrap();
                    socket.send(Message::ping("hello")).await.unwrap();
                    socket.send(Message::binary(vec![0, 255, 7])).await.unwrap();
                    let pong = socket.next().await.unwrap().unwrap();
                    assert!(pong.is_pong());
                    assert_eq!(&**pong.as_payload(), b"hello");
                    let result = socket.next().await.unwrap().unwrap();
                    assert!(result.is_binary());
                    assert_eq!(&**result.as_payload(), &[0, 255, 7]);
                    socket.close().await.unwrap();
                })
                .await
                .unwrap()
            })
        });
        let id = ws::accept(listener, 5000).unwrap();
        assert_eq!(ws::receive_bytes(id).unwrap(), [0, 255, 7]);
        assert_eq!(ws::send_bytes(id, "AP8H", false).unwrap(), 3);
        assert!(ws::receive_text(id).is_err());
        peer.join().unwrap();
        assert!(ws::close(id).is_err());
        ws::stop(listener).unwrap();
    }
}
