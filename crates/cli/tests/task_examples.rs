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
    for name in ["main", "server", "store", "client", "socket"] {
        let file = format!("src/{name}.krm");
        fs::copy(src.join(&file), app.join(&file)).unwrap();
    }
    let cli = env!("CARGO_BIN_EXE_kurumi");
    run(Command::new(cli).current_dir(&app).arg("update"));
    for name in ["main", "server", "client", "socket"] {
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
        .arg(http)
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
    fs::remove_dir_all(app).unwrap();
}
