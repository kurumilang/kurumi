//! Regression tests for pre-release CLI/async findings (expected to fail on 9977561).
use std::{fs, path::PathBuf, process::Command};

fn tmp(name: &str) -> PathBuf {
    let p = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("review-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}

#[test]
fn clean_must_not_delete_files_outside_project_via_manifest_entry() {
    let root = tmp("clean-traversal");
    let proj = root.join("proj");
    fs::create_dir_all(proj.join("src")).unwrap();
    let victim = root.join("victim");
    fs::write(&victim, "keep").unwrap();
    fs::write(proj.join("meta.toml"), "").unwrap();
    // Place victim inside proj's sibling with no extension; entry "../victim.krm" trims to "../victim".
    // Project manifest with traversal entry:
    fs::write(
        proj.join("kurumi.toml"),
        "[package]\nname = \"proj\"\nversion = \"0.1.0\"\nentry = \"../victim.krm\"\n",
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_kurumi"))
        .arg("clean")
        .current_dir(&proj)
        .output()
        .unwrap();
    assert!(
        victim.exists(),
        "kurumi clean deleted outside file: {out:?}"
    );
}

#[test]
fn cancelling_parent_task_stops_awaited_child() {
    let root = tmp("async-cancel");
    let src = root.join("main.krm");
    fs::write(
        &src,
        r#"import std.task.sleep

async fn child() {
    await sleep(60)
    print("CHILD_RAN_AFTER_CANCEL")
}

async fn parent() {
    let c = child()
    await c
}

async fn main() {
    let p = parent()
    await sleep(10)
    let cancelled = p.cancel()
    await sleep(180)
    print(f"cancelled:{cancelled}")
}
"#,
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_kurumi"))
        .arg("run")
        .arg(&src)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        !stdout.contains("CHILD_RAN_AFTER_CANCEL"),
        "child kept running after parent cancel: {stdout}"
    );
}
