use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Stdio},
};
#[test]
fn stdio_tools_are_bounded_and_never_resolve_project_files() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_kurumi"))
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let writer = std::thread::spawn(move || {
        writeln!(input, "bad").unwrap();
        for msg in [
            json!({"id":0,"method":"tools/list"}),
            json!({"id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}),
            json!({"method":"notifications/initialized"}),
            json!({"id":2,"method":"tools/list"}),
        ] {
            let mut m = msg;
            m["jsonrpc"] = json!("2.0");
            writeln!(input, "{m}").unwrap();
        }
        for (name, args) in [
            ("check", json!({"source":"fn main() { print(1) }"})),
            (
                "diagnostics",
                json!({"source":"fn main() { print(missing) }"}),
            ),
            ("symbols", json!({"source":"fn main() {}"})),
            (
                "documentation",
                json!({"query":"discord.client.Client.on_gateway"}),
            ),
            (
                "check",
                json!({"source":"import other.run\nfn main() { run() }"}),
            ),
            ("check", json!({"source":"", "path":"/tmp"})),
            ("run", json!({"source":"fn main() {}"})),
            ("check", json!({"source":"a".repeat(65537)})),
        ] {
            writeln!(input,"{}",json!({"jsonrpc":"2.0","method":"tools/call","id":name,"params":{"name":name,"arguments":args}})).unwrap();
        }
        writeln!(input, "{}", "x".repeat(262144)).unwrap();
    });
    let out = child.wait_with_output().unwrap();
    writer.join().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let replies: Vec<Value> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(replies.len(), 12);
    assert_eq!(replies[0]["error"]["code"], -32700);
    assert_eq!(replies[1]["error"]["code"], -32002);
    assert_eq!(replies[3]["result"]["tools"].as_array().unwrap().len(), 4);
    let data = |i: usize| {
        serde_json::from_str::<Value>(replies[i]["result"]["content"][0]["text"].as_str().unwrap())
            .unwrap()
    };
    assert_eq!(data(4)["ok"], true);
    assert_eq!(data(5)[0]["code"], "K1003");
    assert_eq!(data(6)[0]["name"], "main");
    assert_eq!(data(7)[0]["name"], "on_gateway");
    assert_eq!(data(8)["ok"], false);
    for r in &replies[9..] {
        assert_eq!(r["error"]["code"], -32602)
    }
}

#[test]
fn published_declarations_match_the_sdk_sources() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap();
    assert!(
        Command::new("python3")
            .current_dir(root)
            .args(["-B", "tools/api_index.py", "--check"])
            .status()
            .unwrap()
            .success()
    );
}

use std::{
    fs,
    io::{BufRead, BufReader},
    path::PathBuf,
};
struct Server(std::process::Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
struct Fixture(PathBuf);
impl Fixture {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!("kurumi-mcp-{label}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        fs::create_dir(path.join("src")).unwrap();
        fs::create_dir(path.join("tests")).unwrap();
        fs::write(
            path.join("kurumi.toml"),
            "[package]\nname = \"demo\"\n[dependencies]\nother = { path = \"../outside\" }\n",
        )
        .unwrap();
        fs::write(
            path.join("src/main.krm"),
            "import math.answer\nfn main() { print(answer()) }",
        )
        .unwrap();
        fs::write(
            path.join("src/math.krm"),
            "pub fn answer() -> int { return 42 }",
        )
        .unwrap();
        fs::write(path.join("tests/demo_test.krm"), "fn main() { print(42) }").unwrap();
        Self(path)
    }
    fn session(&self, approve: bool) -> impl FnMut(&str, Value) -> Value {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_kurumi"));
        cmd.arg("mcp").arg("--workspace").arg(&self.0);
        if approve {
            cmd.args(["--allow-test", "tests/demo_test.krm"]);
        }
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = child.stdin.take().unwrap();
        let mut output = BufReader::new(child.stdout.take().unwrap());
        let child = Server(child);
        writeln!(
            input,
            "{}",
            json!({"jsonrpc":"2.0","id":0,"method":"initialize"})
        )
        .unwrap();
        writeln!(
            input,
            "{}",
            json!({"jsonrpc":"2.0","method":"notifications/initialized"})
        )
        .unwrap();
        let mut line = String::new();
        output.read_line(&mut line).unwrap();
        move |name, args| {
            let _keep = &child;
            writeln!(input,"{}",json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":args}})).unwrap();
            line.clear();
            output.read_line(&mut line).unwrap();
            serde_json::from_str::<Value>(&line).unwrap()["result"]["structuredContent"].clone()
        }
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn workspace_snapshot_bounds_and_imports() {
    let w = Fixture::new("paths");
    let mut call = w.session(false);
    assert_eq!(call("workspace", json!({}))["data"]["name"], "demo");
    assert_eq!(call("dependencies", json!({}))["data"], json!(["other"]));
    assert_eq!(
        call("tests", json!({}))["data"],
        json!(["tests/demo_test.krm"])
    );
    assert_eq!(
        call("modules", json!({}))["data"].as_array().unwrap().len(),
        3
    );
    assert_eq!(
        call("workspace_symbols", json!({}))["data"]["symbols"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    let check = call("project_check", json!({}));
    assert_eq!(check["data"]["ok"], true, "{check}");
    assert!(call("format", json!({"path":"src/main.krm"}))["data"]["text"].is_string());
    assert_eq!(
        call("run_test", json!({"path":"tests/demo_test.krm"}))["code"],
        "TEST_DISABLED"
    );
    for path in [
        "../outside.krm",
        "/etc/passwd",
        "src/../kurumi.toml",
        "src/main.krm;id",
    ] {
        assert_eq!(call("format", json!({"path":path}))["code"], "PATH_DENIED");
    }
    let module = w.0.join("src/math.krm");
    fs::write(&module, "pub fn answer() -> int { return missing }").unwrap();
    assert_eq!(
        call("project_diagnostics", json!({}))["data"]["diagnostics"][0]["file"],
        "src/math.krm"
    );
    fs::write(&module, "x".repeat(65537)).unwrap();
    assert_eq!(call("modules", json!({}))["code"], "WORKSPACE_INVALID");
    fs::remove_file(&module).unwrap();
    fs::hard_link(w.0.join("kurumi.toml"), &module).unwrap();
    assert_eq!(call("modules", json!({}))["code"], "WORKSPACE_INVALID");
    fs::remove_file(&module).unwrap();
    std::os::unix::fs::symlink("../../outside", &module).unwrap();
    assert_eq!(call("modules", json!({}))["code"], "WORKSPACE_INVALID");
}
#[test]
fn test_approval_is_bound_to_the_original_bytes() {
    let w = Fixture::new("modified");
    let mut call = w.session(true);
    assert_eq!(
        call(
            "run_test",
            json!({"path":"tests/demo_test.krm","args":";id"})
        )["code"],
        "INVALID_ARGUMENT"
    );
    fs::write(w.0.join("tests/demo_test.krm"), "fn main() {}").unwrap();
    assert_eq!(
        call("run_test", json!({"path":"tests/demo_test.krm"}))["code"],
        "TEST_NOT_APPROVED"
    );
}
#[test]
#[ignore = "requires Linux user namespaces and bubblewrap"]
fn approved_standalone_native_test() {
    let w = Fixture::new("approved");
    let mut call = w.session(true);
    let response = call("run_test", json!({"path":"tests/demo_test.krm"}));
    assert_eq!(response["data"]["code"], "PASS", "{response}");
}
