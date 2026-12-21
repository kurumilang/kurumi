use std::{
    fs,
    process::{Command, Output},
};

fn cli(args: &[&str]) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_kurumiup"));
    c.env_clear().args(args);
    c
}

fn rejected(out: Output, code: i32, reason: &str) {
    assert_eq!(out.status.code(), Some(code));
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8(out.stderr).unwrap().contains(reason));
}

#[test]
fn manager_identity_without_home() {
    let o = cli(&["--version"]).output().unwrap();
    assert!(o.status.success() && o.stderr.is_empty());
    assert_eq!(
        String::from_utf8(o.stdout).unwrap(),
        format!(
            "kurumiup {} (x86_64-linux-gnu)\n",
            env!("CARGO_PKG_VERSION")
        )
    );
    let help = cli(&["--help"]).output().unwrap();
    assert!(
        help.status.success()
            && String::from_utf8(help.stdout)
                .unwrap()
                .contains("unavailable")
    );
}

#[test]
fn no_policy_override() {
    for op in ["install", "update"] {
        let out = cli(&["--quiet", op, "0.1.0-alpha.1", "--from", "/absent release"])
            .env("KURUMIUP_SIGNER", "test.invalid")
            .env("KURUMIUP_ISSUER", "https://issuer.invalid")
            .output()
            .unwrap();
        rejected(out, 4, "production trust disabled");
    }
}

#[test]
fn empty_store_and_disabled_activation() {
    let home = std::env::temp_dir().join(format!("kurumiup-empty-{}", std::process::id()));
    fs::create_dir(&home).unwrap();
    let run = |args: &[&str]| cli(args).env("HOME", &home).output().unwrap();
    let list = run(&["list"]);
    assert!(list.status.success() && list.stdout.is_empty());
    rejected(run(&["current"]), 3, "no active");
    for op in ["default", "rollback"] {
        rejected(run(&[op, "1.0.0"]), 4, "trust disabled");
    }
    rejected(run(&["uninstall", "1.0.0"]), 5, "no managed");
    fs::remove_dir(home).unwrap();
}

#[test]
fn reject_invalid_requests() {
    for version in [
        "latest",
        "v1.0.0",
        "1.0",
        "01.0.0",
        "1.0.0-x.00",
        "1.0.0-",
        "1.2.3+x",
        "1.2.3-..",
        "1.2.3/../x",
        "1.2.3-α",
    ] {
        rejected(cli(&["default", version]).output().unwrap(), 2, "invalid");
    }
    for args in [
        &[][..],
        &["install", "1.0.0"],
        &["update", "1.0.0", "--from", "--skip"],
        &["list", "x"],
        &["--quiet", "--quiet", "doctor"],
        &["--insecure", "install"],
    ] {
        rejected(cli(args).output().unwrap(), 2, "invalid");
    }
}

#[test]
fn doctor_is_read_only() {
    let home = std::env::temp_dir().join(format!("kurumiup-e1-{}", std::process::id()));
    fs::create_dir(&home).unwrap();
    let o = cli(&["--no-color", "doctor"])
        .env("HOME", &home)
        .env("XDG_DATA_HOME", "relative")
        .env("XDG_CONFIG_HOME", home.join("config space"))
        .current_dir(&home)
        .output()
        .unwrap();
    fs::remove_dir(&home).unwrap();
    assert_eq!(o.status.code(), Some(4));
    assert!(!o.stdout.contains(&27) && !o.stderr.contains(&27));
    let text = String::from_utf8(o.stdout).unwrap();
    assert!(text.contains(".local/share/kurumiup") && text.contains("config space/kurumiup"));
    assert!(text.contains("/usr/bin/cosign:") && text.contains("/etc/kurumiup/trusted_root.json:"));
    let err = String::from_utf8(o.stderr).unwrap();
    assert!(err.contains("relative XDG_DATA_HOME") && err.contains("production trust disabled"));
    rejected(
        cli(&["doctor"]).env("HOME", "relative").output().unwrap(),
        4,
        "absolute",
    );
}

