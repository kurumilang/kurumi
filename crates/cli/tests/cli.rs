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
    assert!(
        version
            .stdout
            .ends_with(b"(Phase 3B, native Linux x86-64)\n")
    );
    assert!(
        String::from_utf8(version.stdout)
            .unwrap()
            .contains(env!("CARGO_PKG_VERSION"))
    );
    assert!(
        String::from_utf8(invoke(&["--help"], 0).stdout)
            .unwrap()
            .contains("syntax and semantics")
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
