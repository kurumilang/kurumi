use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Output, Stdio};

fn run(command: &str, input: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_kurumi"))
        .arg(command)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn repl_retains_definitions_recovers_and_does_not_replay_effects() {
    let out=run("repl",b":def fn twice(x: int) -> int { return x * 2 }\ntwice(21)\n:run print(\"once\")\n:def fn broken(\ntwice(2)\n:reset\ntwice(3)\n5 + 6\n:quit\n0\n");
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, b"42\nonce\n4\n11\n");
    assert!(String::from_utf8_lossy(&out.stderr).contains("undefined name"));
}

fn exchange(messages: Vec<Value>) -> Vec<Value> {
    let mut input = Vec::new();
    for mut msg in messages {
        msg["jsonrpc"] = json!("2.0");
        let body = msg.to_string();
        write!(input, "Content-Length: {}\r\n\r\n{body}", body.len()).unwrap();
    }
    let out = run("lsp", &input);
    assert!(out.status.success(), "{out:?}");
    let mut replies = Vec::new();
    let mut text = std::str::from_utf8(&out.stdout).unwrap();
    while !text.is_empty() {
        let (head, body) = text.split_once("\r\n\r\n").unwrap();
        let n = head
            .strip_prefix("Content-Length: ")
            .unwrap()
            .parse::<usize>()
            .unwrap();
        let (msg, tail) = body.split_at(n);
        replies.push(serde_json::from_str(msg).unwrap());
        text = tail;
    }
    replies
}

#[test]
fn editor_sync_uses_utf16_and_rejects_stale_changes() {
    let uri = "untitled:sample";
    let prefix = "fn main() { print(\"🌍\")\n    let s = \"🌍\" + ";
    let source = format!("{prefix}missing\n}}\n");
    let replies = exchange(vec![
        json!({"id":1,"method":"initialize"}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"version":1,"text":source}}}),
        json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":3},"contentChanges":[{"text":"fn main(){print(1)}\n"}]}}),
        json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":2},"contentChanges":[{"text":"fn broken("}]}}),
        json!({"id":2,"method":"textDocument/documentSymbol","params":{"textDocument":{"uri":uri}}}),
        json!({"id":"fmt","method":"textDocument/formatting","params":{"textDocument":{"uri":uri}}}),
        json!({"method":"textDocument/didClose","params":{"textDocument":{"uri":uri}}}),
        json!({"id":4,"method":"textDocument/documentSymbol","params":{"textDocument":{"uri":uri}}}),
        json!({"id":5,"method":"shutdown"}),
        json!({"method":"exit"}),
    ]);
    assert_eq!(replies.len(), 8, "{replies:?}");
    assert_eq!(replies[0]["result"]["capabilities"]["textDocumentSync"], 1);
    let diag = &replies[1]["params"]["diagnostics"][0];
    assert_eq!(diag["code"], "K1003", "{diag}");
    assert_eq!(
        diag["range"]["start"],
        json!({"line":1,"character":prefix.lines().last().unwrap().encode_utf16().count()})
    );
    assert_eq!(replies[2]["params"]["diagnostics"], json!([]));
    assert_eq!(replies[2]["params"]["version"], 3);
    assert_eq!(replies[3]["result"][0]["name"], "main");
    assert_eq!(replies[4]["id"], "fmt");
    assert_eq!(
        replies[4]["result"][0]["newText"],
        "fn main() { print(1) }\n"
    );
    assert_eq!(replies[5]["params"]["diagnostics"], json!([]));
    assert_eq!(replies[6]["error"]["code"], -32602);
    assert_eq!(replies[7]["result"], Value::Null);
}

#[test]
fn server_rejects_truncated_duplicate_and_oversize_frames() {
    for input in [
        "Content-Length: 9\r\n\r\n{}",
        "Content-Length: 2\r\nContent-Length: 2\r\n\r\n{}",
        "Content-Length: 999999999\r\n\r\n",
    ] {
        let out = run("lsp", input.as_bytes());
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
    }
}

#[test]
fn multiline_declaration_and_statement() {
    let out = run("repl", b":def fn inc(x: int) -> int {\n return x + 1\n}\n:run if true {\n print(inc(2))\n}\ninc(4)\n");
    assert_eq!(out.stdout, b"3\n5\n", "{out:?}");
}

