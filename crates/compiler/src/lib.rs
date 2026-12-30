#![forbid(unsafe_code)]

mod diagnostic;
mod layout;
mod lexer;
pub mod mir;
mod modules;
mod parser;
pub use modules::check_project;
mod semantic;

pub use diagnostic::{Diagnostic, Severity, escape};
pub use layout::{Field, Layout, LayoutKind};
pub use lexer::{Kind, Token};
pub use parser::{Ast, Node, NodeId, Syntax};

pub use semantic::{MathConst, MathFn, Semantics, StdFn, Symbol, Type};

#[derive(Debug, PartialEq, Eq)]
pub enum CompileError {
    Limit(&'static str),
    Internal(String),
}

impl std::fmt::Display for CompileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Limit(message) => f.write_str(message),
            Self::Internal(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for CompileError {}

pub const MAX_BYTES: usize = 4 * 1024 * 1024;

/// Half-open byte offsets in an analysis. Use Analysis::source_span for local coordinates.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

use std::collections::BTreeMap;

#[derive(Debug)]
pub struct Analysis<'a> {
    pub path: &'a str,
    pub text: Option<&'a str>,
    pub tokens: Vec<Token>,
    pub ast: Ast,
    pub semantics: Option<Semantics>,
    pub diagnostics: Vec<Diagnostic>,
    starts: Vec<usize>,
    fallback_locations: BTreeMap<usize, (usize, usize)>,
}

pub(crate) fn prefix_location(valid_utf8: &str) -> (usize, usize) {
    let mut row = 1usize;
    let mut last_nl = 0usize;
    for (idx, b) in valid_utf8.bytes().enumerate() {
        if b == b'\n' {
            row = row.saturating_add(1);
            last_nl = idx + 1;
        }
    }
    let col = valid_utf8[last_nl..].chars().count().saturating_add(1);
    (row, col)
}

impl Analysis<'_> {
    pub fn source_span(&self, span: Span) -> (&str, Span) {
        match self.ast.files.get(self.ast.file(span.start)) {
            Some(f) => (
                &f.path,
                Span {
                    start: span.start.saturating_sub(f.base),
                    end: span.end.saturating_sub(f.base),
                },
            ),
            None => (self.path, span),
        }
    }

    pub fn location(&self, byte: usize) -> Option<(usize, usize)> {
        if let Some(&loc) = self.fallback_locations.get(&byte) {
            return Some(loc);
        }
        let (row, col) = self.global_location(byte)?;
        let file = self.ast.files.get(self.ast.file(byte));
        if file.is_some_and(|f| f.invalid) {
            return None;
        }
        Some((row.saturating_sub(file.map_or(0, |f| f.line)), col))
    }

    fn global_location(&self, byte: usize) -> Option<(usize, usize)> {
        let text = self.text?;
        let line = self.starts.partition_point(|&offset| offset <= byte);
        let prefix = text.get(self.starts[line.saturating_sub(1)]..byte)?;
        Some((line, prefix.chars().count().saturating_add(1)))
    }
}

pub fn check<'a>(path: &'a str, bytes: &'a [u8]) -> Analysis<'a> {
    let mut result = parse(path, bytes);
    if result.diagnostics.is_empty()
        && let Some(text) = result.text
    {
        let mut reports = diagnostic::Reports::default();
        result.semantics = Some(semantic::analyze(text, &result.ast, &mut reports));
        result.diagnostics = reports.finish();
    }
    result
}

/// Parse a source snapshot without requiring an executable entry point.
pub fn parse<'a>(path: &'a str, bytes: &'a [u8]) -> Analysis<'a> {
    let mut result = Analysis {
        path,
        text: None,
        tokens: Vec::new(),
        ast: Ast::default(),
        diagnostics: Vec::new(),
        semantics: None,
        starts: vec![0],
        fallback_locations: BTreeMap::new(),
    };
    if bytes.len() > MAX_BYTES {
        result.fallback_locations.insert(0, (1, 1));
        result
            .diagnostics
            .push(Diagnostic::limit(Span::default(), "source exceeds 4 MiB"));
        return result;
    }
    const BOM: &[u8] = "\u{feff}".as_bytes();
    if bytes.starts_with(BOM) {
        result.fallback_locations.insert(0, (1, 1));
        result.diagnostics.push(Diagnostic::error(
            "K0001",
            Span {
                start: 0,
                end: BOM.len(),
            },
            "UTF-8 byte order mark is not allowed",
        ));
        return result;
    }
    let text = match std::str::from_utf8(bytes) {
        Ok(s) => s,
        Err(err) => {
            let start = err.valid_up_to();
            let valid = std::str::from_utf8(&bytes[..start]).unwrap_or("");
            result
                .fallback_locations
                .insert(start, prefix_location(valid));
            result.diagnostics.push(Diagnostic::error(
                "K0001",
                Span {
                    start,
                    end: start.saturating_add(1),
                },
                "invalid UTF-8",
            ));
            return result;
        }
    };
    result.text = Some(text);
    let mut reports = diagnostic::Reports::default();
    lexer::scan(
        text,
        0,
        usize::MAX,
        &mut result.tokens,
        &mut result.starts,
        &mut reports,
    );
    if !reports.stopped() {
        parser::parse(text, &mut result.tokens, &mut result.ast, &mut reports);
    }
    result.diagnostics = reports.finish();
    result
}

#[cfg(test)]
mod tests;
