use super::*;
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    thread,
};

fn postgres_reply(s: &mut TcpStream, tag: u8, data: &[u8]) {
    s.write_all(&[tag]).unwrap();
    s.write_all(&((data.len() + 4) as u32).to_be_bytes())
        .unwrap();
    s.write_all(data).unwrap();
}

fn postgres_read(s: &mut TcpStream) -> Vec<u8> {
    let mut len = [0; 4];
    s.read_exact(&mut len).unwrap();
    let mut body = vec![0; u32::from_be_bytes(len) as usize - 4];
    s.read_exact(&mut body).unwrap();
    body
}

#[test]
fn postgres_binds_json_separately_from_query_text() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = i64::from(listener.local_addr().unwrap().port());
    let server = thread::spawn(move || {
        let (mut sock, _) = listener.accept().unwrap();
        sock.set_read_timeout(Some(TIMEOUT)).unwrap();
        let startup = postgres_read(&mut sock);
        assert!(startup.windows(7).any(|w| w == b"fixture"));
        postgres_reply(&mut sock, b'R', &0u32.to_be_bytes());
        postgres_reply(&mut sock, b'Z', b"I");
        let mut bound = false;
        loop {
            let mut tag = [0];
            sock.read_exact(&mut tag).unwrap();
            let body = postgres_read(&mut sock);
            match tag[0] {
                b'P' => {
                    let sql = body.split(|&b| b == 0).nth(1).unwrap();
                    assert_eq!(sql, b"SELECT $1::jsonb");
                    postgres_reply(&mut sock, b'1', &[]);
                }
                b'D' => {
                    postgres_reply(&mut sock, b't', &[0, 1, 0, 0, 14, 218]);
                    let mut fields = b"\0\x01payload\0".to_vec();
                    fields.extend([
                        0, 0, 0, 0, 0, 0, 0, 0, 14, 218, 255, 255, 255, 255, 255, 255, 0, 0,
                    ]);
                    postgres_reply(&mut sock, b'T', &fields);
                }
                b'B' => {
                    assert!(body.windows(9).any(|w| w == b"O'Reilly!"));
                    bound = true;
                    postgres_reply(&mut sock, b'2', &[]);
                }
                b'E' => {
                    postgres_reply(&mut sock, b'D', b"\0\x01\0\0\0\x05\x01true");
                    postgres_reply(&mut sock, b'C', b"SELECT 1\0");
                }
                b'S' => {
                    postgres_reply(&mut sock, b'Z', b"I");
                    if bound {
                        break;
                    }
                }
                _ => panic!("unexpected PostgreSQL message"),
            }
        }
    });
    let (id, _) = dispatch(
        "postgres_open",
        0,
        port,
        br#"{"database":"fixture","user":"tester"}"#,
    )
    .unwrap();
    let (_, body) = dispatch(
        "postgres_query",
        id,
        0,
        br#"{"sql":"SELECT $1::jsonb","param":"\"O'Reilly!\""}"#,
    )
    .unwrap();
    assert_eq!(body, b"true");
    dispatch("data_close", id, 0, b"").unwrap();
    server.join().unwrap();
}

