//! Tests for manifest escaping, symlink rejection, and lockfile integrity enforcement.
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn tmp(name: &str) -> PathBuf {
    let p = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("manifest-integrity-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}

fn kurumi() -> &'static str {
    env!("CARGO_BIN_EXE_kurumi")
}

fn make_package(dir: &Path, name: &str, version: &str, src: &str) {
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(
        dir.join("package.toml"),
        format!("[package]\nname = \"{name}\"\nversion = \"{version}\"\n"),
    )
    .unwrap();
    fs::write(dir.join("src/lib.krm"), src).unwrap();
}

fn init_app(dir: &Path) {
    let out = Command::new(kurumi())
        .args(["init", dir.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
}

#[test]
fn manifest_and_lockfile_escape_quotes_and_backslashes_roundtrip() {
    let root = tmp("escape");
    let app = root.join("app");
    init_app(&app);
    let pkg_name = "quote\"pkg";
    let pkg = root.join(pkg_name);
    make_package(
        &pkg,
        "quoted",
        "1.0.0",
        "pub fn value() -> int { return 7 }\n",
    );
    // Valid TOML basic string that decodes to a version containing a quote.
    fs::write(
        pkg.join("package.toml"),
        "[package]\nname = \"quoted\"\nversion = \"1.0\\\" broken\"\n",
    )
    .unwrap();

    let add = Command::new(kurumi())
        .current_dir(&app)
        .args(["add", "quoted", "--path", pkg.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(add.status.success(), "{add:?}");

    let manifest = fs::read_to_string(app.join("kurumi.toml")).unwrap();
    assert!(
        manifest.contains("\\\""),
        "path was not TOML-escaped: {manifest}"
    );
    assert!(
        !manifest.contains("quote\"pkg"),
        "raw quote leaked into manifest: {manifest}"
    );
    let lock = fs::read_to_string(app.join("kurumi.lock")).unwrap();
    assert!(lock.contains("1.0\\\" broken"), "{lock}");
    assert!(
        !lock.contains("1.0\" broken"),
        "raw quote leaked into lockfile: {lock}"
    );

    // Parsing both files and verifying the digest must succeed.
    let check = Command::new(kurumi())
        .current_dir(&app)
        .args(["check", "src/main.krm"])
        .output()
        .unwrap();
    assert!(check.status.success(), "{check:?}");
}

#[test]
fn invalid_package_version_is_rejected_instead_of_written_to_lockfile() {
    let root = tmp("bad-version");
    let app = root.join("app");
    init_app(&app);
    let pkg = root.join("broken");
    fs::create_dir_all(pkg.join("src")).unwrap();
    fs::write(
        pkg.join("package.toml"),
        "[package]\nname = \"broken\"\nversion = \"1.0\" broken\"\n",
    )
    .unwrap();
    fs::write(
        pkg.join("src/lib.krm"),
        "pub fn value() -> int { return 1 }\n",
    )
    .unwrap();
    let add = Command::new(kurumi())
        .current_dir(&app)
        .args(["add", "broken", "--path", pkg.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!add.status.success(), "{add:?}");
    assert!(!app.join("kurumi.lock").exists());
}

#[test]
fn lockfile_mismatch_is_rejected_on_check() {
    let root = tmp("tamper");
    let app = root.join("app");
    init_app(&app);
    let pkg = root.join("dep");
    make_package(&pkg, "dep", "0.1.0", "pub fn value() -> int { return 1 }\n");
    let add = Command::new(kurumi())
        .current_dir(&app)
        .args(["add", "dep", "--path", pkg.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(add.status.success(), "{add:?}");

    // Baseline must pass.
    let ok = Command::new(kurumi())
        .current_dir(&app)
        .args(["check", "src/main.krm"])
        .output()
        .unwrap();
    assert!(ok.status.success(), "{ok:?}");

    // Source modification invalidates the recorded digest.
    fs::write(
        pkg.join("src/lib.krm"),
        "pub fn value() -> int { return 2 }\n",
    )
    .unwrap();
    let changed = Command::new(kurumi())
        .current_dir(&app)
        .args(["check", "src/main.krm"])
        .output()
        .unwrap();
    assert!(!changed.status.success(), "{changed:?}");
    let stderr = String::from_utf8_lossy(&changed.stderr);
    assert!(stderr.contains("integrity mismatch"), "{stderr}");

    // Restore source, then tamper the lockfile digest directly.
    fs::write(
        pkg.join("src/lib.krm"),
        "pub fn value() -> int { return 1 }\n",
    )
    .unwrap();
    let lock = fs::read_to_string(app.join("kurumi.lock")).unwrap();
    let tampered: String = lock
        .lines()
        .map(|line| {
            if line.starts_with("sha256 = \"") {
                format!("sha256 = \"{}\"", "0".repeat(64))
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(app.join("kurumi.lock"), tampered).unwrap();
    let bad_lock = Command::new(kurumi())
        .current_dir(&app)
        .args(["check", "src/main.krm"])
        .output()
        .unwrap();
    assert!(!bad_lock.status.success(), "{bad_lock:?}");

    // Missing lockfile with dependencies must also fail.
    fs::remove_file(app.join("kurumi.lock")).unwrap();
    let missing = Command::new(kurumi())
        .current_dir(&app)
        .args(["check", "src/main.krm"])
        .output()
        .unwrap();
    assert!(!missing.status.success(), "{missing:?}");
}

#[test]
fn symlinks_in_package_source_tree_are_rejected() {
    let root = tmp("symlink");
    let app = root.join("app");
    init_app(&app);
    let pkg = root.join("dep");
    make_package(&pkg, "dep", "0.1.0", "pub fn value() -> int { return 1 }\n");
    #[cfg(unix)]
    std::os::unix::fs::symlink("..", pkg.join("src/loop")).unwrap();
    let add = Command::new(kurumi())
        .current_dir(&app)
        .args(["add", "dep", "--path", pkg.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!add.status.success(), "{add:?}");
    let stderr = String::from_utf8_lossy(&add.stderr);
    assert!(stderr.contains("symlink"), "{stderr}");
}

fn invoke(app: &Path, args: &[&str]) -> std::process::Output {
    Command::new(kurumi())
        .current_dir(app)
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn failed_resolution_preserves_manifest_and_lock() {
    let root = tmp("rollback");
    let app = root.join("app");
    init_app(&app);
    make_package(&root.join("leaf"), "leaf", "1.0.0", "");
    assert!(
        invoke(&app, &["add", "leaf", "--path", "../leaf"])
            .status
            .success()
    );
    let before = || ["kurumi.toml", "kurumi.lock"].map(|file| fs::read(app.join(file)).unwrap());
    let original = before();
    let pkg = root.join("top");
    make_package(&pkg, "top", "1.0.0", "");
    for edge in [
        r#"leaf = { path = "../leaf", version = "^2" }"#,
        r#"top = { path = "." }"#,
        r#"leaf = { path = "../leaf", registry = "other" }"#,
        r#"leaf = { unknown = "typo" }"#,
    ] {
        fs::write(
            pkg.join("package.toml"),
            format!("[package]\nname = \"top\"\nversion = \"1.0.0\"\n[dependencies]\n{edge}\n"),
        )
        .unwrap();
        let out = invoke(&app, &["add", "top", "--path", "../top"]);
        assert!(!out.status.success(), "{edge}: {out:?}");
        assert_eq!(before(), original);
    }
}

#[test]
fn library_scaffold_and_semver_update_are_deterministic() {
    let root = tmp("semver");
    for args in [vec!["new", "app"], vec!["new", "useful", "--lib"]] {
        let out = invoke(&root, &args);
        assert!(out.status.success(), "{out:?}");
    }
    let app = root.join("app");
    let lib = root.join("useful/src/useful/lib.krm");
    assert!(lib.is_file());
    let manifest = app.join("kurumi.toml");
    fs::write(
        &manifest,
        fs::read_to_string(&manifest).unwrap() + "\n[other]\nx = 1\n",
    )
    .unwrap();
    let out = invoke(
        &app,
        &["add", "useful", "--path", "../useful", "--version", "^0.1"],
    );
    assert!(out.status.success(), "{out:?}");
    let lock = app.join("kurumi.lock");
    let initial = fs::read(&lock).unwrap();
    assert!(invoke(&app, &["update"]).status.success());
    assert_eq!(fs::read(&lock).unwrap(), initial);
    fs::write(lib, "pub fn answer() -> int { return 42 }\n").unwrap();
    assert!(!invoke(&app, &["check"]).status.success());
    assert!(invoke(&app, &["update"]).status.success());
    assert_ne!(fs::read(lock).unwrap(), initial);
    fs::write(
        app.join("src/main.krm"),
        "import useful.lib.answer\nfn main() { print(answer()) }\n",
    )
    .unwrap();
    let out = invoke(&app, &["run", "--offline"]);
    assert_eq!(out.stdout, b"42\n", "{out:?}");
}
