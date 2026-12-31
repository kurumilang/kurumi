use crate::staging::{Staging, output_parent};
use kurumi_compiler::{Analysis, Kind, MAX_BYTES, escape};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::Path,
};

pub fn run(input: &Analysis<'_>, path: &Path, check_only: bool) -> io::Result<u8> {
    let text = input
        .text
        .ok_or_else(|| io::Error::other("missing source text"))?;
    let Some(output) = render(text, &input.tokens) else {
        writeln!(io::stderr(), "error: formatted source exceeds 4 MiB")?;
        return Ok(1);
    };
    if output == text {
        return Ok(0);
    }
    if check_only {
        writeln!(io::stderr(), "{}: needs formatting", escape(input.path))?;
        return Ok(1);
    }
    replace(path, text, &output)?;
    Ok(0)
}

// Only horizontal whitespace changes. Newlines are tokens, and any comment
// belongs to the gap before the following newline or EOF.
pub(crate) fn render(text: &str, tokens: &[kurumi_compiler::Token]) -> Option<String> {
    use Kind::*;
    let mut out = std::string::String::with_capacity(text.len());
    let mut depth = 0usize;
    let mut start = true;
    let mut previous = Eof;
    let mut prefix = false;
    let mut end = 0;
    for token in tokens {
        let kind = token.kind;
        let gap = text[end..token.span.start].trim_start_matches([' ', '\t']);
        let raw = &text[token.span.start..token.span.end];
        end = token.span.end;
        let newline = matches!(kind, Nl | Eof);
        if matches!(
            kind,
            RBrace | RParen | RBracket | TypeClose | TypeCloseAssign
        ) {
            depth -= 1;
        }
        if start && (!newline || !gap.is_empty()) {
            let continued = matches!(
                previous,
                Arrow
                    | FatArrow
                    | TypeCloseAssign
                    | Colon
                    | Assign
                    | AddAssign
                    | SubAssign
                    | MulAssign
                    | DivAssign
                    | Or
                    | And
                    | Eq
                    | Ne
                    | Lt
                    | Le
                    | Gt
                    | Ge
                    | Plus
                    | Minus
                    | Star
                    | Slash
                    | Percent
                    | Bang
            );
            let indent = 4 * (depth + usize::from(continued));
            out.extend(std::iter::repeat_n(' ', indent));
        } else if !start {
            let tight = prefix
                || matches!(
                    previous,
                    LParen | LBracket | Dot | DotDot | DotDotEq | TypeOpen
                )
                || matches!(
                    kind,
                    TypeOpen
                        | TypeClose
                        | TypeCloseAssign
                        | Question
                        | RParen
                        | RBracket
                        | Comma
                        | Colon
                        | Dot
                        | DotDot
                        | DotDotEq
                )
                || matches!(
                    (previous, kind),
                    (Ident | Type, LParen)
                        | (Ident | RParen | RBracket, LBracket)
                        | (LBrace, RBrace)
                        | (LBracket, RBracket)
                );
            if !gap.is_empty() || (!newline && !tight) {
                out.push(' ');
            }
        }
        out.push_str(gap);
        if kind == TypeCloseAssign {
            out.push_str("> =");
        } else {
            out.push_str(raw);
        }
        if out.len() > MAX_BYTES {
            return None;
        }
        start = newline;
        if !newline {
            if matches!(kind, LParen | LBrace | LBracket | TypeOpen) {
                depth += 1;
            }
            prefix = kind == Bang
                || (kind == Minus
                    && !matches!(
                        previous,
                        Ident | Integer | Float | RParen | RBrace | RBracket | Question
                    ));
            previous = kind;
        }
    }
    Some(out)
}

#[cfg(unix)]
fn replace(path: &Path, original: &str, output: &str) -> io::Result<()> {
    use std::os::unix::fs::MetadataExt;
    let mut source = File::options().read(true).write(true).open(path)?;
    source.try_lock()?;
    let meta = source.metadata()?;
    if meta.permissions().readonly()
        || !meta.is_file()
        || meta.nlink() != 1
        || meta.mode() & 0o7000 != 0
    {
        return Err(io::Error::other(
            "refusing to replace read-only, linked or special file",
        ));
    }
    let staging = Staging::new(output_parent(path))?;
    let temp = staging.0.join("formatted");
    let mut file = File::create_new(&temp)?;
    let staged = file.metadata()?;
    if (meta.uid(), meta.gid()) != (staged.uid(), staged.gid()) {
        return Err(io::Error::other("cannot preserve source ownership"));
    }
    file.write_all(output.as_bytes())?;
    file.set_permissions(meta.permissions())?;
    file.sync_all()?;

    // Detect a competing edit before publishing by same-filesystem rename.
    let mut current = Vec::new();
    (&mut source)
        .take(original.len() as u64 + 1)
        .read_to_end(&mut current)?;
    let latest = path.symlink_metadata()?;
    if current != original.as_bytes()
        || latest.nlink() != 1
        || (latest.dev(), latest.ino(), latest.mode()) != (meta.dev(), meta.ino(), meta.mode())
    {
        return Err(io::Error::other("source changed during formatting"));
    }
    fs::rename(temp, path)
}

#[cfg(not(unix))]
fn replace(_: &Path, _: &str, _: &str) -> io::Result<()> {
    Err(io::Error::other("in-place formatting requires Unix"))
}
