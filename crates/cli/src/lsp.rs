// Full-document synchronization. Editor buffers are never executed or written to disk.
mod navigation;
use kurumi_compiler::{Analysis, MAX_BYTES, Span, Syntax, check_project, parse};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::{self, BufRead, Read, Write},
};

const MAX_FRAME: usize = 8 * MAX_BYTES;
const MAX_OPEN_BYTES: usize = 16 * MAX_BYTES;

fn frame(input: &mut impl BufRead) -> io::Result<Option<Vec<u8>>> {
    let mut length = None;
    let mut headers = input.take(8192);
    loop {
        let mut line = String::new();
        if headers.read_line(&mut line)? == 0 {
            if headers.limit() == 8192 {
                return Ok(None);
            }
            return Err(io::Error::other("invalid LSP header"));
        }
        if line == "\r\n" {
            break;
        }
        let (name, value) = line
            .split_once(':')
            .ok_or_else(|| io::Error::other("malformed header"))?;
        if name.eq_ignore_ascii_case("Content-Length") {
            if length.is_some() {
                return Err(io::Error::other("duplicate length"));
            }
            length = value
                .trim()
                .parse::<usize>()
                .ok()
                .filter(|&n| n <= MAX_FRAME);
            if length.is_none() {
                return Err(io::Error::other("invalid length"));
            }
        }
    }
    let mut body = vec![0; length.ok_or_else(|| io::Error::other("missing length"))?];
    input.read_exact(&mut body)?;
    Ok(Some(body))
}

fn send(out: &mut impl Write, value: Value) -> io::Result<()> {
    let body = value.to_string();
    write!(out, "Content-Length: {}\r\n\r\n{}", body.len(), body)?;
    out.flush()
}

pub(crate) struct Document {
    version: i64,
    text: String,
    starts: Vec<usize>,
}

impl Document {
    pub(crate) fn new(version: i64, text: String) -> Self {
        let starts = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(i, _)| i + 1))
            .collect();
        Self {
            version,
            text,
            starts,
        }
    }
    fn position(&self, byte: usize) -> Value {
        let byte = self.text.floor_char_boundary(byte.min(self.text.len()));
        let line = self.starts.partition_point(|&i| i <= byte) - 1;
        let character = self.text[self.starts[line]..byte].encode_utf16().count();
        json!({"line":line,"character":character})
    }
    fn range(&self, span: Span) -> Value {
        json!({"start":self.position(span.start),"end":self.position(span.end)})
    }
    fn analyze<'a>(
        &self,
        uri: &str,
        docs: &BTreeMap<String, Document>,
        entry: &'a str,
        text: &'a mut String,
    ) -> io::Result<Analysis<'a>> {
        let path = url::Url::parse(uri)
            .ok()
            .and_then(|u| u.to_file_path().ok());
        let mut sources = None;
        check_project(entry, text, |key, limit| {
            if key == entry {
                return Ok(self.text.as_bytes().to_vec());
            }
            let path = path.as_ref().ok_or(io::ErrorKind::NotFound)?;
            if let Ok(target) = url::Url::from_file_path(path.with_file_name(key))
                && let Some(doc) = docs.get(target.as_str())
            {
                return Ok(doc.text.as_bytes()[..limit.min(doc.text.len())].to_vec());
            }
            if sources.is_none() {
                sources = Some(crate::sources::Sources::new(path)?);
            }
            sources.as_mut().unwrap().read(key.as_ref(), limit)
        })
    }

    fn diagnostics(&self, uri: &str, docs: &BTreeMap<String, Document>) -> Vec<Value> {
        let entry = entry_name(uri);
        let mut text = String::new();
        let checked = self.analyze(uri, docs, &entry, &mut text);
        let Ok(analysis) = checked else {
            return vec![
                json!({"range":self.range(Span::default()),"severity":1,"source":"kurumi","message":"Cannot read project imports. Check the manifest, lockfile and module paths."}),
            ];
        };
        analysis.diagnostics.iter().filter_map(|d| {
            let (file, span) = analysis.source_span(d.span);
            if file != entry || (d.code == "K1008" && span.start == self.text.len()) {
                return None;
            }
            Some(json!({"range":self.range(span),"severity":1,"source":"kurumi","code":d.code,"message":d.message}))
        }).collect()
    }
    fn edits(&self) -> Value {
        let parsed = parse("buffer.krm", self.text.as_bytes());
        if parsed.diagnostics.is_empty()
            && let Some(output) = crate::format::render(&self.text, &parsed.tokens)
            && output != self.text
        {
            return json!([{"range":self.range(Span{start:0,end:self.text.len()}),"newText":output}]);
        }
        json!([])
    }
    pub(crate) fn symbols(&self) -> Value {
        let parsed = parse("buffer.krm", self.text.as_bytes());
        let mut symbols = Vec::new();
        for &id in parsed
            .ast
            .roots
            .iter()
            .flat_map(|id| match &parsed.ast.nodes[*id].syntax {
                Syntax::Impl { methods, .. } => methods.as_slice(),
                _ => std::slice::from_ref(id),
            })
        {
            let node = &parsed.ast.nodes[id];
            let (name, kind) = match node.syntax {
                Syntax::Function { name, .. } => (name, 12),
                Syntax::Struct { name, .. } => (name, 23),
                Syntax::Protocol { name, .. } => (name, 11),
                Syntax::TypeAlias { name, .. } => (name, 5),
                Syntax::Enum { name, .. } => (name, 10),
                Syntax::Const { name, .. } => (name, 14),
                _ => continue,
            };
            symbols.push(json!({"name":self.text[name.start..name.end],"kind":kind,"range":self.range(node.span),"selectionRange":self.range(name)}));
        }
        Value::Array(symbols)
    }
}

