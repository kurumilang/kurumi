// Navigation uses declaration IDs from the same analysis as diagnostics.
// Only the entry buffer receives edits. Imported modules remain read-only.
use super::*;
use kurumi_compiler::{Analysis, Kind, Node, Symbol};

fn declaration(node: &Node) -> Option<(Span, u32)> {
    Some(match node.syntax {
        Syntax::Function { name, .. } => (name, 0),
        Syntax::Parameter { name, .. } | Syntax::LambdaParam { name, .. } => (name, 1),
        Syntax::Binding { name, .. }
        | Syntax::TupleBind { name, .. }
        | Syntax::Const { name, .. } => (name, 2),
        Syntax::Struct { name, .. }
        | Syntax::Protocol { name, .. }
        | Syntax::Enum { name, .. }
        | Syntax::TypeAlias { name, .. } => (name, 3),
        Syntax::For { var, .. } | Syntax::ForIn { var, .. } => (var, 2),
        _ => return None,
    })
}

fn usage(node: &Node) -> Option<Span> {
    Some(match node.syntax {
        Syntax::Name | Syntax::Type => node.span,
        Syntax::Call { name, .. }
        | Syntax::Assignment { name, .. }
        | Syntax::MethodCall { name, .. } => name,
        Syntax::IndexAssign { target, .. } => target,
        _ => return None,
    })
}

fn description<'a>(a: &Analysis<'a>, id: usize) -> &'a str {
    let node = &a.ast.nodes[id];
    let end = match node.syntax {
        Syntax::Function { body, .. } => a.ast.nodes[body].span.start,
        Syntax::Binding { value, .. } | Syntax::Const { value, .. } => {
            a.ast.nodes[value].span.start
        }
        Syntax::Parameter { .. } | Syntax::LambdaParam { .. } | Syntax::TypeAlias { .. } => {
            node.span.end
        }
        _ => declaration(node).unwrap().0.end,
    };
    let text = a.text.unwrap();
    let header = text
        .get(node.span.start..end)
        .unwrap_or("")
        .trim_end_matches([' ', '=', '\n', '\t', '\r']);
    &header[..header.floor_char_boundary(header.len().min(512))]
}

impl Document {
    fn offset(&self, pos: &Value) -> Option<usize> {
        let line = usize::try_from(pos["line"].as_u64()?).ok()?;
        let mut units = usize::try_from(pos["character"].as_u64()?).ok()?;
        let mut byte = *self.starts.get(line)?;
        for c in self.text[byte..].chars() {
            if units == 0 {
                break;
            }
            if matches!(c, '\n' | '\r') {
                return None;
            }
            units = units.checked_sub(c.len_utf16())?;
            byte += c.len_utf8();
        }
        (units == 0).then_some(byte)
    }

    fn signature(&self, pos: usize) -> Value {
        // Use tokens so commas in strings, comments and nested calls do not
        // change the active parameter while a call is still being typed.
        let parsed = parse("buffer.krm", self.text.as_bytes());
        let mut depth = 0usize;
        let mut active = 0usize;
        let tokens = &parsed.tokens;
        for (i, t) in tokens
            .iter()
            .enumerate()
            .rev()
            .filter(|(_, t)| t.span.start < pos)
        {
            match t.kind {
                Kind::RParen | Kind::RBracket | Kind::RBrace | Kind::TypeClose => depth += 1,
                Kind::LParen if depth == 0 && i > 0 => {
                    if i >= 2 && tokens[i - 2].kind == Kind::Dot {
                        break;
                    }
                    let name = tokens[i - 1].span;
                    for &id in &parsed.ast.roots {
                        if let Syntax::Function {
                            name: decl,
                            ref params,
                            ..
                        } = parsed.ast.nodes[id].syntax
                            && self.text[name.start..name.end] == self.text[decl.start..decl.end]
                        {
                            let parameters: Vec<_> = params
                                .iter()
                                .map(|&p| {
                                    let span = parsed.ast.nodes[p].span;
                                    json!({"label":&self.text[span.start..span.end]})
                                })
                                .collect();
                            return json!({"signatures":[{"label":description(&parsed,id),"parameters":parameters}],"activeSignature":0,"activeParameter":active.min(params.len().saturating_sub(1))});
                        }
                    }
                    break;
                }
                Kind::LParen | Kind::LBracket | Kind::LBrace | Kind::TypeOpen => {
                    if depth == 0 {
                        break;
                    }
                    depth -= 1
                }
                Kind::Comma if depth == 0 => active += 1,
                _ => {}
            }
        }
        Value::Null
    }