fn mongo_peer(mut socket: TcpStream) {
    socket.set_read_timeout(Some(TIMEOUT)).unwrap();
    loop {
        let mut header = [0; 16];
        if socket.read_exact(&mut header).is_err() {
            break;
        }
        let length = i32::from_le_bytes(header[..4].try_into().unwrap());
        let opcode = i32::from_le_bytes(header[12..].try_into().unwrap());
        let mut body = vec![0; length as usize - 16];
        socket.read_exact(&mut body).unwrap();
        let start = match opcode {
            2004 => 4 + body[4..].iter().position(|&b| b == 0).unwrap() + 9,
            2013 => 5,
            _ => panic!("unexpected MongoDB frame"),
        };
        let command = Document::from_reader(&body[start..]).unwrap();
        let response = if command.contains_key("find") {
            assert_eq!(
                command
                    .get_document("filter")
                    .unwrap()
                    .get_str("title")
                    .unwrap(),
                "a\"b"
            );
            doc! {"ok":1.0,"cursor":{"id":0i64,"ns":"fixture.posts","firstBatch":[{"title":"a\"b"}]}}
        } else if command.contains_key("insert") {
            doc! {"ok":1.0,"n":1}
        } else {
            doc! {"ok":1.0,"ismaster":true,"isWritablePrimary":true,"helloOk":true,
            "minWireVersion":0,"maxWireVersion":21,"maxBsonObjectSize":16777216,
            "maxMessageSizeBytes":48000000,"maxWriteBatchSize":100000}
        };
        let mut reply = vec![0; 16];
        reply[8..12].copy_from_slice(&header[4..8]);
        if opcode == 2004 {
            reply[12..].copy_from_slice(&1i32.to_le_bytes());
            reply.extend([0; 16]);
            reply.extend(1i32.to_le_bytes());
        } else {
            reply[12..].copy_from_slice(&2013i32.to_le_bytes());
            reply.extend([0; 5]);
        }
        reply.extend(response.to_vec().unwrap());
        let size = reply.len() as i32;
        reply[..4].copy_from_slice(&size.to_le_bytes());
        if socket.write_all(&reply).is_err() {
            break;
        }
    }
}

#[test]
fn mongo_issues_typed_documents_and_returns_one_result() {
    let server = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = i64::from(server.local_addr().unwrap().port());
    let peer = thread::spawn(move || {
        // The driver maintains a monitoring socket and a separate application socket.
        let a = server.accept().unwrap().0;
        let first = thread::spawn(move || mongo_peer(a));
        mongo_peer(server.accept().unwrap().0);
        first.join().unwrap();
    });
    let (id, _) = dispatch("mongo_open", 0, port, br#"{"database":"fixture"}"#).unwrap();
    let args =
        json!({"collection":"posts","document":json!({"title":"a\"b"}).to_string()}).to_string();
    let (_, inserted) = dispatch("mongo_insert", id, 0, args.as_bytes()).unwrap();
    assert!(serde_json::from_slice::<Value>(&inserted).unwrap()["$oid"].is_string());
    let (_, body) = dispatch("mongo_find_one", id, 0, args.as_bytes()).unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&body).unwrap(),
        json!({"title":"a\"b"})
    );
    dispatch("data_close", id, 0, b"").unwrap();
    peer.join().unwrap();
}

#[test]
fn pending_handshake_does_not_lock_other_sessions() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = i64::from(listener.local_addr().unwrap().port());
    let worker = thread::spawn(move || dispatch("redis_open", 0, port, b""));
    let (peer, _) = listener.accept().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let other = thread::spawn(move || {
        let _ = tx.send(dispatch("data_close", -1, 0, b""));
    });
    let result = rx.recv_timeout(Duration::from_secs(1));
    drop(peer);
    drop(listener);
    assert!(worker.join().unwrap().is_err());
    other.join().unwrap();
    assert_eq!(result.unwrap(), Err("unknown database session"));
}

#[test]
fn request_timeout_retires_session_without_replaying() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = i64::from(listener.local_addr().unwrap().port());
    let server = thread::spawn(move || {
        let (mut sock, _) = listener.accept().unwrap();
        sock.set_read_timeout(Some(TIMEOUT * 2)).unwrap();
        postgres_read(&mut sock);
        postgres_reply(&mut sock, b'R', &0u32.to_be_bytes());
        postgres_reply(&mut sock, b'Z', b"I");
        let mut bytes = Vec::new();
        sock.read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes.windows(6).filter(|s| *s == b"SELECT").count(), 1);
    });
    let (id, _) = dispatch(
        "postgres_open",
        0,
        port,
        br#"{"database":"fixture","user":"tester"}"#,
    )
    .unwrap();
    assert_eq!(
        dispatch(
            "postgres_query",
            id,
            0,
            br#"{"sql":"SELECT $1::jsonb","param":"1"}"#
        ),
        Err("database request timeout")
    );
    assert_eq!(
        dispatch("data_close", id, 0, b""),
        Err("unknown database session")
    );
    server.join().unwrap();
}
