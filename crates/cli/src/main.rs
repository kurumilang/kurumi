#![forbid(unsafe_code)]

mod build;

use kurumi_compiler::{MAX_BYTES, check, escape};
use std::{
    env,
    fs::File,
    io::{self, Read, Write},
    path::Path,
    process::ExitCode,
};

const USAGE:&str="Usage: kurumi version | kurumi check FILE.krm | kurumi build [--release] FILE.krm | kurumi run FILE.krm
check validates syntax and semantics. build writes a new sibling executable. run builds and runs a temporary executable.";

fn usage(message: &str) -> io::Result<u8> {
    writeln!(io::stderr(), "error: {message}\n{USAGE}")?;
    Ok(2)
}

fn run() -> io::Result<u8> {
    let mut args = env::args_os().skip(1);
    let Some(cmd) = args.next() else {
        return usage("missing command");
    };
    let mut file = args.next();
    let command = match cmd.to_str() {
        Some("version") if file.is_none() => {
            writeln!(
                io::stdout(),
                "kurumi {} (Phase 4B, native Linux x86-64)",
                env!("CARGO_PKG_VERSION")
            )?;
            return Ok(0);
        }
        Some("-h" | "--help") if file.is_none() => {
            writeln!(io::stdout(), "{USAGE}")?;
            return Ok(0);
        }
        Some("version" | "-h" | "--help") => return usage("unexpected arguments"),
        Some(c @ ("check" | "build" | "run")) => c,
        _ => return usage("unknown command"),
    };
    let release = command == "build" && file.as_ref().is_some_and(|f| f == "--release");
    if release {
        file = args.next();
    }
    if args.next().is_some() {
        return usage("unexpected arguments");
    }
    let Some(file) = file else {
        return usage("missing source file");
    };
    let path = Path::new(&file);
    if !path.extension().is_some_and(|ext| ext == "krm") {
        return usage("expected a .krm source file");
    }
    let display = path.to_string_lossy();
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|file| {
            file.take((MAX_BYTES as u64).saturating_add(1))
                .read_to_end(&mut bytes)
        })
        .map_err(|e| io::Error::other(format!("cannot read {}: {e}", escape(&display))))?;
    let result = check(&display, &bytes);
    if !result.diagnostics.is_empty() {
        let mut stderr = io::stderr().lock();
        for diagnostic in &result.diagnostics {
            stderr.write_all(result.render(diagnostic).as_bytes())?;
        }
        return Ok(1);
    }
    if command == "check" {
        writeln!(
            io::stdout(),
            "{}: OK (syntax and semantics)",
            escape(&display)
        )?;
        return Ok(0);
    }
    build::native(&result, path, release, command == "run")
}

fn main() -> ExitCode {
    match std::panic::catch_unwind(run) {
        Ok(Ok(code)) => ExitCode::from(code),
        Ok(Err(e)) => {
            eprintln!("error: {e}");
            ExitCode::from(2)
        }
        Err(_) => {
            eprintln!("internal compiler error");
            ExitCode::from(3)
        }
    }
}
