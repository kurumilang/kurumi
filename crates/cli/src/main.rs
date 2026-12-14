#![forbid(unsafe_code)]

use kurumi_compiler::{MAX_BYTES, check, escape};
use std::{
    env,
    fs::File,
    io::{self, Read, Write},
    path::Path,
    process::ExitCode,
};

const USAGE: &str = "Usage: kurumi version | kurumi check FILE.krm\nPhase 2 checks syntax and semantics. No code generation or execution.";

fn run() -> io::Result<u8> {
    let mut args = env::args_os().skip(1);
    let command = args.next();
    let arg = args.next();
    let mut stdout = io::stdout().lock();
    let mut stderr = io::stderr().lock();
    let usage_error = match command.as_deref().and_then(|s| s.to_str()) {
        Some("version") if arg.is_none() => {
            writeln!(
                stdout,
                "kurumi {} (Phase 2, syntax and semantics)",
                env!("CARGO_PKG_VERSION")
            )?;
            return Ok(0);
        }
        Some("--help" | "-h") if arg.is_none() => {
            writeln!(stdout, "{USAGE}")?;
            return Ok(0);
        }
        Some("check") if args.next().is_none() => {
            if let Some(path) = arg {
                if Path::new(&path).extension().is_some_and(|ext| ext == "krm") {
                    let display = path.to_string_lossy();
                    let mut bytes = Vec::new();
                    let read = File::open(&path).and_then(|file| {
                        file.take((MAX_BYTES as u64).saturating_add(1))
                            .read_to_end(&mut bytes)
                    });
                    if let Err(error) = read {
                        writeln!(stderr, "error: cannot read {}: {error}", escape(&display))?;
                        return Ok(2);
                    }
                    let result = check(&display, &bytes);
                    if result.diagnostics.is_empty() {
                        writeln!(stdout, "{}: OK (syntax and semantics)", escape(&display))?;
                        return Ok(0);
                    }
                    for diagnostic in &result.diagnostics {
                        stderr.write_all(result.render(diagnostic).as_bytes())?;
                    }
                    writeln!(stderr, "Phase 2: syntax and semantics")?;
                    return Ok(1);
                }
                "expected a .krm source file"
            } else {
                "missing source file"
            }
        }
        Some("check" | "version" | "-h" | "--help") => "unexpected arguments",
        None if command.is_none() => "missing command",
        _ => "unknown command",
    };
    writeln!(stderr, "error: {usage_error}\n{USAGE}")?;
    Ok(2)
}

fn main() -> ExitCode {
    match std::panic::catch_unwind(run) {
        Ok(Ok(status)) => ExitCode::from(status),
        Ok(Err(error)) => {
            eprintln!("error: cannot write output: {error}");
            ExitCode::from(2)
        }
        Err(_) => {
            eprintln!("internal compiler error");
            ExitCode::from(3)
        }
    }
}
