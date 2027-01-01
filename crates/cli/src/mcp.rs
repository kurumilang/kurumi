use crate::sources::workspace::{EXTRA, Workspace};
use kurumi_compiler::check_project;
use serde_json::{Value, json};
use std::io::{self, BufRead, Read, Write};

const FRAME: usize = 256 * 1024;
const SOURCE: usize = 64 * 1024;
const TOOLS: [(&str, &str); 4] = [
    (
        "check",
        "Type-check a single Kurumi entry buffer with embedded standard imports.",
    ),
    (
        "diagnostics",
        "Report compiler errors with zero-based byte offsets.",
    ),
    (
        "symbols",
        "List declarations in Kurumi source with UTF-16 ranges.",
    ),
    (
        "documentation",
        "Search shipped Kurumi SDK signatures by literal text.",
    ),
];

fn list(workspace: Option<&Workspace>) -> Value {
    let mut tools:Vec<_>=TOOLS.iter().map(|(name,description)|{
        let (key,limit)=if *name=="documentation"{("query",128)}else{("source",SOURCE)};
        json!({"name":name,"description":description,"annotations":{"readOnlyHint":true,"openWorldHint":false},
        "inputSchema":{"type":"object","required":[key],"additionalProperties":false,"properties":{(key):{"type":"string","maxLength":limit}}}})
    }).collect();
    if let Some(ws) = workspace {
        for &(name, description) in &EXTRA {
            if !ws.enabled(name) {
                continue;
            }
            let path = matches!(name, "format" | "run_test");
            let props = if path {
                json!({"path":{"type":"string"}})
            } else {
                json!({})
            };
            tools.push(json!({"name":name,"description":description,"annotations":{"readOnlyHint":name!="run_test","openWorldHint":false},"inputSchema":{"type":"object","required":if path{json!(["path"])}else{json!([])},"additionalProperties":false,"properties":props}}));
        }
    }
    json!({"tools":tools})
}

fn call(params: &Value, workspace: Option<&Workspace>) -> Result<Value, &'static str> {
    let name = params["name"].as_str().ok_or("Missing tool name")?;
    if EXTRA.iter().any(|t| t.0 == name) {
        return workspace
            .ok_or("WORKSPACE_DISABLED")?
            .call(name, &params["arguments"]);
    }
    let args = params["arguments"]
        .as_object()
        .filter(|a| a.len() == 1)
        .ok_or("Expected one argument")?;
    if name == "documentation" {
        let query = args
            .get("query")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|q| !q.is_empty() && q.len() <= 128)
            .ok_or("Expected a query of 1 to 128 bytes")?
            .to_ascii_lowercase();
        let records: Vec<Value> = serde_json::from_str(include_str!("../../../docs/api.json"))
            .map_err(|_| "Invalid index")?;
        let hits: Vec<_> = records
            .into_iter()
            .filter(|r| {
                let field = |key: &str| r[key].as_str().unwrap_or("");
                format!(
                    "{}.{}.{} {}",
                    field("module"),
                    field("owner"),
                    field("name"),
                    field("signature")
                )
                .replace("..", ".")
                .to_ascii_lowercase()
                .contains(&query)
            })
            .take(32)
            .collect();
        return Ok(json!(hits));
    }
    let source = args
        .get("source")
        .and_then(Value::as_str)
        .filter(|s| s.len() <= SOURCE)
        .ok_or("Expected source up to 64 KiB")?;
    if name == "symbols" {
        let mut symbols = crate::lsp::Document::new(0, source.to_owned()).symbols();
        if let Some(items) = symbols.as_array_mut() {
            items.truncate(128)
        }
        return Ok(symbols);
    }
    if !matches!(name, "check" | "diagnostics") {
        return Err("Unknown tool");
    }
    let mut text = String::new();
    let a = check_project("main.krm", &mut text, |key, _| {
        if key == "main.krm" {
            Ok(source.as_bytes().to_vec())
        } else {
            Err(io::ErrorKind::NotFound.into())
        }
    })
    .map_err(|_| "Could not check buffer")?;
    if name == "check" {
        return Ok(json!({"ok":a.diagnostics.is_empty(),"errors":a.diagnostics.len()}));
    }
    let items: Vec<_> = a
        .diagnostics
        .iter()
        .take(64)
        .map(|d| {
            let (file, span) = a.source_span(d.span);
            json!({"code":d.code,"message":d.message,"file":file,"start":span.start,"end":span.end})
        })
        .collect();
    Ok(json!(items))
}

fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}

#[derive(PartialEq)]
enum State {
    New,
    Negotiated,
    Ready,
}

fn respond(msg: Value, state: &mut State, workspace: Option<&Workspace>) -> Option<Value> {
    let id = &msg["id"];
    if msg["jsonrpc"] != "2.0"
        || !msg["method"].is_string()
        || msg.get("id").is_some() && !(id.is_string() || id.is_i64() || id.is_u64())
    {
        return Some(error(&Value::Null, -32600, "Invalid request"));
    }
    let method = msg["method"].as_str()?;
    if msg.get("id").is_none() {
        if method == "notifications/initialized" && *state == State::Negotiated {
            *state = State::Ready
        }
        return None;
    }
    let result = match method {
        "initialize" if *state == State::New => {
            *state = State::Negotiated;
            json!({"protocolVersion":"2025-06-18","capabilities":{"tools":{}},"serverInfo":{"name":"kurumi","version":env!("CARGO_PKG_VERSION")}})
        }
        "ping" => json!({}),
        _ if *state != State::Ready => {
            return Some(error(id, -32002, "Initialize the server first"));
        }
        "tools/list" => list(workspace),
        "tools/call" => match call(&msg["params"], workspace) {
            Ok(data) => {
                let text = data.to_string();
                if text.len() > 128 * 1024 {
                    return Some(error(id, -32602, "Result too large. Narrow the input."));
                }
                json!({"content":[{"type":"text","text":text}],"structuredContent":{"data":data},"isError":false})
            }
            Err(message) if workspace.is_some() => {
                json!({"content":[{"type":"text","text":message}],"structuredContent":{"code":if message.contains(' '){"INVALID_ARGUMENT"}else{message}},"isError":true})
            }
            Err(message) => return Some(error(id, -32602, message)),
        },
        _ => return Some(error(id, -32601, "Method not found")),
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}

pub fn run(workspace: Option<Workspace>) -> io::Result<u8> {
    let mut state = State::New;
    let mut input = io::stdin().lock();
    let mut out = io::stdout().lock();
    let mut line = Vec::new();
    loop {
        line.clear();
        let n = input
            .by_ref()
            .take(FRAME as u64 + 1)
            .read_until(b'\n', &mut line)?;
        if n == 0 {
            return Ok(0);
        }
        if n > FRAME {
            return Ok(2);
        }
        let reply = match serde_json::from_slice(&line) {
            Ok(msg) => respond(msg, &mut state, workspace.as_ref()),
            Err(_) => Some(error(&Value::Null, -32700, "Parse error")),
        };
        if let Some(reply) = reply {
            writeln!(out, "{reply}")?;
            out.flush()?;
        }
    }
}