fn entry_name(uri: &str) -> String {
    url::Url::parse(uri)
        .ok()
        .and_then(|u| u.to_file_path().ok())
        .and_then(|p| p.file_name()?.to_str().map(str::to_owned))
        .unwrap_or_else(|| "buffer.krm".to_string())
}

fn error(id: &Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}

pub fn run() -> io::Result<u8> {
    let mut input = io::stdin().lock();
    let mut out = io::stdout().lock();
    let mut docs = BTreeMap::<String, Document>::new();
    let mut skipped = BTreeMap::<String, i64>::new();
    let mut initialized = false;
    let mut shutdown = false;
    while let Some(bytes) = frame(&mut input)? {
        let Ok(msg) = serde_json::from_slice::<Value>(&bytes) else {
            send(&mut out, error(&Value::Null, -32700, "Parse error"))?;
            continue;
        };
        let id = &msg["id"];
        let Some(method) = msg["method"].as_str() else {
            continue;
        };
        if method == "exit" {
            return Ok(u8::from(!shutdown));
        }
        let params = &msg["params"];
        let doc = &params["textDocument"];
        let uri = doc["uri"].as_str().unwrap_or("");
        let result = match method {
            "initialize" if !initialized && msg.get("id").is_some() => {
                initialized = true;
                json!({"capabilities":{"positionEncoding":"utf-16","textDocumentSync":1,"documentFormattingProvider":true,"documentSymbolProvider":true,
                "definitionProvider":true,"referencesProvider":true,"hoverProvider":true,"workspaceSymbolProvider":true,
                "renameProvider":{"prepareProvider":true},"signatureHelpProvider":{"triggerCharacters":["(",","]},
                "completionProvider":{"triggerCharacters":["."]},
                "semanticTokensProvider":{"full":true,"legend":{"tokenTypes":["function","parameter","variable","type"],"tokenModifiers":[]}}}})
            }
            _ if !initialized || shutdown || method == "initialize" => {
                if msg.get("id").is_some() {
                    send(
                        &mut out,
                        error(
                            id,
                            if initialized { -32600 } else { -32002 },
                            "Invalid server state",
                        ),
                    )?;
                }
                continue;
            }
            "shutdown" => {
                shutdown = true;
                Value::Null
            }
            "textDocument/didOpen" | "textDocument/didChange" | "textDocument/didClose" => {
                if uri.is_empty() || uri.len() > 8192 {
                    continue;
                }
                let mut report = json!({"uri":uri,"diagnostics":[]});
                if method == "textDocument/didClose" {
                    docs.remove(uri);
                    skipped.remove(uri);
                } else {
                    let Some(version) = doc["version"].as_i64() else {
                        continue;
                    };
                    let text = if method == "textDocument/didOpen" {
                        doc["text"].as_str()
                    } else {
                        if docs
                            .get(uri)
                            .map(|d| d.version)
                            .or_else(|| skipped.get(uri).copied())
                            .is_none_or(|v| v >= version)
                        {
                            continue;
                        }
                        params["contentChanges"]
                            .as_array()
                            .and_then(|v| v.last())
                            .filter(|v| v.get("range").is_none())
                            .and_then(|v| v["text"].as_str())
                    };
                    let Some(text) = text else { continue };
                    docs.remove(uri);
                    skipped.remove(uri);
                    report["version"] = json!(version);
                    if text.len() <= MAX_BYTES
                        && docs.len() < 256
                        && docs.values().map(|d| d.text.len()).sum::<usize>() + text.len()
                            <= MAX_OPEN_BYTES
                    {
                        let buffer = Document::new(version, text.to_owned());
                        report["diagnostics"] = Value::Array(buffer.diagnostics(uri, &docs));

                        docs.insert(uri.to_owned(), buffer);
                    } else {
                        if skipped.len() < 256 {
                            skipped.insert(uri.to_owned(), version);
                        }
                        send(
                            &mut out,
                            json!({"jsonrpc":"2.0","method":"window/logMessage","params":{"type":2,"message":"Kurumi document limit exceeded"}}),
                        )?;
                    }
                }
                send(
                    &mut out,
                    json!({"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":report}),
                )?;
                continue;
            }
            "workspace/symbol" => {
                let query = params["query"].as_str().unwrap_or("").to_lowercase();
                let mut result = Vec::new();
                'files: for (path, buffer) in &docs {
                    if let Value::Array(symbols) = buffer.symbols() {
                        for symbol in symbols {
                            if symbol["name"]
                                .as_str()
                                .is_some_and(|name| name.to_lowercase().contains(&query))
                            {
                                result.push(json!({"name":symbol["name"],"kind":symbol["kind"],"location":{"uri":path,"range":symbol["selectionRange"]}}));
                                if result.len() >= 512 {
                                    break 'files;
                                }
                            }
                        }
                    }
                }
                Value::Array(result)
            }
            "textDocument/definition"
            | "textDocument/references"
            | "textDocument/hover"
            | "textDocument/prepareRename"
            | "textDocument/rename"
            | "textDocument/signatureHelp"
            | "textDocument/completion"
            | "textDocument/semanticTokens/full" => {
                let Some(buffer) = docs.get(uri) else {
                    send(&mut out, error(id, -32602, "Document is not open"))?;
                    continue;
                };
                match buffer.navigate(method, params, uri, &docs) {
                    Ok(result) => result,
                    Err(message) => {
                        send(&mut out, error(id, -32602, message))?;
                        continue;
                    }
                }
            }
            "textDocument/formatting" | "textDocument/documentSymbol" => {
                let Some(buffer) = docs.get(uri) else {
                    send(&mut out, error(id, -32602, "Document is not open"))?;
                    continue;
                };
                if method.ends_with("formatting") {
                    buffer.edits()
                } else {
                    buffer.symbols()
                }
            }
            _ => {
                if msg.get("id").is_some() {
                    send(&mut out, error(id, -32601, "Method not found"))?;
                }
                continue;
            }
        };
        if msg.get("id").is_some() {
            send(&mut out, json!({"jsonrpc":"2.0","id":id,"result":result}))?;
        }
    }
    Ok(0)
}
