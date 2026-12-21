use super::*;
use rustix::fs::{self as sys, MemfdFlags, Mode, OFlags, ResolveFlags, SealFlags};
use std::ffi::OsString;
use std::os::unix::{fs::MetadataExt, process::CommandExt};

struct Selection {
    commit: &'static str,
    digest: String,
    start: u64,
    expiry: u64,
    size: u64,
}
const APPROVED: Option<Selection> = None;
const LOCKS: SealFlags = SealFlags::WRITE
    .union(SealFlags::GROW)
    .union(SealFlags::SHRINK)
    .union(SealFlags::SEAL);
fn locked(f: &File) -> Check<()> {
    if !sys::fcntl_get_seals(f).is_ok_and(|s| s.contains(LOCKS)) {
        return Err("missing immutable seals");
    }
    Ok(())
}
fn snapshot(path: &Path, limit: u64) -> Check<File> {
    let input = regular(path)?;
    let m = input.metadata().map_err(|_| "cannot inspect input")?;
    if m.nlink() != 1
        || m.uid() != rustix::process::geteuid().as_raw()
        || m.mode() & 0o7022 != 0
        || !(1..=limit).contains(&m.len())
    {
        return Err("unsafe helper input");
    }
    let mut f = File::from(
        sys::memfd_create("manual", MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING)
            .map_err(|_| "memfd unavailable")?,
    );
    sys::fchmod(&f, Mode::from_raw_mode(0o600)).map_err(|_| "cannot isolate helper")?;
    if io::copy(&mut input.take(limit + 1), &mut f).map_err(|_| "snapshot failed")? != m.len() {
        return Err("input changed size");
    }
    sys::fcntl_add_seals(&f, LOCKS).map_err(|_| "cannot seal helper")?;
    locked(&f)?;
    f.rewind().map_err(|_| "cannot rewind helper")?;
    Ok(f)
}
fn fresh(s: &Selection) -> Check<()> {
    let now = policy::now()?;
    if !policy::hex(s.commit, 40)
        || !policy::hex(&s.digest, 64)
        || !(s.start..s.expiry).contains(&now)
        || !(1..=64 << 20).contains(&s.size)
    {
        return Err("invalid or expired independent selection");
    }
    Ok(())
}
struct Ready(File);
impl Ready {
    fn command(&self) -> Check<Command> {
        locked(&self.0)?;
        sys::fchmod(&self.0, Mode::from_raw_mode(0o500)).map_err(|_| "cannot enable execution")?;
        let mut cmd = Command::new(format!("/proc/self/fd/{}", self.0.as_raw_fd()));
        cmd.arg0("kurumi-manual").env_clear();
        for key in [
            "HOME",
            "PATH",
            "XDG_CONFIG_HOME",
            "XDG_STATE_HOME",
            "XDG_DATA_HOME",
            "XDG_CACHE_HOME",
            "NO_COLOR",
            "TERM",
            "LANG",
            "LC_ALL",
        ] {
            if let Some(v) = std::env::var_os(key) {
                cmd.env(key, v);
            }
        }
        Ok(cmd)
    }
}
fn prepare(
    source: &Path,
    s: &Selection,
    verify: impl Fn(&Scratch, File) -> Check<()>,
) -> Check<Ready> {
    fresh(s)?;
    let directory = File::from(
        sys::openat2(
            sys::CWD,
            source,
            OFlags::DIRECTORY | OFlags::RDONLY | OFlags::CLOEXEC,
            Mode::empty(),
            ResolveFlags::NO_SYMLINKS,
        )
        .map_err(|_| "unsafe helper directory")?,
    );
    let m = directory
        .metadata()
        .map_err(|_| "cannot inspect directory")?;
    let base = PathBuf::from(format!("/proc/self/fd/{}", directory.as_raw_fd()));
    if m.mode() & 0o7777 != 0o700
        || m.uid() != rustix::process::geteuid().as_raw()
        || fs::read_dir(&base)
            .map_err(|_| "cannot list helper directory")?
            .take(5)
            .count()
            != 4
    {
        return Err("require private directory with four files");
    }
    let h = format!("kurumi-manual-{}-{}", release::MANAGER, release::TARGET);
    let desc = format!("{h}.release.v1");
    let check = |name: &str, blob: &File| -> Check<()> {
        let scratch = Scratch::new()?;
        let bundle = snapshot(&base.join(format!("{name}.sigstore.json")), 1 << 20)?;
        fs::copy(
            format!("/proc/self/fd/{}", bundle.as_raw_fd()),
            scratch.0.join(BUNDLE),
        )
        .map_err(|_| "cannot stage helper bundle")?;
        locked(blob)?;
        verify(
            &scratch,
            blob.try_clone().map_err(|_| "cannot duplicate helper")?,
        )
    };
    let mut meta = snapshot(&base.join(&desc), 4096)?;
    check(&desc, &meta)?;
    let mut bytes = Vec::new();
    meta.rewind()
        .and_then(|_| meta.read_to_end(&mut bytes))
        .map_err(|_| "cannot read descriptor")?;
    if bytes
        != format!(
            "kurumi-manual-release-v1\n{}\n{}\n{}\n{}\n{} {} {}\n",
            release::MANAGER,
            release::TARGET,
            s.commit,
            s.expiry,
            s.size,
            s.digest,
            h
        )
        .as_bytes()
    {
        return Err("unexpected manual descriptor");
    }
    let mut elf = snapshot(&base.join(&h), s.size)?;
    check(&h, &elf)?;
    let mut hdr = [0; 20];
    elf.rewind()
        .and_then(|_| elf.read_exact(&mut hdr))
        .map_err(|_| "truncated manual")?;
    if &hdr[..7] != b"\x7fELF\x02\x01\x01"
        || hdr[18..] != [62, 0]
        || elf.metadata().map_err(|_| "missing helper")?.len() != s.size
    {
        return Err("wrong helper target or size");
    }
    checksum_file(
        elf.try_clone().map_err(|_| "cannot hash helper")?,
        &s.digest,
    )?;
    fresh(s)?;
    Ok(Ready(elf))
}
pub fn launch(source: &Path, args: impl Iterator<Item = OsString>) -> &'static str {
    let run = || -> Check<()> {
        let p = policy::production()?;
        let s = APPROVED.ok_or("helper selection unavailable")?;
        if s.commit != p.commit {
            return Err("helper source differs from approved release");
        }
        if !cfg!(all(
            target_os = "linux",
            target_arch = "x86_64",
            target_env = "gnu"
        )) {
            return Err("unsupported host");
        }
        let ready = prepare(source, &s, |dir, f| {
            authenticate_input(dir, p, Path::new(VERIFIER), Path::new(ROOT), Some(f))
        })?;
        let mut cmd = ready.command()?;
        cmd.args(args);
        p.check(policy::now()?)?;
        fresh(&s)?;
        let _ = cmd.exec();
        Err("sealed helper execution failed")
    };
    run().err().unwrap_or("launcher failed")
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) fn fixture() -> (Scratch, Selection, PathBuf) {
        let dir = Scratch::new().unwrap();
        let h = format!("kurumi-manual-{}-{}", release::MANAGER, release::TARGET);
        let path = dir.0.join(&h);
        let size = fs::copy("/usr/bin/true", &path).unwrap();
        let digest = String::from_utf8(
            Command::new("/usr/bin/sha256sum")
                .arg(&path)
                .output()
                .unwrap()
                .stdout,
        )
        .unwrap()[..64]
            .to_owned();
        let s = Selection {
            size,
            digest,
            commit: "0123456789012345678901234567890123456789",
            start: 1,
            expiry: policy::now().unwrap() + 120,
        };
        fs::write(
            dir.0.join(format!("{h}.release.v1")),
            format!(
                "kurumi-manual-release-v1\n{}\n{}\n{}\n{}\n{} {} {}\n",
                release::MANAGER,
                release::TARGET,
                s.commit,
                s.expiry,
                size,
                s.digest,
                h
            ),
        )
        .unwrap();
        for suffix in ["", ".release.v1"] {
            fs::write(
                dir.0.join(format!("{h}{suffix}.sigstore.json")),
                suffix.len().to_string(),
            )
            .unwrap();
        }
        (dir, s, path)
    }
    // Deliberately synthetic. Exercise both mandatory decisions and the kernel handoff.
    #[test]
    fn replace_and_concurrent_write() {
        use std::os::unix::fs::FileExt;
        let (dir, s, path) = fixture();
        let ready = prepare(&dir.0, &s, |_, _| Ok(())).unwrap();
        fs::remove_file(&path).unwrap();
        fs::copy("/usr/bin/false", &path).unwrap();
        let other = ready.0.try_clone().unwrap();
        let attack = std::thread::spawn(move || {
            assert!(other.write_at(b"X", 0).is_err());
            assert!(other.set_len(0).is_err());
            assert!(other.set_len(1 << 28).is_err());
        });
        assert!(ready.command().unwrap().status().unwrap().success());
        attack.join().unwrap();
        assert!(prepare(&dir.0, &s, |_, _| Ok(())).is_err());
    }
    #[test]
    fn either_verdict_required() {
        for fail in [1, 2] {
            let (dir, s, path) = fixture();
            let n = std::cell::Cell::new(0);
            assert!(
                prepare(&dir.0, &s, |_, _| {
                    n.set(n.get() + 1);
                    if n.get() == fail {
                        Err("synthetic reject")
                    } else {
                        Ok(())
                    }
                })
                .is_err()
            );
            assert_eq!(n.get(), fail);
            fs::remove_file(format!(
                "{}{}.sigstore.json",
                path.display(),
                if fail == 1 { ".release.v1" } else { "" }
            ))
            .unwrap();
            assert!(prepare(&dir.0, &s, |_, _| Ok(())).is_err());
        }
    }
    #[test]
    fn missing_seal_or_unsafe_metadata() {
        let (dir, mut s, path) = fixture();
        let f = File::from(sys::memfd_create("test", MemfdFlags::ALLOW_SEALING).unwrap());
        sys::fcntl_add_seals(&f, SealFlags::WRITE).unwrap();
        assert!(Ready(f).command().is_err());
        fs::remove_file(&path).unwrap();
        std::os::unix::fs::symlink("/usr/bin/true", &path).unwrap();
        assert!(prepare(&dir.0, &s, |_, _| Ok(())).is_err());
        s.expiry = 1;
        assert!(fresh(&s).is_err());
        assert!(policy::production().is_err());
    }
    #[test]
    fn substituted_descriptor() {
        let (dir, s, path) = fixture();
        fs::write(format!("{}.release.v1", path.display()), "bad").unwrap();
        assert_eq!(
            prepare(&dir.0, &s, |_, _| Ok(())).err(),
            Some("unexpected manual descriptor")
        );
    }
}

