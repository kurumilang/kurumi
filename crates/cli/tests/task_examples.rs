use std::{
    fs,
    io::{BufRead, BufReader},
    path::Path,
    process::{Command, Stdio},
};

fn run(command: &mut Command) -> String {
    let out = command.output().unwrap();
    assert!(out.status.success(), "{command:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn sqlite_cli_and_loopback_api_share_persistent_tasks() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap();
    run(Command::new("cargo").current_dir(root).args([
        "build",
        "--locked",
        "--offline",
        "-p",
        "kurumi-http-bridge",
        "-p",
        "kurumi-sqlite-bridge",
    ]));
    let app = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "tasks-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(app.join("src")).unwrap();
    let src = root.join("examples/tasks");
    let manifest = fs::read_to_string(src.join("kurumi.toml"))
        .unwrap()
        .replace("../../packages", root.join("packages").to_str().unwrap());
    fs::write(app.join("kurumi.toml"), manifest).unwrap();
    for name in [
        "main", "server", "store", "client", "socket", "echo", "feed",
    ] {
        let file = format!("src/{name}.krm");
        fs::copy(src.join(&file), app.join(&file)).unwrap();
    }
    let cli = env!("CARGO_BIN_EXE_kurumi");
    run(Command::new(cli).current_dir(&app).arg("update"));
    for name in ["main", "server", "client", "socket", "echo", "feed"] {
        run(Command::new(cli)
            .current_dir(&app)
            .arg("build")
            .arg(format!("src/{name}.krm")));
    }
    let sql = root.join("target/debug/libkurumi_sqlite_bridge.so");
    let http = root.join("target/debug/libkurumi_http_bridge.so");
    let db = app.join("tasks.db");
    assert!(
        run(Command::new(app.join("src/main"))
            .arg(&sql)
            .arg(&db)
            .arg("first"))
        .contains("first")
    );
    let mut server = Command::new(app.join("src/server"))
        .arg(&http)
        .arg(&sql)
        .arg(&db)
        .arg("1")
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut reader = BufReader::new(server.stdout.take().unwrap());
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let port = line.trim().parse::<u16>().unwrap();
    let out = run(Command::new(app.join("src/client"))
        .arg(&http)
        .arg(format!("http://127.0.0.1:{port}/tasks"))
        .arg("O'Reilly"));
    assert!(server.wait().unwrap().success());
    line.clear();
    reader.read_line(&mut line).unwrap();
    assert_eq!(line.trim(), "2");
    let rows = run(Command::new(app.join("src/main")).arg(sql).arg(db));
    assert!(
        rows.contains("first") && rows.contains("O'Reilly"),
        "{rows} {out}"
    );
    assert_eq!(out, format!("true\n{rows}"));
    let start = |program: &str, tls: bool| {
        let mut cmd = Command::new(app.join("src").join(program));
        cmd.current_dir(&app).arg(&http);
        if tls {
            cmd.args(["cert.pem", "key.pem"]);
        }
        let mut child = cmd.stdout(Stdio::piped()).spawn().unwrap();
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        (child, line.trim().parse::<u16>().unwrap())
    };
    let (mut echo, port) = start("echo", false);
    let echoed = run(Command::new(app.join("src/socket"))
        .arg(&http)
        .arg(format!("ws://127.0.0.1:{port}/echo"))
        .arg("Merhaba 🌍"));
    assert_eq!(echoed, "Merhaba 🌍\n");
    assert!(echo.wait().unwrap().success());
    run(Command::new("openssl").current_dir(&app).args([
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
        "-keyout",
        "key.pem",
        "-out",
        "cert.pem",
    ]));
    let (mut feed, port) = start("feed", true);
    let result = run(Command::new("python3")
        .current_dir(&app)
        .args([
            "-I",
            "-c",
            r#"
import http.client,ssl,sys
context=ssl.create_default_context(cafile="cert.pem")
client=http.client.HTTPSConnection("localhost",int(sys.argv[1]),context=context,timeout=5)
client.request("GET","/status")
response=client.getresponse()
assert response.status==200 and response.getheader("Content-Type")=="application/x-ndjson"
print(response.read().decode(),end="")
client.close()
"#,
        ])
        .arg(port.to_string()));
    assert_eq!(
        result,
        "{\"state\":\"started\"}\n{\"state\":\"complete\"}\n"
    );
    assert!(feed.wait().unwrap().success());
    fs::remove_dir_all(app).unwrap();
}