    pub(super) fn navigate(
        &self,
        method: &str,
        params: &Value,
        uri: &str,
        docs: &BTreeMap<String, Document>,
    ) -> Result<Value, &'static str> {
        let cursor = self.offset(&params["position"]);
        if method == "textDocument/signatureHelp" {
            return Ok(cursor.map_or(Value::Null, |pos| self.signature(pos)));
        }
        if method == "textDocument/completion" {
            let mut items = Vec::new();
            if let Some(pos) = cursor {
                let line = self.text[..pos]
                    .rsplit('\n')
                    .next()
                    .unwrap_or("")
                    .trim_start();
                if let Some(prefix) = line.strip_prefix("import ") {
                    let records: Vec<Value> =
                        serde_json::from_str(include_str!("../../../../docs/api.json"))
                            .map_err(|_| "Invalid module index")?;
                    let deps = url::Url::parse(uri)
                        .ok()
                        .and_then(|u| u.to_file_path().ok())
                        .and_then(|p| crate::manifest::discover_dependencies(&p).ok())
                        .unwrap_or_default();
                    let offset = pos - prefix.len();
                    for name in deps.keys().filter(|name| name.starts_with(prefix)) {
                        items.push(json!({"label":name,"kind":9,"detail":"package"}));
                    }
                    for record in records {
                        if record["owner"] != "" {
                            continue;
                        }
                        let module = record["module"].as_str().unwrap_or("");
                        let package = module.split('.').next().unwrap_or("");
                        if package != "std" && !deps.contains_key(package) {
                            continue;
                        }
                        let label = format!("{}.{}", module, record["name"].as_str().unwrap_or(""));
                        if label.starts_with(prefix) {
                            items.push(json!({"label":label,"detail":record["signature"],"kind":9,"textEdit":{"range":self.range(Span{start:offset,end:pos}),"newText":label}}));
                        }
                    }
                    return Ok(json!(items));
                }
            }
            let parsed = parse("buffer.krm", self.text.as_bytes());
            for &id in &parsed.ast.roots {
                let node = &parsed.ast.nodes[id];
                let (span, kind) = match node.syntax {
                    Syntax::Import { alias, item, .. } => (alias.unwrap_or(item), 9),
                    Syntax::Function { name, .. } => (name, 3),
                    Syntax::Const { name, .. } => (name, 21),
                    Syntax::Enum { name, .. } => (name, 13),
                    Syntax::Struct { name, .. } => (name, 22),
                    Syntax::Protocol { name, .. } => (name, 8),
                    Syntax::TypeAlias { name, .. } => (name, 7),
                    _ => continue,
                };
                items.push(json!({"label":&self.text[span.start..span.end],"kind":kind}));
            }
            if let Some(pos) = cursor {
                let mut text = String::new();
                let entry = entry_name(uri);
                if let Ok(a) = self.analyze(uri, docs, &entry, &mut text)
                    && let Some(facts) = a.semantics.as_ref()
                {
                    for node in &a.ast.nodes {
                        let ids = match &node.syntax {
                            Syntax::Block(ids) if node.span.start <= pos && pos < node.span.end => {
                                ids
                            }
                            Syntax::Function { body, params, .. }
                            | Syntax::Lambda { body, params, .. }
                                if a.ast.nodes[*body].span.start <= pos
                                    && pos < a.ast.nodes[*body].span.end =>
                            {
                                params
                            }
                            _ => continue,
                        };
                        for &id in ids {
                            let n = &a.ast.nodes[id];
                            if n.span.end > pos {
                                continue;
                            }
                            if let Some((name, 1 | 2)) = declaration(n) {
                                let ty = match facts.types[id] {
                                    Some(kurumi_compiler::Type::Int) => "int",
                                    Some(kurumi_compiler::Type::Bool) => "bool",
                                    Some(kurumi_compiler::Type::Str) => "str",
                                    Some(kurumi_compiler::Type::Float) => "f64",
                                    _ => "local",
                                };
                                items.push(json!({"label":&self.text[name.start..name.end],"kind":6,"detail":ty}));
                            }
                        }
                    }
                }
            }
            return Ok(json!(items));
        }
        let entry = entry_name(uri);
        let mut text = String::new();
        let a = self
            .analyze(uri, docs, &entry, &mut text)
            .map_err(|_| "Cannot load project")?;
        let mut occurrences = BTreeMap::new();
        for (id, node) in a.ast.nodes.iter().enumerate() {
            let (span, target, kind) = if let Some((span, kind)) = declaration(node) {
                (span, id, kind)
            } else if let Some(span) = usage(node)
                && let Some(Symbol::Declaration(target)) =
                    a.semantics.as_ref().and_then(|s| s.resolutions[id])
                && let Some((_, kind)) = declaration(&a.ast.nodes[target])
            {
                (span, target, kind)
            } else {
                continue;
            };
            if span.start < span.end && span.end <= self.text.len() {
                occurrences.insert(span.start, (span, target, kind));
            }
        }
        if method == "textDocument/semanticTokens/full" {
            let mut data = Vec::new();
            let mut previous = 0;
            let mut line = 0;
            for &(span, _, kind) in occurrences.values() {
                let next = self.starts.partition_point(|&i| i <= span.start) - 1;
                let start = if next == line {
                    previous
                } else {
                    self.starts[next]
                };
                let column = self.text[start..span.start].encode_utf16().count();
                // Kurumi identifiers are ASCII.
                data.extend([next - line, column, span.end - span.start, kind as usize, 0]);
                previous = span.start;
                line = next;
            }
            return Ok(json!({"data":data}));
        }
        let Some((span, target, _)) = cursor.and_then(|pos| {
            occurrences
                .range(..=pos)
                .next_back()
                .map(|(_, v)| *v)
                .filter(|(s, _, _)| pos <= s.end)
        }) else {
            return Ok(Value::Null);
        };
        let node = &a.ast.nodes[target];
        let decl = declaration(node).unwrap().0;
        if method == "textDocument/hover" {
            return Ok(
                json!({"range":self.range(span),"contents":{"language":"kurumi","value":description(&a,target)}}),
            );
        }
        if decl.end > self.text.len() && method == "textDocument/definition" {
            let (file, local) = a.source_span(decl);
            if file.starts_with("std/") {
                return Ok(Value::Null);
            }
            let Some(path) = url::Url::parse(uri)
                .ok()
                .and_then(|u| u.to_file_path().ok())
            else {
                return Ok(Value::Null);
            };
            let sibling = path.with_file_name(file);
            let open = url::Url::from_file_path(&sibling)
                .ok()
                .is_some_and(|u| docs.contains_key(u.as_str()));
            let destination = if !open
                && let Some((package, _)) = file.split_once('/')
                && let Ok(deps) = crate::manifest::discover_dependencies(&path)
                && let Some(root) = deps.get(package)
            {
                root.join(file)
            } else {
                sibling
            };
            let Ok(target) = url::Url::from_file_path(destination) else {
                return Ok(Value::Null);
            };
            let prefix = &text[decl.start - local.start..decl.start];
            let line = prefix.bytes().filter(|b| *b == b'\n').count();
            let character = prefix
                .rsplit('\n')
                .next()
                .unwrap_or("")
                .encode_utf16()
                .count();
            return Ok(
                json!({"uri":target.as_str(),"range":{"start":{"line":line,"character":character},"end":{"line":line,"character":character+local.end-local.start}}}),
            );
        }
        if decl.end > self.text.len() {
            return Ok(Value::Null);
        }
        if method == "textDocument/definition" {
            return Ok(json!({"uri":uri,"range":self.range(decl)}));
        }
        let hits: Vec<_> = occurrences
            .values()
            .filter(|(_, id, _)| *id == target)
            .map(|(s, _, _)| *s)
            .collect();
        if method == "textDocument/references" {
            let include = params["context"]["includeDeclaration"] == true;
            return Ok(Value::Array(
                hits.iter()
                    .filter(|s| include || s.start != decl.start)
                    .map(|s| json!({"uri":uri,"range":self.range(*s)}))
                    .collect(),
            ));
        }
        let clean = |a: &Analysis<'_>, len| {
            a.diagnostics
                .iter()
                .all(|d| d.code == "K1008" && d.span.start == len)
        };
        if !matches!(
            node.syntax,
            Syntax::Binding { .. } | Syntax::Parameter { .. } | Syntax::LambdaParam { .. }
        ) || !clean(&a, self.text.len())
        {
            return Err("Rename requires a local variable or parameter in a valid document");
        }
        if method == "textDocument/prepareRename" {
            return Ok(self.range(span));
        }
        let new = params["newName"].as_str().ok_or("Missing name")?;
        let old = &self.text[decl.start..decl.end];
        if new.is_empty()
            || new.len() > 128
            || new.as_bytes()[0].is_ascii_digit()
            || !new.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
            || new == "_"
        {
            return Err("Invalid identifier");
        }
        if new == old {
            return Ok(json!({"changes":{}}));
        }
        let parsed = parse(&entry, self.text.as_bytes());
        if parsed
            .tokens
            .iter()
            .any(|t| &self.text[t.span.start..t.span.end] == new)
        {
            return Err("Name already in use");
        }
        if self.text.len() + hits.len() * new.len() > MAX_BYTES + hits.len() * old.len() {
            return Err("Result exceeds the document limit");
        }
        let mut edited = String::with_capacity(self.text.len());
        let mut previous = 0;
        for hit in &hits {
            if hit.start < previous || &self.text[hit.start..hit.end] != old {
                return Err("Ambiguous use");
            }
            edited.push_str(&self.text[previous..hit.start]);
            edited.push_str(new);
            previous = hit.end;
        }
        edited.push_str(&self.text[previous..]);
        let revised = Document::new(self.version, edited);
        let mut updated = String::new();
        let b = revised
            .analyze(uri, docs, &entry, &mut updated)
            .map_err(|_| "Cannot validate rename")?;
        if !clean(&b, revised.text.len())
            || a.semantics.as_ref().map(|s| &s.resolutions)
                != b.semantics.as_ref().map(|s| &s.resolutions)
        {
            return Err("Rename would change name resolution");
        }
        let edits: Vec<_> = hits
            .iter()
            .map(|s| json!({"range":self.range(*s),"newText":new}))
            .collect();
        Ok(
            json!({"documentChanges":[{"textDocument":{"uri":uri,"version":self.version},"edits":edits}]}),
        )
    }
}
