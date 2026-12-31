use crate::staging::{Staging, output_parent};
use kurumi_compiler::{Analysis, CompileError, escape, mir};
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::Command,
};

#[cfg(unix)]
use std::os::unix::{
    fs::{DirBuilderExt, MetadataExt},
    process::ExitStatusExt,
};

pub(crate) fn sha256(data: &[u8]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    Sha256::digest(data).into()
}

fn cc_toolchain_fingerprint() -> Vec<u8> {
    static FP: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    FP.get_or_init(|| {
        Command::new("/usr/bin/cc")
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .arg("--version")
            .output()
            .map(|o| o.stdout)
            .unwrap_or_default()
    })
    .clone()
}

fn support_cache_key(bytes: &[u8], release: bool) -> String {
    let profile = if release { "release" } else { "debug" };
    let mut input = Vec::with_capacity(bytes.len() + 256);
    input.extend_from_slice(b"kurumi-support-v2\0");
    input.extend_from_slice(env!("CARGO_PKG_VERSION").as_bytes());
    input.push(0);
    input.extend_from_slice(b"x86_64-unknown-linux-gnu\0");
    input.extend_from_slice(profile.as_bytes());
    input.push(0);
    input.extend_from_slice(&cc_toolchain_fingerprint());
    input.push(0);
    input.extend_from_slice(bytes);
    let digest = sha256(&input);
    let mut hex = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02x}");
    }
    format!("support-{profile}-{hex}.o")
}

fn support_cache_dir() -> Option<PathBuf> {
    if std::env::var("KURUMI_NO_CACHE").ok().as_deref() == Some("1") {
        return None;
    }
    if let Ok(xdg) = std::env::var("XDG_CACHE_HOME")
        && !xdg.is_empty()
    {
        return Some(PathBuf::from(xdg).join("kurumi").join("support-obj"));
    }
    let home = std::env::var("HOME").ok()?;
    if home.is_empty() {
        return None;
    }
    Some(
        PathBuf::from(home)
            .join(".cache")
            .join("kurumi")
            .join("support-obj"),
    )
}

#[cfg(unix)]
fn current_euid() -> Option<u32> {
    fs::metadata("/proc/self").ok().map(|m| m.uid())
}

fn dir_is_private(dir: &Path) -> bool {
    let Ok(meta) = fs::symlink_metadata(dir) else {
        return false;
    };
    if !meta.file_type().is_dir() {
        return false;
    }
    #[cfg(unix)]
    {
        if (meta.mode() & 0o022) != 0 {
            return false;
        }
        if let Some(uid) = current_euid()
            && meta.uid() != uid
        {
            return false;
        }
    }
    true
}

fn prepare_support_object(stage: &Path, release: bool, sanitize: bool) -> io::Result<()> {
    let key = support_cache_key(kurumi_native::SUPPORT, release);
    let cache_path = if sanitize {
        None
    } else {
        support_cache_dir().map(|d| (d.clone(), d.join(&key)))
    };
    if let Some((ref dir, ref cached)) = cache_path
        && dir_is_private(dir)
        && let Ok(meta) = fs::symlink_metadata(cached)
        && meta.file_type().is_file()
        && meta.len() > 0
        && {
            #[cfg(unix)]
            {
                (meta.mode() & 0o022) == 0 && current_euid().is_some_and(|uid| meta.uid() == uid)
            }
            #[cfg(not(unix))]
            {
                true
            }
        }
        && fs::copy(cached, stage.join("support.o")).is_ok()
    {
        return Ok(());
    }

    fs::write(stage.join("support.c"), kurumi_native::SUPPORT)?;
    let mut compile_args = vec![
        "-c",
        "-std=c11",
        "-ffunction-sections",
        "-fdata-sections",
        "-Wall",
        "-Wextra",
        "-Werror",
        "-fPIE",
    ];
    if release && !sanitize {
        compile_args.push("-O2");
    }
    if sanitize {
        compile_args.push("-fsanitize=address,undefined");
        compile_args.push("-fno-omit-frame-pointer");
    }
    compile_args.extend(["support.c", "-o", "support.o"]);
    let compiled = Command::new("/usr/bin/cc")
        .current_dir(stage)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("TMPDIR", ".")
        .args(&compile_args)
        .output()
        .map_err(|e| io::Error::other(format!("cannot start /usr/bin/cc: {e}")))?;
    if !compiled.status.success() {
        return Err(io::Error::other(format!(
            "support.c compilation failed ({}): {}",
            compiled.status,
            escape(String::from_utf8_lossy(&compiled.stderr).trim())
        )));
    }

    if let Some((ref dir, ref cached)) = cache_path {
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        builder.mode(0o700);
        if builder.create(dir).is_ok() {
            let tmp = dir.join(format!("{key}.{}.tmp", std::process::id()));
            if fs::copy(stage.join("support.o"), &tmp).is_ok() {
                let _ = fs::rename(&tmp, cached);
                let _ = fs::remove_file(&tmp);
            }
        }
    }
    Ok(())
}

