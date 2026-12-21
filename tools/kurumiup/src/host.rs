use std::{
    env, fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

fn location(value: Option<PathBuf>, home: &Path, fallback: &str) -> PathBuf {
    value
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home.join(fallback))
        .join("kurumiup")
}

pub fn data_root() -> Result<PathBuf, &'static str> {
    let home = env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or("set HOME to an absolute user directory")?;
    Ok(location(
        env::var_os("XDG_DATA_HOME").map(PathBuf::from),
        &home,
        ".local/share",
    ))
}

pub fn doctor(quiet: bool, route: crate::Route) -> Result<(), (u8, &'static str)> {
    let home = env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or((4, "set HOME to an absolute user directory"))?;
    for (key, fallback) in [
        ("XDG_DATA_HOME", ".local/share"),
        ("XDG_CONFIG_HOME", ".config"),
        ("XDG_STATE_HOME", ".local/state"),
        ("XDG_CACHE_HOME", ".cache"),
    ] {
        let value = env::var_os(key).map(PathBuf::from);
        if !quiet
            && value
                .as_ref()
                .is_some_and(|p| !p.as_os_str().is_empty() && !p.is_absolute())
        {
            crate::ui::warning(format_args!("warning: ignoring relative {key}"));
        }
        let mut dir = location(value, &home, fallback);
        if route == crate::Route::Manual {
            if key != "XDG_DATA_HOME" {
                continue;
            }
            dir.set_file_name("kurumi-manual");
        }
        line!("{key} {dir:?}");
        if key == "XDG_DATA_HOME" {
            match crate::store::available(&dir) {
                Ok(bytes) => line!("data filesystem available bytes: {bytes}"),
                Err(e) => line!("data filesystem unknown: {e}"),
            }
        }
    }
    let bin = home.join(route.bin());
    if !quiet && !env::split_paths(&env::var_os("PATH").unwrap_or_default()).any(|p| p == bin) {
        crate::ui::warning(format_args!(
            "warning: add {bin:?} to PATH manually after installation"
        ));
    }
    line!(
        "host build target: {}-{}",
        env::consts::ARCH,
        env::consts::OS
    );
    if !cfg!(all(
        target_os = "linux",
        target_arch = "x86_64",
        target_env = "gnu"
    )) {
        return Err((4, "requires Linux x86-64 GNU"));
    }
    for path in ["/lib64/ld-linux-x86-64.so.2", "/usr/bin/cc"] {
        let found =
            fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
        line!("{path} executable bits: {found}");
    }
    line!(
        "procfs fd directory readable: {}",
        fs::read_dir("/proc/self/fd").is_ok()
    );
    let libc = std::process::Command::new("/usr/bin/getconf")
        .env_clear()
        .args(["GNU_LIBC_VERSION"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .filter(|s| {
            s.starts_with("glibc ")
                && s[6..]
                    .trim()
                    .bytes()
                    .all(|c| c.is_ascii_digit() || c == b'.')
        })
        .unwrap_or_else(|| "unknown".into());
    line!("system libc (getconf): {}", libc.trim());
    line!("PATH Cosign ignored. Checking approved SHA-256 values without executing Cosign.");
    let mut missing = None;
    for (path, executable) in [
        (crate::verify::VERIFIER, true),
        (crate::verify::ROOT, false),
    ] {
        match crate::verify::inspect_input(Path::new(path), executable) {
            Ok(()) => line!("{path}: approved SHA-256 match"),
            Err(e) => {
                line!("{path}: {e}");
                missing.get_or_insert(e);
            }
        }
    }
    line!("Host checks only. Native builds, locking, atomic rename and durability unverified.");
    crate::policy::production().map_err(|e| (4, e))?;
    if let Some(e) = missing {
        return Err((4, e));
    }
    Ok(())
}

#[test]
fn paths() {
    let home = Path::new("/tmp/example");
    for p in [None, Some("".into()), Some("relative".into())] {
        assert_eq!(location(p, home, ".cache"), home.join(".cache/kurumiup"));
    }
    assert_eq!(
        location(Some("/custom data".into()), home, ".cache"),
        Path::new("/custom data/kurumiup")
    );
}
