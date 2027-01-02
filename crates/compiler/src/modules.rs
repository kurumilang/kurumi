use crate::{
    Analysis, Ast, Diagnostic, MAX_BYTES, Span, Syntax, diagnostic::Reports, lexer, parser,
    semantic,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
};

const MAX_SOURCE: usize = 16 * 1024 * 1024;
const MAX_FILES: usize = 128;
const MAX_EDGES: usize = 1024;
const MAX_TOKENS: usize = 1_000_000;

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct File {
    pub path: String,
    pub base: usize,
    pub line: usize,
    pub id: usize,
    pub invalid: bool,
}

impl Ast {
    // Disjoint source intervals include each file's EOF. Only the rank in
    // normalized path order is used as a module ID.
    pub(crate) fn file(&self, at: usize) -> usize {
        self.files
            .partition_point(|file| file.base <= at)
            .saturating_sub(1)
    }

    pub(crate) fn module(&self, at: usize) -> usize {
        self.files.get(self.file(at)).map_or(0, |f| f.id)
    }
}

// Embedded sources go through the same parser and visibility checks as project modules.
fn standard_source(path: &str) -> Option<&'static [u8]> {
    Some(match path {
        "std/iter.krm" => include_bytes!("../../../packages/collections/src/iter.krm"),
        "std/priority_queue.krm" => include_bytes!("../stdlib/priority_queue.krm"),
        "std/queue.krm" => include_bytes!("../stdlib/queue.krm"),
        "std/deque.krm" => include_bytes!("../stdlib/deque.krm"),
        "std/text.krm" => include_bytes!("../stdlib/text.krm"),
        "std/args.krm" => include_bytes!("../stdlib/args.krm"),
        "std/config.krm" => include_bytes!("../stdlib/config.krm"),
        "std/log.krm" => include_bytes!("../stdlib/log.krm"),
        "std/csv.krm" => include_bytes!("../stdlib/csv.krm"),
        "std/walk.krm" => include_bytes!("../stdlib/walk.krm"),
        "std/duration.krm" => include_bytes!("../stdlib/duration.krm"),
        _ => return None,
    })
}

/// Check an entry snapshot and its reachable imports. The reader supplies
/// bounded snapshots by normalized relative path, with the entry requested first.
pub fn check_project<'a>(
    entry: &'a str,
    text: &'a mut String,
    mut read: impl FnMut(&str, usize) -> io::Result<Vec<u8>>,
) -> io::Result<Analysis<'a>> {
    text.clear();
    let mut ast = Ast::default();
    let mut starts = Vec::new();
    let mut fallback_locations = BTreeMap::new();
    let mut reports = Reports::default();
    let mut pending = BTreeMap::from([(entry.to_owned(), Span::default())]);
    let mut seen = BTreeSet::new();
    let mut remaining = MAX_SOURCE;
    let mut tokens_left = MAX_TOKENS;
    while let Some((path, origin)) = pending.pop_first() {
        if reports.stopped() {
            break;
        }
        let first = seen.is_empty();
        seen.insert(path.clone());
        let limit = remaining.min(MAX_BYTES);
        let snapshot = if !first && let Some(source) = standard_source(&path) {
            Ok(source.to_vec())
        } else {
            read(&path, limit + 1)
        };
        let bytes = match snapshot {
            Err(e) if !first && e.kind() == io::ErrorKind::NotFound => {
                reports.push(Diagnostic::error(
                    "K1107",
                    origin,
                    "imported module not found",
                ));
                continue;
            }
            other => other?,
        };
        if !first {
            text.push('\n');
        }
        let base = text.len();
        ast.files.push(File {
            path,
            base,
            line: starts.len(),
            id: 0,
            invalid: false,
        });
        starts.push(base);
        let zero = Span {
            start: base,
            end: base,
        };
        if bytes.len() > limit {
            ast.files.last_mut().unwrap().invalid = true;
            fallback_locations.insert(base, (1, 1));
            reports.push(Diagnostic::limit(
                zero,
                if limit == MAX_BYTES {
                    "source exceeds 4 MiB"
                } else {
                    "project source exceeds 16 MiB"
                },
            ));
            break;
        }
        remaining -= bytes.len();
        if bytes.starts_with("\u{feff}".as_bytes()) {
            ast.files.last_mut().unwrap().invalid = true;
            fallback_locations.insert(base, (1, 1));
            text.push('\u{feff}');
            reports.push(Diagnostic::error(
                "K0001",
                Span {
                    start: base,
                    end: base + 3,
                },
                "UTF-8 byte order mark is not allowed",
            ));
            continue;
        }
        match std::str::from_utf8(&bytes) {
            Ok(src) => text.push_str(src),
            Err(e) => {
                let valid_len = e.valid_up_to();
                let start = base + valid_len;
                let valid = std::str::from_utf8(&bytes[..valid_len]).unwrap_or("");
                fallback_locations.insert(start, crate::prefix_location(valid));
                ast.files.last_mut().unwrap().invalid = true;
                // Reserve the invalid snapshot's interval without decoding it.
                text.extend(std::iter::repeat_n(' ', bytes.len()));
                reports.push(Diagnostic::error(
                    "K0001",
                    Span {
                        start,
                        end: start + 1,
                    },
                    "invalid UTF-8",
                ));
                continue;
            }
        }
        let before = reports.len();
        let mut tokens = Vec::new();
        lexer::scan(
            text,
            base,
            tokens_left,
            &mut tokens,
            &mut starts,
            &mut reports,
        );
        if reports.stopped() {
            break;
        }
        tokens_left -= tokens.len() - 1;
        let from = ast.imports.len();
        parser::parse(text, &mut tokens, &mut ast, &mut reports);
        if reports.stopped() || reports.len() != before {
            continue;
        }
        for (edge, &id) in ast.imports.iter().enumerate().skip(from) {
            let node = &ast.nodes[id];
            let Syntax::Import { path, .. } = &node.syntax else {
                unreachable!()
            };
            if edge >= MAX_EDGES {
                reports.push(Diagnostic::limit(node.span, "import edge limit exceeded"));
                break;
            }
            if is_virtual_std(path) {
                continue;
            }
            if !seen.contains(path) && !pending.contains_key(path) {
                if seen.len() + pending.len() >= MAX_FILES {
                    reports.push(Diagnostic::limit(node.span, "module count limit exceeded"));
                    break;
                }
                pending.insert(path.clone(), node.span);
            }
        }
    }
    let mut files: Vec<_> = ast.files.iter_mut().collect();
    files.sort_by(|a, b| a.path.cmp(&b.path));
    for (id, f) in files.into_iter().enumerate() {
        f.id = id;
    }
    let mut roots = std::mem::take(&mut ast.roots);
    roots.sort_by_key(|&id| ast.module(ast.nodes[id].span.start));
    ast.roots = roots;
    let mut imports = std::mem::take(&mut ast.imports);
    imports.sort_by_key(|&id| ast.module(ast.nodes[id].span.start));
    ast.imports = imports;
    if reports.len() == 0 {
        check_cycles(&ast, &mut reports);
    }
    let semantics = (reports.len() == 0).then(|| semantic::analyze(text, &ast, &mut reports));
    let mut diagnostics = reports.finish();
    diagnostics.sort_by_key(|d| (d.code == "K0199", ast.module(d.span.start)));
    Ok(Analysis {
        path: entry,
        text: Some(text),
        tokens: vec![],
        ast,
        starts,
        fallback_locations,
        diagnostics,
        semantics,
    })
}

