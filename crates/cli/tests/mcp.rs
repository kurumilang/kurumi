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
