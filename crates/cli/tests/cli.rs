use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

fn invoke(args: &[&str], status: i32) -> Output {
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_kurumi"))
            .args(args)
            .output()
            .unwrap()
    };
    let out = run();
    assert_eq!(out, run());
    assert_eq!(out.status.code(), Some(status), "{args:?} {out:?}");
    out
}

#[test]
fn syntax_and_semantics() {
    let version = invoke(&["version"], 0);
    assert!(version.stdout.starts_with(b"kurumi "));
    assert!(version.stdout.ends_with(b"(native Linux x86-64)\n"));
    assert!(version.stderr.is_empty());
    assert_eq!(invoke(&["--version"], 0), version);
    assert_eq!(invoke(&["-V"], 0), version);
    assert!(
        String::from_utf8(version.stdout)
            .unwrap()
            .contains(env!("CARGO_PKG_VERSION"))
    );
    let help = invoke(&["--help"], 0);
    assert_eq!(invoke(&["-h"], 0), help);
    assert_eq!(invoke(&["help"], 0), help);
    assert!(
        String::from_utf8(help.stdout)
            .unwrap()
            .contains("syntax and semantics")
    );
    assert!(
        String::from_utf8(invoke(&["help", "build"], 0).stdout)
            .unwrap()
            .contains("kurumi build [--release] FILE.krm")
    );
    let valid = invoke(&["check", "tests/fixtures/valid.krm"], 0);
    assert_eq!(
        valid.stdout,
        b"tests/fixtures/valid.krm: OK (syntax and semantics)\n"
    );
    assert!(valid.stderr.is_empty());
    let invalid = invoke(&["check", "tests/fixtures/invalid.krm"], 1);
    assert!(invalid.stdout.is_empty());
    assert_eq!(
        String::from_utf8(invalid.stderr).unwrap(),
        include_str!("fixtures/invalid.stderr")
    );
}

#[test]
fn usage_and_io_errors() {
    for (args, expected) in [
        (vec![], "missing command"),
        (vec!["check"], "missing source file"),
        (vec!["bad"], "unknown command"),
        (vec!["run"], "missing source file"),
        (vec!["version", "x"], "unexpected arguments"),
        (vec!["--version", "x"], "unexpected arguments"),
        (vec!["-V", "x"], "unexpected arguments"),
        (vec!["help", "build", "x"], "unexpected arguments"),
        (vec!["help", "unknown"], "unknown command"),
        (vec!["check", "foo.rs"], "expected a .krm"),
        (vec!["check", "missing.krm"], "cannot read"),
    ] {
        let out = invoke(&args, 2);
        assert!(out.stdout.is_empty());
        assert!(String::from_utf8(out.stderr).unwrap().contains(expected));
    }
}

#[test]
fn bounded_input_and_no_side_effects() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("check-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("input.krm");
    let args = ["check", path.to_str().unwrap()];
    let src = b"fn main(){let age: int = \"18\"}";
    fs::write(&path, src).unwrap();
    let rejected = invoke(&args, 1);
    assert!(rejected.stdout.is_empty());
    let message = String::from_utf8(rejected.stderr).unwrap();
    assert!(message.contains("error[K1001]: expected int, found str"));
    assert!(message.contains("input.krm:1:26"));
    assert_eq!(fs::read(&path).unwrap(), src);
    let src = b"fn main(){let age: int = 18}";
    fs::write(&path, src).unwrap();
    let out = invoke(&args, 0);
    assert!(
        String::from_utf8(out.stdout)
            .unwrap()
            .contains("syntax and semantics")
    );
    assert_eq!(fs::read(&path).unwrap(), src);
    for (bytes, expected) in [
        (vec![b'/', b'/', 0xff], "K0001"),
        (vec![0xff; 4_194_305], "K0199"),
        (vec![b'\n'; 250_001], "K0199"),
        (vec![b')'; 65], "K0199"),
        (vec![b'@'; 101], "K0199"),
        (
            format!("fn f(){{return {}0}}", "!".repeat(128)).into_bytes(),
            "K0199",
        ),
        (
            format!("fn f(){{{} )}}", format!("{}\n", ")".repeat(64)).repeat(32)).into_bytes(),
            "K0199",
        ),
    ] {
        fs::write(&path, &bytes).unwrap();
        let out = invoke(&args, 1);
        let err = String::from_utf8(out.stderr).unwrap();
        assert!(
            err.lines()
                .rfind(|l| l.starts_with("error["))
                .unwrap()
                .contains(expected)
        );
        assert!(out.stdout.is_empty());
    }
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    fs::remove_file(path).unwrap();
    fs::remove_dir(dir).unwrap();
}

#[test]
fn diagnostics_report_consistent_paths_and_line_columns() {
    let base = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("diag-{}", std::process::id()));
    let sub = base.join("sub");
    fs::create_dir_all(&sub).unwrap();
    fs::write(sub.join("secret.krm"), "fn hidden() {}\npub fn ok() {}\n").unwrap();

    // K1003 without imports vs with imports keeps the exact CLI display path.
    let main = sub.join("main.krm");
    let main_arg = main.to_str().unwrap();
    fs::write(&main, "\nfn main() {\n    let x = missing\n}\n").unwrap();
    let without_import = invoke(&["check", main_arg], 1);
    let msg_without = String::from_utf8(without_import.stderr).unwrap();
    assert!(
        msg_without.contains(&format!("--> {main_arg}:3:13")),
        "{msg_without}"
    );

    fs::write(
        &main,
        "import secret.ok\nfn main() {\n    let x = missing\n}\n",
    )
    .unwrap();
    let with_import = invoke(&["check", main_arg], 1);
    let msg_with = String::from_utf8(with_import.stderr).unwrap();
    assert!(
        msg_with.contains(&format!("--> {main_arg}:3:13")),
        "{msg_with}"
    );

    // K1109 private item shows CLI display path for both primary and related sites.
    fs::write(&main, "import secret.hidden\nfn main() {}\n").unwrap();
    let priv_err = invoke(&["check", main_arg], 1);
    let msg_priv = String::from_utf8(priv_err.stderr).unwrap();
    let secret_arg = sub.join("secret.krm");
    let secret_display = secret_arg.to_str().unwrap();
    assert!(
        msg_priv.contains(&format!("--> {main_arg}:1:15")),
        "{msg_priv}"
    );
    assert!(
        msg_priv.contains(&format!("declared here at {secret_display}:1:4")),
        "{msg_priv}"
    );

    // K1107 missing module keeps CLI display path.
    fs::write(&main, "import absent.item\nfn main() {}\n").unwrap();
    let missing_mod = invoke(&["check", main_arg], 1);
    let msg_missing = String::from_utf8(missing_mod.stderr).unwrap();
    assert!(
        msg_missing.contains(&format!("--> {main_arg}:1:1")),
        "{msg_missing}"
    );

    // Invalid UTF-8 on line 2 reports line and column.
    let bad = sub.join("bad.krm");
    let bad_arg = bad.to_str().unwrap();
    fs::write(&bad, b"fn main() {}\n// \xff\n").unwrap();
    let utf8_err = invoke(&["check", bad_arg], 1);
    let msg_utf8 = String::from_utf8(utf8_err.stderr).unwrap();
    assert!(
        msg_utf8.contains("error[K0001]: invalid UTF-8")
            && msg_utf8.contains(&format!("--> {bad_arg}:2:4")),
        "{msg_utf8}"
    );

    fs::remove_dir_all(base).unwrap();
}