#[test]
fn doctor_preserves_foreign_path_and_launcher() {
    let home = std::env::temp_dir().join(format!("kurumiup-path-{}", std::process::id()));
    fs::create_dir(&home).unwrap();
    let bin = home.join(".local/bin");
    fs::create_dir_all(&bin).unwrap();
    let sentinel = home.join("kurumi");
    fs::write(&sentinel, b"foreign").unwrap();
    for (path, message) in [(&home, "PATH conflict"), (&bin, "unmanaged kurumi")] {
        if path == &bin {
            std::os::unix::fs::symlink(&sentinel, bin.join("kurumi")).unwrap();
        }
        let out = cli(&["doctor"])
            .env("HOME", &home)
            .env("PATH", path)
            .output()
            .unwrap();
        assert!(String::from_utf8_lossy(&out.stderr).contains(message));
        assert_eq!(fs::read(&sentinel).unwrap(), b"foreign");
        assert!(!home.join(".local/share").exists());
    }
    assert_eq!(fs::read_link(bin.join("kurumi")).unwrap(), sentinel);
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn manual_is_separate_and_bootstrap_stays_closed() {
    let home = std::env::temp_dir().join(format!("manual-home-{}", std::process::id()));
    fs::create_dir(&home).unwrap();
    let manual = || {
        let mut c = Command::new(env!("CARGO_BIN_EXE_kurumi-manual"));
        c.env_clear()
            .env("HOME", &home)
            .env("XDG_DATA_HOME", home.join("data"));
        c
    };
    let setup = ["--bootstrap", "1.0.0", "--from", "."];
    rejected(
        manual().args(setup).output().unwrap(),
        2,
        "invalid arguments",
    );
    rejected(
        cli(&setup).env("HOME", &home).output().unwrap(),
        4,
        "trust disabled",
    );
    rejected(
        cli(&["--remove-manager", "1.0.0"])
            .env("HOME", &home)
            .output()
            .unwrap(),
        5,
        "no managed",
    );
    let report = manual().arg("doctor").output().unwrap();
    assert_eq!(report.status.code(), Some(4));
    assert!(
        String::from_utf8(report.stdout)
            .unwrap()
            .contains("data/kurumi-manual")
    );
    rejected(
        manual()
            .args(["install", "1.0.0", "--from", "."])
            .output()
            .unwrap(),
        4,
        "trust disabled",
    );
    for (args, code) in [(vec!["--quiet", "--no-color"], 4), (vec!["--skip"], 2)] {
        let out = Command::new("/bin/sh")
            .env_clear()
            .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/bootstrap.sh"))
            .args(args)
            .current_dir(&home)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(code));
        assert!(out.stdout.is_empty() && !out.stderr.is_empty());
    }
    fs::remove_dir(home).unwrap();
}

#[test]
fn pipes_and_quiet_keep_errors_actionable() {
    let args = ["install", "1.0.0", "--from", "."];
    let run = |quiet: bool| {
        let mut c = cli(&[]);
        if quiet {
            c.arg("--quiet");
        }
        let o = c
            .env("TERM", "xterm")
            .env("LANG", "en_US.UTF-8")
            .args(args)
            .output()
            .unwrap();
        assert_eq!(o.status.code(), Some(4));
        assert!(o.stdout.is_empty() && !o.stderr.contains(&27));
        String::from_utf8(o.stderr).unwrap()
    };
    let full = run(false);
    let quiet = run(true);
    assert!(full.starts_with("Checking local release 1.0.0\n"));
    assert!(quiet.starts_with("kurumiup: error [4]") && quiet.contains("Do not bypass"));
    assert!(full.ends_with(&quiet) && !full.contains("Verified signature"));
}

#[test]
fn e6_failed_streams() {
    for exe in [
        env!("CARGO_BIN_EXE_kurumiup"),
        env!("CARGO_BIN_EXE_kurumi-manual"),
    ] {
        let broken = || {
            let (read, write) = std::io::pipe().unwrap();
            drop(read);
            write
        };
        for arg in ["--version", "--help", "doctor"] {
            let o = Command::new(exe)
                .env_clear()
                .env("HOME", "/")
                .arg(arg)
                .stdout(broken())
                .output()
                .unwrap();
            assert_eq!(o.status.code(), Some(6), "{o:?}");
            let err = String::from_utf8(o.stderr).unwrap();
            assert!(err.contains("cannot write stdout") && !err.contains("panicked"));
        }
        for (arg, code) in [("doctor", 4), ("bad", 2), ("--version", 0)] {
            let o = Command::new(exe)
                .env_clear()
                .env("HOME", "/")
                .arg(arg)
                .stderr(broken())
                .output()
                .unwrap();
            assert_eq!(o.status.code(), Some(code));
        }
    }
}

#[test]
fn e6_doctor_ignores_path_verifier() {
    use std::os::unix::fs::PermissionsExt;
    let d = std::env::temp_dir().join(format!("kurumiup-doctor-{}", std::process::id()));
    fs::create_dir(&d).unwrap();
    let fake = d.join("cosign");
    fs::write(&fake, b"#!/bin/sh\necho called >called\n").unwrap();
    fs::set_permissions(&fake, fs::Permissions::from_mode(0o700)).unwrap();
    for exe in [
        env!("CARGO_BIN_EXE_kurumiup"),
        env!("CARGO_BIN_EXE_kurumi-manual"),
    ] {
        let o = Command::new(exe)
            .env_clear()
            .env("PATH", &d)
            .env("HOME", &d)
            .current_dir(&d)
            .arg("doctor")
            .output()
            .unwrap();
        assert_eq!(o.status.code(), Some(4));
        let text = String::from_utf8(o.stdout).unwrap();
        for expected in [
            "PATH Cosign ignored",
            "/usr/bin/cosign:",
            "/etc/kurumiup/trusted_root.json:",
            "system libc (getconf):",
            "data filesystem available bytes:",
        ] {
            assert!(text.contains(expected), "{text}");
        }
        assert_eq!(fs::read_dir(&d).unwrap().count(), 1);
    }
    fs::remove_file(fake).unwrap();
    fs::remove_dir(d).unwrap();
}