#[cfg(test)]
#[test]
fn synthetic_descriptor_transport() {
    use std::os::unix::fs::PermissionsExt;
    let (dir, s, path) = tests::fixture();
    let tools = Scratch::new().unwrap();
    let verifier = tools.0.join("fixture");
    let root = tools.0.join("root");
    fs::write(&root, "local").unwrap();
    fs::write(&verifier, r#"#!/bin/sh
set -eu
test "$*" = "verify-blob --offline --new-bundle-format --timeout 20s --trusted-root trusted_root.json --bundle SHA256SUMS.sigstore.json --certificate-identity https://fixture.invalid/test --certificate-oidc-issuer https://issuer.invalid /proc/self/fd/0"
exec /usr/bin/cmp /proc/self/fd/0 SHA256SUMS.sigstore.json
"#).unwrap();
    fs::set_permissions(&verifier, fs::Permissions::from_mode(0o700)).unwrap();
    let hash = |file: &Path| {
        String::from_utf8(
            Command::new("/usr/bin/sha256sum")
                .arg(file)
                .output()
                .unwrap()
                .stdout[..64]
                .to_owned(),
        )
        .unwrap()
    };
    let p = Policy {
        identity: "https://fixture.invalid/test",
        issuer: "https://issuer.invalid",
        cosign_sha256: hash(&verifier).into(),
        root_sha256: hash(&root).into(),
        not_before: 1,
        version: release::MANAGER.into(),
        commit: s.commit,
        expires: s.expiry,
    };
    let check = |scratch: &Scratch, blob: File| {
        authenticate_input(scratch, &p, &verifier, &root, Some(blob))
    };
    for suffix in [".release.v1", ""] {
        let name = format!("{}{suffix}", path.display());
        fs::copy(&name, format!("{name}.sigstore.json")).unwrap();
    }
    assert!(prepare(&dir.0, &s, check).is_ok());
    fs::write(format!("{}.sigstore.json", path.display()), "wrong").unwrap();
    assert!(prepare(&dir.0, &s, check).is_err());
}
