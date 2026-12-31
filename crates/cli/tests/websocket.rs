//! Native SDK smoke test against an independent loopback WebSocket peer.
use std::{
    fs,
    io::{BufRead, BufReader},
    path::Path,
    process::{Command, Stdio},
};

// Use only Python's standard library. Implement the two short frames the test
// needs so the peer also checks masking and the close handshake independently.
const PEER: &str = r#"
import base64, hashlib, socket
with socket.socket() as server:
    server.settimeout(15)
    server.bind(("127.0.0.1", 0))
    server.listen()
    print(server.getsockname()[1], flush=True)
    sock, _ = server.accept()
    with sock:
        sock.settimeout(5)
        src = sock.makefile("rb")
        assert src.readline() == b"GET /echo HTTP/1.1\r\n"
        headers = {}
        for line in src:
            if line == b"\r\n":
                break
            name, value = line.split(b":", 1)
            headers[name.lower()] = value.strip()
        magic = b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11"
        accept = base64.b64encode(hashlib.sha1(headers[b"sec-websocket-key"] + magic).digest())
        sock.sendall(b"HTTP/1.1 101 Switching Protocols\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Accept: " + accept + b"\r\n\r\n")
        for opcode in (0x81, 0x88):
            first, length = src.read(2)
            assert first == opcode and length & 128 and length & 127 < 126
            key = src.read(4)
            body = bytes(b ^ key[i % 4] for i, b in enumerate(src.read(length & 127)))
            sock.sendall(bytes([opcode, len(body)]) + body)
"#;

#[test]
fn websocket_client_round_trips_utf8_and_blocks_early_unload() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    assert!(
        Command::new("cargo")
            .current_dir(root)
            .args(["build", "--offline", "-p", "kurumi-http-bridge"])
            .status()
            .unwrap()
            .success()
    );
    let cli = env!("CARGO_BIN_EXE_kurumi");
    let app = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("ws-{}", std::process::id()));
    let _ = fs::remove_dir_all(&app);
    for output in [
        Command::new(cli).arg("init").arg(&app).output().unwrap(),
        Command::new(cli)
            .current_dir(&app)
            .args(["add", "http", "--path"])
            .arg(root.join("packages/http"))
            .output()
            .unwrap(),
    ] {
        assert!(output.status.success(), "{output:?}");
    }
    let source = r#"import http.websocket.WebSocketClient
import std.env.args

async fn main() {
    let argv = args()
    let client = expect(WebSocketClient.open(argv[1]), "open")
    if let Err(e) = client.connect("http://127.0.0.1", 100) { print("invalid scheme") }
    let socket = expect(client.connect(argv[2], 3000), "connect")
    if let Err(e) = client.close() { print("busy") }
    if let Some(early) = expect(await socket.receive_async(0), "poll") { print("unexpected frame") }
    print(expect(socket.send_text("héllo"), "send"))
    print(unwrap_or(expect(await socket.receive_async(3000), "receive"), "timeout"))
    let closed = expect(socket.close(), "close")
    if let Err(e) = socket.receive_text() { print("closed") }
    expect(client.close(), "unload")
}
"#;
    fs::write(app.join("src/main.krm"), source).unwrap();
    let build = Command::new(cli)
        .current_dir(&app)
        .args(["build", "src/main.krm"])
        .output()
        .unwrap();
    assert!(build.status.success(), "{build:?}");
    let mut peer = Command::new("python3")
        .args(["-I", "-c", PEER])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut port = String::new();
    BufReader::new(peer.stdout.take().unwrap())
        .read_line(&mut port)
        .unwrap();
    let out = Command::new(app.join("src/main"))
        .current_dir(&app)
        .arg(root.join("target/debug/libkurumi_http_bridge.so"))
        .arg(format!("ws://127.0.0.1:{}/echo", port.trim()))
        .output()
        .unwrap();
    if !out.status.success() {
        let _ = peer.kill();
    }
    let server = peer.wait().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert!(server.success());
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "invalid scheme\nbusy\n6\nhéllo\nclosed\n"
    );
}