fn report(error: CompileError, mut stderr: impl io::Write) -> io::Result<u8> {
    let (label, code) = match error {
        CompileError::Limit(_) => ("error", 1),
        CompileError::Internal(_) => ("internal compiler error", 3),
    };
    writeln!(stderr, "{label}: {error}")?;
    Ok(code)
}

pub fn native(analysis: &Analysis<'_>, path: &Path, release: bool, run: bool) -> io::Result<u8> {
    if !cfg!(all(
        target_os = "linux",
        target_arch = "x86_64",
        target_env = "gnu"
    )) {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "native compilation requires x86_64-unknown-linux-gnu",
        ));
    }
    let bytes =
        match mir::lower(analysis).and_then(|program| kurumi_native::object(&program, release)) {
            Ok(bytes) => bytes,
            Err(error) => return report(error, io::stderr().lock()),
        };
    let target = path.with_extension("");
    let parent = if run {
        std::env::temp_dir()
    } else {
        output_parent(&target).to_owned()
    };
    let dir = Staging::new(&parent)?;
    fs::write(dir.0.join("program.o"), bytes)?;
    let sanitize = std::env::var_os("KURUMI_SANITIZE").is_some_and(|v| v == "1");
    prepare_support_object(&dir.0, release, sanitize)?;
    fs::write(dir.0.join("libkurumi.a"), kurumi_native::RUNTIME)?;
    // Only the fixed support object reaches the linker. Linker inputs
    // have constant names relative to a private, freshly created directory.
    let mut cc_args = vec![
        "-fPIE",
        "-pie",
        "-Wl,--gc-sections,-u,kr_alloc_v1,-z,text,-z,noexecstack,-z,relro,-z,now",
    ];
    if sanitize {
        cc_args.push("-fsanitize=address,undefined");
    }
    cc_args.extend_from_slice(&[
        "support.o",
        "program.o",
        "libkurumi.a",
        "-static-libgcc",
        "-lm",
        "-ldl",
        "-o",
        "program",
    ]);
    let link = Command::new("/usr/bin/cc")
        .current_dir(&dir.0)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("TMPDIR", ".")
        .args(cc_args)
        .output()
        .map_err(|e| io::Error::other(format!("cannot start /usr/bin/cc: {e}")))?;
    if !link.status.success() {
        return Err(io::Error::other(format!(
            "link failed ({}): {}",
            link.status,
            escape(String::from_utf8_lossy(&link.stderr).trim())
        )));
    }
    let binary = dir.0.join("program");
    if run {
        let status = Command::new(binary)
            .status()
            .map_err(|e| io::Error::other(format!("cannot run executable: {e}")))?;
        #[cfg(unix)]
        if let Some(signal) = status.signal() {
            eprintln!("program terminated by signal {signal}");
            return Ok((128 + signal) as u8);
        }
        return Ok(status.code().unwrap_or(1) as u8);
    }
    // Atomic, no-clobber publication also rejects existing symlinks.
    fs::hard_link(binary, &target).map_err(|e| {
        io::Error::other(format!(
            "cannot publish {}: {e}",
            escape(&target.to_string_lossy())
        ))
    })?;
    println!("Built {}", escape(&target.to_string_lossy()));
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_nist_fips_180_4_test_vectors() {
        let hex = |d: [u8; 32]| {
            let mut s = String::with_capacity(64);
            for b in d {
                use std::fmt::Write;
                let _ = write!(&mut s, "{b:02x}");
            }
            s
        };
        assert_eq!(
            hex(sha256(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hex(sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            hex(sha256(
                b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"
            )),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn bare_output_uses_current_directory() {
        assert_eq!(output_parent(Path::new("app")), Path::new("."));
        assert_eq!(output_parent(Path::new("bin/app")), Path::new("bin"));
    }

    #[test]
    fn exit_code_depends_on_error_kind() {
        let mut output = Vec::new();
        assert_eq!(
            report(CompileError::Limit("failure"), &mut output).unwrap(),
            1
        );
        assert_eq!(
            report(CompileError::Internal("failure".into()), &mut output).unwrap(),
            3
        );
        assert_eq!(
            output,
            b"error: failure\ninternal compiler error: failure\n"
        );
    }

    #[test]
    fn sha256_matches_fips_180_4_vector() {
        let digest = sha256(b"abc");
        let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(
            hex,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
