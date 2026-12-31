use kurumi_compiler::{Kind, MAX_BYTES, check, parse};
use std::io::{self, BufRead, IsTerminal, Read, Write};
use std::path::Path;

pub fn run() -> io::Result<u8> {
    let input = io::stdin();
    let mut definitions = String::new();
    let mut pending = String::new();
    let mut depth = 0usize;
    loop {
        if input.is_terminal() {
            print!("{}", if depth == 0 { "krm> " } else { "...> " });
            io::stdout().flush()?;
        }
        let mut bytes = Vec::new();
        let mut reader = input.lock();
        if reader
            .by_ref()
            .take(MAX_BYTES as u64 + 1)
            .read_until(b'\n', &mut bytes)?
            == 0
        {
            if !pending.is_empty() {
                eprintln!("incomplete block");
            }
            return Ok(0);
        }
        if bytes.len() > MAX_BYTES && !bytes.ends_with(b"\n") {
            reader.skip_until(b'\n')?;
        }
        drop(reader);
        if pending.len() + bytes.len() > MAX_BYTES {
            pending.clear();
            depth = 0;
            eprintln!("input exceeds 4 MiB");
            continue;
        }
        let Ok(part) = std::str::from_utf8(&bytes) else {
            pending.clear();
            depth = 0;
            eprintln!("expected UTF-8 input");
            continue;
        };
        if matches!(part.trim(), ":cancel" | ":quit" | ":reset") {
            pending.clear();
            depth = 0;
        }
        for token in parse("line.krm", &bytes).tokens {
            match token.kind {
                Kind::LBrace => depth += 1,
                Kind::RBrace => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
        pending.push_str(part);
        if depth > 0 {
            continue;
        }
        let input_line = std::mem::take(&mut pending);
        let line = input_line.trim();
        match line {
            "" | ":cancel" => continue,
            ":quit" => return Ok(0),
            ":reset" => {
                definitions.clear();
                continue;
            }
            ":help" => {
                println!(
                    "expression | :def DECLARATION | :run STATEMENT | :cancel | :reset | :quit"
                );
                continue;
            }
            _ => {}
        }
        // Persist only validated declarations. Never replay earlier statements.
        let declaration = line.strip_prefix(":def ");
        let source = if let Some(item) = declaration {
            format!("{definitions}{item}\nfn main() {{}}\n")
        } else if let Some(body) = line.strip_prefix(":run ") {
            format!("{definitions}fn main() {{\n{body}\n}}\n")
        } else {
            format!("{definitions}fn main() {{\nprint({line})\n}}\n")
        };
        if source.len() > MAX_BYTES {
            eprintln!("session source exceeds 4 MiB, use :reset");
            continue;
        }
        let analysis = check("repl.krm", source.as_bytes());
        if !analysis.diagnostics.is_empty() {
            for d in &analysis.diagnostics {
                eprint!("{}", analysis.render(d));
            }
        } else if let Some(item) = declaration {
            definitions.push_str(item);
            definitions.push('\n');
        } else {
            let code = crate::build::native(&analysis, Path::new("repl.krm"), false, true)?;
            if code != 0 {
                eprintln!("program exited with status {code}");
            }
        }
    }
}
