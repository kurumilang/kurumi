#![forbid(unsafe_code)]

mod build;
mod format;
mod lsp;
mod manifest;
mod mcp;
mod repl;
mod sources;
mod staging;

use kurumi_compiler::{MAX_BYTES, check_project, escape, parse};
use std::{
    env,
    io::{self, IsTerminal, Write},
    path::Path,
    process::ExitCode,
};

const USAGE: &str = "Usage: kurumi [--version | -V | version] | kurumi repl | kurumi lsp | kurumi mcp [--workspace DIR [--allow-test PATH]] | kurumi help [COMMAND] | kurumi new DIR [--lib] | kurumi init DIR | kurumi update | kurumi pack DIR | kurumi fetch | kurumi add NAME --path DIR | kurumi remove NAME | kurumi tree | kurumi clean | kurumi test [DIR] | kurumi check [--format=json] [FILE.krm] | kurumi fmt [--check] FILE.krm | kurumi build [--release] [FILE.krm] | kurumi run [FILE.krm]
check validates syntax and semantics. fmt formats in place unless --check is set. build writes a new sibling executable. run builds and runs a temporary executable.";

fn use_color() -> bool {
    io::stderr().is_terminal()
        && env::var_os("NO_COLOR").is_none_or(|v| v.is_empty())
        && env::var_os("TERM").is_none_or(|v| v != "dumb")
}

fn colorize_diagnostic(rendered: &str) -> String {
    let mut out = String::with_capacity(rendered.len() + 64);
    for line in rendered.split_inclusive('\n') {
        if let Some(rest) = line.strip_prefix("error[")
            && let Some((code, tail)) = rest.split_once("]: ")
        {
            out.push_str("\x1b[1;31merror[");
            out.push_str(code);
            out.push_str("]\x1b[0m: \x1b[1m");
            out.push_str(tail.trim_end_matches('\n'));
            out.push_str("\x1b[0m\n");
        } else if let Some(rest) = line.strip_prefix(" --> ") {
            out.push_str(" \x1b[1;34m-->\x1b[0m ");
            out.push_str(rest);
        } else if let Some(rest) = line.strip_prefix("   = ") {
            out.push_str("   \x1b[1;36m=\x1b[0m ");
            out.push_str(rest);
        } else {
            out.push_str(line);
        }
    }
    out
}

fn usage(message: &str) -> io::Result<u8> {
    writeln!(io::stderr(), "error: {message}\n{USAGE}")?;
    Ok(2)
}

fn command_help(subcommand: Option<&str>) -> io::Result<u8> {
    let text = match subcommand {
        Some("version") => {
            "Usage: kurumi version | kurumi --version | kurumi -V\nPrint compiler version information."
        }
        Some("mcp") => {
            "Usage: kurumi mcp [--workspace DIR [--allow-test PATH]]\nServe read-only source and documentation tools over standard input and output."
        }
        Some("lsp") => {
            "Usage: kurumi lsp\nServe diagnostics, symbols and formatting over standard input and output."
        }
        Some("repl") => {
            "Usage: kurumi repl\nEvaluate expressions. Use :def, :run, :reset or :quit."
        }
        Some("check") => {
            "Usage: kurumi check FILE.krm\nValidate syntax and semantics without emitting an executable."
        }
        Some("fmt") => {
            "Usage: kurumi fmt [--check] FILE.krm\nFormat FILE.krm in place, or verify formatting when --check is set."
        }
        Some("build") => {
            "Usage: kurumi build [--release] FILE.krm\nCompile FILE.krm to a new sibling native executable."
        }
        Some("run") => {
            "Usage: kurumi run [FILE.krm]\nCompile FILE.krm (or kurumi.toml entry) to a temporary executable and run it."
        }
        Some("new") => "Usage: kurumi new DIR [--lib]\nCreate an application or library package.",
        Some("pack") => "Usage: kurumi pack DIR\nWrite a source bundle to a local registry.",
        Some("fetch") => "Usage: kurumi fetch\nRestore locked package snapshots.",
        Some("update") => "Usage: kurumi update\nResolve dependencies and refresh kurumi.lock.",
        Some("init") => {
            "Usage: kurumi init DIR\nCreate a new Kurumi project with kurumi.toml and src/main.krm."
        }
        Some("add") => {
            "Usage: kurumi add NAME (--path DIR | --git URL --rev COMMIT | --registry DIR) [--version REQ]\nAdd a package and refresh kurumi.lock. Registry packages require --version."
        }
        Some("remove") => {
            "Usage: kurumi remove NAME\nRemove a dependency from kurumi.toml and update kurumi.lock."
        }
        Some("tree") => {
            "Usage: kurumi tree\nDisplay resolved project dependencies and native ABI metadata."
        }
        Some("clean") => {
            "Usage: kurumi clean\nRemove built native artifacts for the current Kurumi project."
        }
        Some("test") => {
            "Usage: kurumi test [DIR]\nDiscover and execute *_test.krm native test programs."
        }
        _ => return usage("unknown command"),
    };
    writeln!(io::stdout(), "{text}")?;
    Ok(0)
}

