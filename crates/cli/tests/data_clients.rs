use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    path::Path,
    process::Command,
    thread,
    time::Duration,
};

#[test]
fn data_package_round_trips_redis_and_rejects_invalid_connections() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let cli = env!("CARGO_BIN_EXE_kurumi");
    let app =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("local-data-{}", std::process::id()));
    let _ = fs::remove_dir_all(&app);
    assert!(
        Command::new("cargo")
            .current_dir(root)
            .args(["build", "--locked", "-p", "kurumi-data-bridge"])
            .status()
            .unwrap()
            .success()
    );
    assert!(
        Command::new(cli)
            .arg("init")
            .arg(&app)
            .status()
            .unwrap()
            .success()
    );
    assert!(
        Command::new(cli)
            .current_dir(&app)
            .args(["add", "data", "--path"])
            .arg(root.join("packages/data"))
            .status()
            .unwrap()
            .success()
    );
    let server = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = server.local_addr().unwrap().port();
    let source = r#"import data.client.Drivers

fn main() {
    let db = expect(Drivers.open("LIBRARY"), "drivers")
    if let Err(e) = db.postgres(5432, "bad name", "tester") { print("pg rejected") }
    if let Err(e) = db.mongo(27017, "bad.name") { print("mongo rejected") }
    if let Err(e) = db.redis(0) { print("port rejected") }
    let cache = expect(db.redis(PORT), "redis")
    if let Err(e) = db.close() { print("busy") }
    let saved = expect(cache.set("a|b", "x\r\ny", 30), "set")
    if !saved { print("not saved") }
    print(unwrap_or(expect(cache.get("a|b"), "get"), "missing"))
    print(expect(cache.delete("a|b"), "delete"))
    print(unwrap_or(expect(cache.get("a|b"), "get"), "missing"))
    let closed = expect(cache.close(), "close")
    if let Err(e) = cache.get("a|b") { print("closed") }
    expect(db.close(), "unload")
}
"#
    .replace(
        "LIBRARY",
        root.join("target/debug/libkurumi_data_bridge.so")
            .to_str()
            .unwrap(),
    )
    .replace("PORT", &port.to_string());
    fs::write(app.join("src/main.krm"), source).unwrap();
    let build = Command::new(cli)
        .current_dir(&app)
        .args(["build", "src/main.krm"])
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    let peer = thread::spawn(move || {
        let (mut socket, _) = server.accept().unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        let mut reader = BufReader::new(socket.try_clone().unwrap());
        let mut seen = Vec::new();
        loop {
            let mut header = String::new();
            if reader.read_line(&mut header).unwrap() == 0 {
                break;
            }
            let n = header
                .strip_prefix('*')
                .unwrap()
                .trim()
                .parse::<usize>()
                .unwrap();
            let mut args = Vec::new();
            for _ in 0..n {
                header.clear();
                reader.read_line(&mut header).unwrap();
                let len = header
                    .strip_prefix('$')
                    .unwrap()
                    .trim()
                    .parse::<usize>()
                    .unwrap();
                let mut value = vec![0; len + 2];
                reader.read_exact(&mut value).unwrap();
                assert_eq!(&value[len..], b"\r\n");
                value.truncate(len);
                args.push(String::from_utf8(value).unwrap());
            }
            let reply = match args[0].as_str() {
                "CLIENT" => "+OK\r\n",
                "SET" => {
                    assert_eq!(args, ["SET", "a|b", "x\r\ny", "EX", "30"]);
                    "+OK\r\n"
                }
                "DEL" => ":1\r\n",
                "GET" if seen.len() == 1 => "$4\r\nx\r\ny\r\n",
                "GET" => "$-1\r\n",
                other => panic!("unexpected command {other}"),
            };
            if args[0] != "CLIENT" {
                seen.push(args.remove(0));
            }
            socket.write_all(reply.as_bytes()).unwrap();
        }
        assert_eq!(seen, ["SET", "GET", "DEL", "GET"]);
    });
    let out = Command::new(app.join("src/main"))
        .current_dir(&app)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    peer.join().unwrap();
    assert_eq!(
        out.stdout,
        b"pg rejected\nmongo rejected\nport rejected\nbusy\nx\r\ny\n1\nmissing\nclosed\n"
    );
}