fn is_virtual_std(path: &str) -> bool {
    matches!(
        path,
        "std/math.krm"
            | "std/env.krm"
            | "std/path.krm"
            | "std/fs.krm"
            | "std/time.krm"
            | "std/rand.krm"
            | "std/process.krm"
            | "std/crypto.krm"
            | "std/regex.krm"
            | "std/crypto/random.krm"
            | "std/bridge.krm"
            | "std/json.krm"
            | "std/bytes.krm"
            | "std/encoding.krm"
            | "std/task.krm"
    )
}

fn check_cycles(ast: &Ast, reports: &mut Reports) {
    let mut edges = vec![Vec::new(); ast.files.len()];
    for &id in &ast.imports {
        let node = &ast.nodes[id];
        if let Syntax::Import { path, .. } = &node.syntax {
            if is_virtual_std(path) {
                continue;
            }
            let to = ast
                .files
                .iter()
                .find(|f| f.path == *path)
                .expect("discovery loaded every import");
            edges[ast.module(node.span.start)].push((to.id, node.span));
        }
    }
    // Recursion is bounded by MAX_FILES, independent of import multiplicity.
    fn visit(
        id: usize,
        edges: &[Vec<(usize, Span)>],
        stack: &mut Vec<usize>,
        done: &mut [bool],
        ast: &Ast,
        reports: &mut Reports,
    ) {
        if done[id] || reports.stopped() {
            return;
        }
        stack.push(id);
        for &(next, span) in &edges[id] {
            if let Some(at) = stack.iter().position(|&i| i == next) {
                let path = stack[at..]
                    .iter()
                    .chain([&next])
                    .map(|&i| crate::escape(&ast.files.iter().find(|f| f.id == i).unwrap().path))
                    .collect::<Vec<_>>()
                    .join(" -> ");
                reports.push(Diagnostic::error(
                    "K1108",
                    span,
                    format!("import cycle: {path}"),
                ));
                break;
            }
            visit(next, edges, stack, done, ast, reports);
        }
        stack.pop();
        done[id] = true;
    }
    let mut done = vec![false; edges.len()];
    visit(
        ast.module(0),
        &edges,
        &mut Vec::new(),
        &mut done,
        ast,
        reports,
    );
}
