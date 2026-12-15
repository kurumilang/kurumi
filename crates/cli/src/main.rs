#![forbid(unsafe_code)]

mod build;
mod format;
mod staging;

use kurumi_compiler::{MAX_BYTES, check, escape};
use std::{
    env,
    fs::File,
    io::{self, Read, Write},
    path::Path,
    process::ExitCode,
};

const USAGE:&str="Usage: kurumi version | kurumi check FILE.krm | kurumi fmt [--check] FILE.krm | kurumi build [--release] FILE.krm | kurumi run FILE.krm
check validates syntax and semantics. fmt formats in place unless --check is set. build writes a new sibling executable. run builds and runs a temporary executable.";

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
                "kurumi {} (native Linux x86-64)",
                env!("CARGO_PKG_VERSION")
            )?;
            return Ok(0);
        }
        Some("-h" | "--help") if file.is_none() => {
            writeln!(io::stdout(), "{USAGE}")?;
            return Ok(0);
        }
        Some("version" | "-h" | "--help") => return usage("unexpected arguments"),
        Some(c @ ("check" | "build" | "run" | "fmt")) => c,
        _ => return usage("unknown command"),
    };
    let release = command == "build" && file.as_ref().is_some_and(|f| f == "--release");
    let check_only = command == "fmt" && file.as_ref().is_some_and(|f| f == "--check");
    if release || check_only {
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
    if command == "fmt" && !path.symlink_metadata()?.is_file() {
        return usage("fmt requires a regular file, not a symlink");
    }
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
    if command == "fmt" {
        return format::run(&result, path, check_only);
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