#[test]
fn imports_preserve_semantic_errors() {
    let replies = exchange(vec![
        json!({"id":1,"method":"initialize"}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":"untitled:module","version":1,"text":"import std.json.get_int\nfn main() { print(missing) }\n"}}}),
    ]);
    assert_eq!(
        replies[1]["params"]["diagnostics"][0]["code"], "K1003",
        "{replies:?}"
    );
}

#[test]
fn oversized_buffers_recover_on_smaller_full_sync() {
    let uri = "untitled:large";
    let replies = exchange(vec![
        json!({"id":1,"method":"initialize"}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"version":1,"text":" ".repeat(kurumi_compiler::MAX_BYTES + 1)}}}),
        json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":2},"contentChanges":[{"text":"fn main(){print(missing)}"}]}}),
    ]);
    assert_eq!(replies[1]["method"], "window/logMessage");
    assert_eq!(replies[3]["params"]["version"], 2);
    assert_eq!(replies[3]["params"]["diagnostics"][0]["code"], "K1003");
}

#[test]
fn module_reads_open_sibling_before_disk() {
    let replies = exchange(vec![
        json!({"id":1,"method":"initialize"}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":"file:///sample%20project/helper.krm","version":1,"text":"pub fn value() -> int { return 7 }"}}}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":"file:///sample%20project/main.krm","version":1,"text":"import helper.value\nfn main() { print(value()) }"}}}),
        json!({"id":2,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///sample%20project/main.krm"},"position":{"line":1,"character":19}}}),
    ]);
    assert_eq!(
        replies[3]["result"]["uri"], "file:///sample%20project/helper.krm",
        "{replies:?}"
    );
    assert_eq!(replies[3]["result"]["range"]["start"]["character"], 7);
    assert_eq!(
        replies[2]["params"]["diagnostics"],
        json!([]),
        "{replies:?}"
    );
}

#[test]
fn repl_cancels_incomplete_blocks_and_recovers_from_large_input() {
    let mut input = vec![b'x'; kurumi_compiler::MAX_BYTES + 8];
    input.extend_from_slice(b"\n:run if true {\n:cancel\n1 + 2\n");
    let out = run("repl", &input);
    assert_eq!(out.stdout, b"3\n");
    assert!(String::from_utf8_lossy(&out.stderr).contains("4 MiB"));
}

#[test]
fn navigation_respects_binding_identity_and_utf16_offsets() {
    let uri = "untitled:example";
    let source = "fn add(x: int, y: int) -> int { return x + y }\nfn main() {\n    let item = 3\n    print(\"🌍\")\n    print(add(item, item))\n}\nfn other(item: int) { print(item) }\n";
    let request = |id, method: &str, line, character| json!({"id":id,"method":format!("textDocument/{method}"),"params":{"textDocument":{"uri":uri},"position":{"line":line,"character":character},"context":{"includeDeclaration":true},"newName":"count"}});
    let mut collision = request(9, "rename", 4, 15);
    collision["params"]["newName"] = json!("add");
    let replies = exchange(vec![
        json!({"id":0,"method":"initialize"}),
        json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"version":8,"text":source}}}),
        request(1, "definition", 4, 15),
        request(2, "references", 4, 15),
        request(3, "hover", 4, 11),
        request(4, "signatureHelp", 4, 21),
        request(5, "rename", 4, 15),
        request(6, "completion", 4, 15),
        request(7, "semanticTokens/full", 0, 0),
        json!({"id":8,"method":"workspace/symbol","params":{"query":"oth"}}),
        collision,
        request(10, "rename", 4, 11),
        request(11, "definition", 3, 12),
        json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":9},"contentChanges":[{"text":"import std.iter.ma"}]}}),
        request(12, "completion", 0, 18),
        json!({"id":13,"method":"shutdown"}),
        json!({"method":"exit"}),
    ]);
    let response = |id: i32| replies.iter().find(|m| m["id"] == id).unwrap();
    assert_eq!(replies[1]["params"]["diagnostics"], json!([]));
    assert_eq!(
        response(1)["result"]["range"]["start"],
        json!({"line":2,"character":8})
    );
    assert_eq!(response(2)["result"].as_array().unwrap().len(), 3);
    assert!(
        response(3)["result"]["contents"]["value"]
            .as_str()
            .unwrap()
            .contains("add(x: int")
    );
    assert_eq!(response(4)["result"]["activeParameter"], 1);
    let change = &response(5)["result"]["documentChanges"][0];
    assert_eq!(change["textDocument"]["version"], 8, "{}", response(5));
    assert_eq!(change["edits"].as_array().unwrap().len(), 3);
    assert!(
        response(6)["result"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["label"] == "item" && v["detail"] == "int"),
        "{}",
        response(6)
    );
    assert!(!response(7)["result"]["data"].as_array().unwrap().is_empty());
    assert_eq!(response(8)["result"][0]["name"], "other");
    assert_eq!(response(9)["error"]["code"], -32602);
    assert_eq!(response(10)["error"]["code"], -32602);
    assert!(response(11)["result"].is_null());
    assert_eq!(response(12)["result"][0]["label"], "std.iter.map");
}
