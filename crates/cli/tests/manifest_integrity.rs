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

fn ok(dir: &Path, args: &[&str]) -> String {
    let out = invoke(dir, args);
    assert!(out.status.success(), "{args:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn registry_backtracks_verifies_and_restores_offline() {
    let root = tmp("local-registry");
    let app = root.join("app");
    init_app(&app);
    let pack = |name: &str, version: &str, edges: &str| {
        let dir = root.join(name);
        make_package(&dir, name, version, "");
        fs::create_dir_all(dir.join("src").join(name)).unwrap();
        fs::write(
            dir.join(format!("src/{name}/lib.krm")),
            "pub fn answer() -> int { return 42 }\n",
        )
        .unwrap();
        fs::write(
            dir.join("package.toml"),
            format!(
                "[package]\nname = \"{name}\"\nversion = \"{version}\"\n[dependencies]\n{edges}\n"
            ),
        )
        .unwrap();
        ok(&dir, &["pack", "../registry"]);
    };
    pack("leaf", "1.1.0", "");
    pack("leaf", "1.2.0", "");
    pack("top", "1.0.0", r#"leaf = { version = "=1.1.0" }"#);
    ok(
        &app,
        &["add", "top", "--registry", "../registry", "--version", "1"],
    );
    fs::write(
        app.join("src/main.krm"),
        "import leaf.lib.answer\nfn main() { print(answer()) }\n",
    )
    .unwrap();
    let file = app.join("kurumi.toml");
    let mut text = fs::read_to_string(&file).unwrap();
    text.push_str("leaf = { registry = \"../registry\", version = \"^1\" }\n");
    fs::write(&file, &text).unwrap();
    ok(&app, &["update"]);
    let tree = ok(&app, &["tree"]);
    assert!(tree.contains("    ├── leaf v1.1.0"), "{tree}");
    let lock = app.join("kurumi.lock");
    let original = fs::read(&lock).unwrap();
    pack("top", "1.1.0", r#"leaf = { version = "^1.2" }"#);
    fs::rename(root.join("registry"), root.join("gone")).unwrap();
    assert_eq!(ok(&app, &["run", "--offline"]), "42\n");
    assert_eq!(fs::read(&lock).unwrap(), original);
    fs::rename(root.join("gone"), root.join("registry")).unwrap();
    fs::remove_dir_all(app.join(".kurumi-cache")).unwrap();
    assert!(!invoke(&app, &["check"]).status.success());
    ok(&app, &["fetch"]);
    assert_eq!(fs::read(&lock).unwrap(), original);
    ok(&app, &["update"]);
    assert!(ok(&app, &["tree"]).contains("leaf v1.2.0"));
    let current = fs::read(&lock).unwrap();
    fs::write(
        &file,
        text.replace(
            "leaf = { registry = \"../registry\"",
            "leaf = { path = \"../leaf\"",
        ),
    )
    .unwrap();
    assert!(!invoke(&app, &["update"]).status.success());
    assert_eq!(fs::read(lock).unwrap(), current);
}

#[test]
fn registry_rejects_traversal_corruption_and_cache_symlinks() {
    use sha2::{Digest, Sha256};
    let root = tmp("bad-archive");
    let app = root.join("app");
    init_app(&app);
    let dir = root.join("registry/example");
    fs::create_dir_all(&dir).unwrap();
    let args = [
        "add",
        "example",
        "--registry",
        "../registry",
        "--version",
        "1",
    ];
    let archive = dir.join("1.0.0.json");
    let checksum = dir.join("1.0.0.sha256");
    for path in [
        "../escaped.krm",
        "/escape.krm",
        "src/../../escape.krm",
        "src/link\\file.krm",
        "install.sh",
        "src/ok.krm",
    ] {
        let data = serde_json::to_vec(&[
            (
                "package.toml",
                "[package]\nname = \"example\"\nversion = \"1.0.0\"\n",
            ),
            (path, ""),
        ])
        .unwrap();
        fs::write(&archive, &data).unwrap();
        fs::write(
            &checksum,
            Sha256::digest(&data)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>(),
        )
        .unwrap();
        if path == "src/ok.krm" {
            fs::write(&archive, "[]").unwrap();
        }
        let out = invoke(&app, &args);
        assert!(!out.status.success(), "{out:?}");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(
            err.contains(if path == "src/ok.krm" {
                "checksum"
            } else {
                "archive path"
            }),
            "{err}"
        );
        assert!(!app.join("kurumi.lock").exists());
    }
    fs::remove_dir_all(app.join(".kurumi-cache")).unwrap();
    std::os::unix::fs::symlink(&dir, app.join(".kurumi-cache")).unwrap();
    let out = invoke(&app, &args);
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("unsafe package cache"),
        "{out:?}"
    );
}

#[test]
fn git_uses_pinned_blobs_without_checkout_scripts() {
    let root = tmp("git");
    let app = root.join("app");
    let pkg = root.join("gitlib");
    init_app(&app);
    make_package(&pkg, "gitlib", "1.0.0", "");
    fs::write(pkg.join("install.sh"), "exit 1\n").unwrap();
    let git = |args: &[&str]| {
        let out = Command::new("git")
            .current_dir(&pkg)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    };
    git(&["init", "--quiet", "--template="]);
    git(&["add", "."]);
    let tree = git(&["write-tree"]);
    let output = Command::new("git")
        .current_dir(&pkg)
        .env("GIT_AUTHOR_NAME", "Fixture")
        .env("GIT_AUTHOR_EMAIL", "fixture@example.invalid")
        .env("GIT_COMMITTER_NAME", "Fixture")
        .env("GIT_COMMITTER_EMAIL", "fixture@example.invalid")
        .args(["commit-tree", &tree, "-m", "fixture"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let rev = String::from_utf8(output.stdout).unwrap();
    git(&["update-ref", "HEAD", rev.trim()]);
    assert!(
        !invoke(
            &app,
            &["add", "gitlib", "--git", "../gitlib", "--rev", "HEAD"]
        )
        .status
        .success()
    );
    ok(
        &app,
        &["add", "gitlib", "--git", "../gitlib", "--rev", rev.trim()],
    );
    let cache = fs::read_dir(app.join(".kurumi-cache"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert!(!cache.join("install.sh").exists());
    fs::rename(&pkg, root.join("gone")).unwrap();
    ok(&app, &["build", "--offline"]);
    fs::write(cache.join("package.toml"), "bad").unwrap();
    assert!(!invoke(&app, &["build"]).status.success());
}

#[test]
fn test_discovery_excludes_dependency_cache_and_symlinks() {
    let dir = tmp("cache-discovery");
    let cache = dir.join(".kurumi-cache/pkg/src");
    fs::create_dir_all(&cache).unwrap();
    fs::write(
        cache.join("unexpected_test.krm"),
        "fn main() { print(123) }",
    )
    .unwrap();
    std::os::unix::fs::symlink(&cache, dir.join("other")).unwrap();
    assert_eq!(ok(&dir, &["test"]), "running 0 tests\n");
}
