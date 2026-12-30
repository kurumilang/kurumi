#![cfg(all(target_os = "linux", target_arch = "x86_64", target_env = "gnu"))]

use std::{fs, os::unix::process::ExitStatusExt, path::Path, process::Command};

#[test]
fn internal_abi_and_abort_boundary() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("abi-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("support.c"), kurumi_native::SUPPORT).unwrap();
    fs::write(dir.join("libkurumi.a"), kurumi_native::RUNTIME).unwrap();
    fs::write(
        dir.join("internal.c"),
        include_bytes!("../../../experiments/e04/internal.c"),
    )
    .unwrap();
    fs::write(
        dir.join("panic.rs"),
        include_bytes!("../../../experiments/e04/panic.rs"),
    )
    .unwrap();
    let callback = Command::new("rustc")
        .current_dir(&dir)
        .args([
            "--edition=2024",
            "--crate-type=lib",
            "--emit=obj",
            "-Cpanic=abort",
            "-Copt-level=2",
            "panic.rs",
        ])
        .output()
        .unwrap();
    assert!(callback.status.success(), "{callback:?}");
    for optimization in ["-O0", "-O2"] {
        let link = Command::new("/usr/bin/cc")
            .current_dir(&dir)
            .args([
                "-std=c11",
                "-Wall",
                "-Wextra",
                "-Werror",
                optimization,
                "-fPIE",
                "-pie",
                "internal.c",
                "panic.o",
                "libkurumi.a",
                "-static-libgcc",
                "-lm",
                "-o",
                "app",
            ])
            .output()
            .unwrap();
        assert!(link.status.success(), "{link:?}");
        let app = dir.join("app");
        let run = Command::new(&app).env_clear().output().unwrap();
        assert!(run.status.success(), "{run:?}");
        assert_eq!(run.stdout, b"\n");
        assert!(run.stderr.is_empty());
        let panic = Command::new("prlimit")
            .args(["--core=0", "--"])
            .arg(&app)
            .arg("panic")
            .output()
            .unwrap();
        assert_eq!(panic.status.signal(), Some(6), "{panic:?}");
        assert!(String::from_utf8_lossy(&panic.stderr).contains("E-04 deliberate panic"));
    }
    fs::remove_dir_all(dir).unwrap();
}
