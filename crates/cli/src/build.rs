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

/// Pure-Rust FIPS 180-4 SHA-256 (zero external dependencies) for deterministic cache keying.
pub(crate) fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, delta) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(delta);
        }
    }
    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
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
