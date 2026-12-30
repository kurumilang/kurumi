use crate::{Analysis, Span};
use std::borrow::Cow;

const MAX_REPORTS: usize = 100;
const WIDTH: usize = 120;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Error,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: Severity,
    pub code: &'static str,
    pub message: Cow<'static, str>,
    pub span: Span,
    pub related: Option<(Span, &'static str)>,
    pub help: Option<&'static str>,
}

impl Diagnostic {
    pub(crate) fn error(
        code: &'static str,
        span: Span,
        message: impl Into<Cow<'static, str>>,
    ) -> Self {
        Self {
            severity: Severity::Error,
            code,
            message: message.into(),
            span,
            related: None,
            help: None,
        }
    }
    pub(crate) fn limit(span: Span, message: &'static str) -> Self {
        Self::error("K0199", span, message)
    }
}

#[derive(Default)]
pub(crate) struct Reports(Vec<Diagnostic>);

impl Reports {
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn stopped(&self) -> bool {
        self.0.last().is_some_and(|d| d.code == "K0199")
    }
    pub fn push(&mut self, mut d: Diagnostic) {
        if self.stopped() {
            return;
        }
        if self.0.len() == MAX_REPORTS {
            self.0.pop();
            if d.code != "K0199" {
                d = Diagnostic::limit(d.span, "too many diagnostics");
            }
        }
        self.0.push(d);
    }
    pub fn finish(mut self) -> Vec<Diagnostic> {
        // Stable sort preserves emission order for identical locations and codes.
        self.0
            .sort_by_key(|d| (d.code == "K0199", d.span.start, d.code));
        self.0
    }
}

fn append(out: &mut String, c: char) {
    if c.is_control()
        || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'|'\u{200e}'|'\u{200f}'|'\u{61c}'|'\u{2028}'|'\u{2029}')
    {
        out.extend(c.escape_unicode());
    } else {
        out.push(c);
    }
}

pub fn escape(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        append(&mut out, c);
    }
    out
}

fn expand(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if c == '\t' {
            out.push_str("    ");
        } else {
            append(&mut out, c);
        }
    }
    out
}

// Only expand the neighborhood of the label, even on a multi-megabyte line.
fn excerpt(line: &str, start: usize, length: usize) -> (String, usize, usize) {
    let left = line[..start]
        .char_indices()
        .rev()
        .nth(WIDTH)
        .map_or(0, |(i, _)| i);
    let right = line[start..]
        .char_indices()
        .nth(WIDTH + 1)
        .map_or(line.len(), |(i, _)| start.saturating_add(i));
    let rendered = expand(&line[left..right]);
    let pos = expand(&line[left..start]).chars().count();
    let end = line.floor_char_boundary(right.min(start.saturating_add(length)));
    let size = expand(&line[start..end]).chars().count().max(1);
    let total = rendered.chars().count();
    if total <= WIDTH {
        return (rendered, pos, size);
    }
    let offset = pos
        .saturating_sub(WIDTH / 2)
        .min(total.saturating_sub(WIDTH - 3));
    let prefix = if offset > 0 { "..." } else { "" };
    let room = WIDTH.saturating_sub(prefix.len());
    let suffix = if total.saturating_sub(offset) > room {
        "..."
    } else {
        ""
    };
    let take = room.saturating_sub(suffix.len());
    let body: String = rendered.chars().skip(offset).take(take).collect();
    let col = pos.saturating_sub(offset);
    (
        format!("{prefix}{body}{suffix}"),
        prefix.len().saturating_add(col),
        size.min(take.saturating_sub(col).max(1)),
    )
}

impl Analysis<'_> {
    pub fn render(&self, d: &Diagnostic) -> String {
        let multi = !self.ast.imports.is_empty() || self.ast.files.len() > 1;
        self.render_with(d, |graph_path| {
            if multi {
                graph_path.to_owned()
            } else {
                self.path.to_owned()
            }
        })
    }

    pub fn render_with(&self, d: &Diagnostic, display: impl Fn(&str) -> String) -> String {
        let file = self.ast.files.get(self.ast.file(d.span.start));
        let multi = !self.ast.imports.is_empty() || self.ast.files.len() > 1;
        let path = escape(&match file {
            Some(f) => display(&f.path),
            None => self.path.to_owned(),
        });
        let mut out = format!("error[{}]: {}\n", d.code, d.message);
        let start = d.span.start;
        if let (Some(text), Some((row, col))) = (self.text, self.global_location(start))
            && !file.is_some_and(|f| f.invalid)
        {
            let first = self.starts[row.saturating_sub(1)];
            // A lexer budget may stop indexing before the next physical line.
            let last = self.starts.get(row).copied().unwrap_or_else(|| {
                text[first..].find('\n').map_or(text.len(), |offset| {
                    first.saturating_add(offset).saturating_add(1)
                })
            });
            let row = row.saturating_sub(file.map_or(0, |f| f.line));
            let raw = &text[first..last];
            let line = raw
                .strip_suffix("\r\n")
                .or_else(|| raw.strip_suffix('\n'))
                .unwrap_or(raw);
            let (body, indent, len) = excerpt(
                line,
                start.saturating_sub(first).min(line.len()),
                d.span.end.saturating_sub(start),
            );
            out.push_str(&format!(
                " --> {path}:{row}:{col}\n {row} | {body}\n {} | {}{}\n",
                " ".repeat(row.to_string().len()),
                " ".repeat(indent),
                "^".repeat(len)
            ));
        } else if let Some((row, col)) = self.location(start) {
            out.push_str(&format!(" --> {path}:{row}:{col}\n"));
        } else {
            let start = start.saturating_sub(file.map_or(0, |f| f.base));
            out.push_str(&format!(" --> {path}:byte {start}\n"));
        }
        if let Some((span, label)) = d.related
            && let Some((row, col)) = self.location(span.start)
        {
            let other = self.ast.files.get(self.ast.file(span.start));
            let prefix = other
                .filter(|_| multi)
                .map_or_else(String::new, |f| format!("{}:", escape(&display(&f.path))));
            out.push_str(&format!("   = {label} at {prefix}{row}:{col}\n"));
        }
        if let Some(help) = d.help {
            out.push_str(&format!("   = help: {help}\n"));
        }
        out
    }
}
