#![cfg(all(target_os = "linux", target_arch = "x86_64", target_env = "gnu"))]

use kurumi_compiler::{check, mir};
use std::{fs, path::Path, process::Command};

#[test]
fn forced_native_safepoints() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("gc-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let src = include_str!("../../../experiments/e03/native.krm");
    let program = mir::lower(&check("native.krm", src.as_bytes())).unwrap();
    fs::write(dir.join("support.c"), kurumi_native::SUPPORT).unwrap();
    fs::write(dir.join("libkurumi.a"), kurumi_native::RUNTIME).unwrap();
    fs::write(
        dir.join("stress.c"),
        include_bytes!("../../../experiments/e03/stress.c"),
    )
    .unwrap();
    for release in [false, true] {
        fs::write(
            dir.join("test.o"),
            kurumi_native::object(&program, release).unwrap(),
        )
        .unwrap();
        for budget in [72, 128] {
            let out=Command::new("/usr/bin/cc").current_dir(&dir)
                .args(["-O2","-fPIE","-pie","-Wall","-Wextra","-Werror",
                "-Wl,--wrap=kr_enter_v1,--wrap=kr_leave_v1,--wrap=kr_alloc_v1,--wrap=kr_runtime_v1",
                "test.o","support.c","stress.c","libkurumi.a","-static-libgcc","-lm","-o","app"])
                .arg(format!("-DBUDGET={budget}")).output().unwrap();
            assert!(out.status.success(), "{out:?}");
            let out = Command::new(dir.join("app")).env_clear().output().unwrap();
            if budget == 72 {
                assert_eq!(out.status.code(), Some(70), "{out:?}");
                assert!(out.stdout.is_empty());
                let pos = src.find("+ \"b\"").unwrap();
                assert_eq!(
                    out.stderr,
                    format!("0 0 1 3 4 runtime error at byte {pos}: heap exhausted\n").as_bytes()
                );
            } else {
                assert!(out.status.success(), "{out:?}");
                assert_eq!(out.stdout, b"ABbb!\n");
                // Hand-derived live slot counts, including duplicate argument
                // roots held by callers (join has 2 + 2). The initial x dies before A is built.
                assert_eq!(out.stderr, b"0 0 1 3 4 4 5 4 1 2 ");
            }
        }
    }
    fs::remove_dir_all(dir).unwrap();
}