fn run() -> io::Result<u8> {
    let mut args = env::args_os().skip(1);
    let Some(cmd) = args.next() else {
        return usage("missing command");
    };
    let mut file = args.next();
    if matches!(
        cmd.to_str(),
        Some("build" | "run" | "check" | "test" | "tree")
    ) && file.as_deref().is_some_and(|f| f == "--offline")
    {
        file = args.next();
    }
    let command = match cmd.to_str() {
        Some("version" | "--version" | "-V") if file.is_none() => {
            writeln!(
                io::stdout(),
                "kurumi {} (native Linux x86-64)",
                env!("CARGO_PKG_VERSION")
            )?;
            return Ok(0);
        }
        Some("-h" | "--help" | "help") if file.is_none() => {
            writeln!(io::stdout(), "{USAGE}")?;
            return Ok(0);
        }
        Some("help") => {
            if args.next().is_some() {
                return usage("unexpected arguments");
            }
            return command_help(file.as_deref().and_then(|s| s.to_str()));
        }
        Some("version" | "--version" | "-V" | "-h" | "--help") => {
            return usage("unexpected arguments");
        }
        Some("mcp") if file.is_none() => return mcp::run(None),
        Some("mcp") if file.as_deref() == Some(std::ffi::OsStr::new("--workspace")) => {
            let Some(root) = args.next() else {
                return usage("missing workspace");
            };
            let approved = match args.next() {
                None => None,
                Some(flag) if flag == "--allow-test" => {
                    match args.next().and_then(|a| a.into_string().ok()) {
                        Some(key) if args.next().is_none() => Some(key),
                        _ => return usage("expected one test path"),
                    }
                }
                _ => return usage("unexpected arguments"),
            };
            return mcp::run(Some(sources::workspace::Workspace::open(
                std::path::Path::new(&root),
                approved,
            )?));
        }
        Some("lsp") if file.is_none() => return lsp::run(),
        Some("repl") if file.is_none() => return repl::run(),
        Some("lsp" | "repl" | "mcp") => return usage("unexpected arguments"),
        Some("init") => {
            let Some(dir) = file else {
                return usage("missing project directory");
            };
            if args.next().is_some() {
                return usage("unexpected arguments");
            }
            return manifest::cmd_init(Path::new(&dir));
        }
        Some("add") => {
            let Some(dep_name) = file.as_deref().and_then(|s| s.to_str()) else {
                return usage("missing package name");
            };
            return manifest::cmd_add(dep_name, args.collect());
        }
        Some("new") => {
            let Some(dir) = file else {
                return usage("missing project directory");
            };
            let library = match args.next() {
                None => false,
                Some(v) if v == "--lib" => true,
                _ => return usage("expected --lib"),
            };
            if args.next().is_some() {
                return usage("unexpected arguments");
            }
            return manifest::cmd_new(Path::new(&dir), library);
        }
        Some("pack") if file.is_some() && args.next().is_none() => {
            return manifest::cmd_pack(Path::new(file.as_ref().unwrap()));
        }
        Some("fetch") if file.is_none() => return manifest::cmd_fetch(),
        Some("update") if file.is_none() => return manifest::cmd_update(),
        Some("remove") => {
            let Some(dep_name) = file.as_deref().and_then(|s| s.to_str()) else {
                return usage("missing package name");
            };
            if args.next().is_some() {
                return usage("unexpected arguments");
            }
            return manifest::cmd_remove(dep_name);
        }
        Some("tree") => {
            if file.is_some() {
                return usage("unexpected arguments");
            }
            return manifest::cmd_tree();
        }
        Some("clean") => {
            if file.is_some() {
                return usage("unexpected arguments");
            }
            return manifest::cmd_clean();
        }
        Some("test") => {
            if args.next().is_some() {
                return usage("unexpected arguments");
            }
            let root = file
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| std::path::PathBuf::from("."));
            return run_tests(&root);
        }
        Some(c @ ("check" | "build" | "run" | "fmt")) => c,
        _ => return usage("unknown command"),
    };
    let release = command == "build" && file.as_ref().is_some_and(|f| f == "--release");
    let check_only = command == "fmt" && file.as_ref().is_some_and(|f| f == "--check");
    let json_diag = command == "check" && file.as_ref().is_some_and(|f| f == "--format=json");
    if release || check_only || json_diag {
        file = args.next();
    }
    if args.next().is_some() {
        return usage("unexpected arguments");
    }
    let file = match file {
        Some(f) => std::path::PathBuf::from(f),
        None if matches!(command, "check" | "build" | "run")
            && Path::new("kurumi.toml").is_file() =>
        {
            let text = std::fs::read_to_string("kurumi.toml")?;
            manifest::parse_project_manifest(&text)?.entry
        }
        None => return usage("missing source file"),
    };
    let path = file.as_path();
    if !path.extension().is_some_and(|ext| ext == "krm") {
        return usage("expected a .krm source file");
    }
    let display = path.to_string_lossy();
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::other("missing source name"))?;
    let mut sources = sources::Sources::new(path)?;
    let mut text = String::new();
    let bytes;
    let entry = name.to_string_lossy();
    let result = if command == "fmt" {
        bytes = sources.read(Path::new(name), MAX_BYTES + 1)?;
        parse(&display, &bytes)
    } else {
        let mut checked = check_project(&entry, &mut text, |key, limit| {
            let file = if key == entry {
                Path::new(name)
            } else {
                Path::new(key)
            };
            sources
                .read(file, limit)
                .map_err(|e| io::Error::new(e.kind(), format!("cannot read {}: {e}", escape(key))))
        })?;
        checked.path = &display;
        checked
    };
    drop(sources);
    if !result.diagnostics.is_empty() {
        let mut stderr = io::stderr().lock();
        let parent = path.parent().filter(|p| !p.as_os_str().is_empty());
        let format_path = |graph_path: &str| -> String {
            if graph_path == entry {
                display.clone().into_owned()
            } else if let Some(dir) = parent {
                dir.join(graph_path).to_string_lossy().into_owned()
            } else {
                graph_path.to_owned()
            }
        };
        if json_diag {
            let mut items = Vec::with_capacity(result.diagnostics.len());
            for diagnostic in &result.diagnostics {
                let (src_file, _) = result.source_span(diagnostic.span);
                let shown = format_path(src_file);
                let (line, col) = result.location(diagnostic.span.start).unwrap_or((1, 1));
                items.push(format!(
                    "{{\"code\":{},\"severity\":\"error\",\"file\":{},\"line\":{line},\"col\":{col},\"message\":{}}}",
                    json_str(diagnostic.code),
                    json_str(&shown),
                    json_str(&diagnostic.message),
                ));
            }
            writeln!(io::stdout(), "[{}]", items.join(","))?;
            return Ok(1);
        }
        let color = use_color();
        for diagnostic in &result.diagnostics {
            let rendered = result.render_with(diagnostic, format_path);
            if color {
                stderr.write_all(colorize_diagnostic(&rendered).as_bytes())?;
            } else {
                stderr.write_all(rendered.as_bytes())?;
            }
        }
        return Ok(1);
    }
    if command == "fmt" {
        return format::run(&result, path, check_only);
    }
    if command == "check" {
        if json_diag {
            writeln!(io::stdout(), "[]")?;
        } else {
            writeln!(
                io::stdout(),
                "{}: OK (syntax and semantics)",
                escape(&display)
            )?;
        }
        return Ok(0);
    }
    build::native(&result, path, release, command == "run")
}

fn json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                use std::fmt::Write;
                let _ = write!(&mut out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn run_tests(root: &Path) -> io::Result<u8> {
    let files = manifest::discover_test_files(root)?;
    if files.is_empty() {
        writeln!(io::stdout(), "running 0 tests")?;
        return Ok(0);
    }
    writeln!(io::stdout(), "running {} test(s)", files.len())?;
    let exe = env::current_exe()?;
    let mut passed = 0usize;
    let mut failed = 0usize;
    for test_file in &files {
        let out = std::process::Command::new(&exe)
            .arg("run")
            .arg(test_file)
            .output()?;
        if out.status.success() {
            passed += 1;
            writeln!(io::stdout(), "test {} ... ok", test_file.display())?;
        } else {
            failed += 1;
            writeln!(io::stdout(), "test {} ... FAILED", test_file.display())?;
            if !out.stderr.is_empty() {
                io::stderr().write_all(&out.stderr)?;
            }
        }
    }
    writeln!(
        io::stdout(),
        "\ntest result: {}. {} passed; {} failed",
        if failed == 0 { "ok" } else { "FAILED" },
        passed,
        failed
    )?;
    Ok(if failed == 0 { 0 } else { 1 })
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
