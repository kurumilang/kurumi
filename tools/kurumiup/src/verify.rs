pub mod launcher;
use crate::{
    policy::{self, Policy},
    release,
    version::Version,
};
use std::{
    fs::{self, DirBuilder, File, OpenOptions},
    io::{self, Read, Seek},
    os::{
        fd::AsRawFd,
        unix::fs::{DirBuilderExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

type Check<T> = Result<T, &'static str>;
pub(crate) const VERIFIER: &str = "/usr/bin/cosign";
pub(crate) const ROOT: &str = "/etc/kurumiup/trusted_root.json";
const MANIFEST: &str = "SHA256SUMS";
const BUNDLE: &str = "SHA256SUMS.sigstore.json";

pub(crate) fn prerequisite(path: &Path, executable: bool) -> Check<()> {
    use std::os::unix::fs::PermissionsExt;
    let meta = fs::symlink_metadata(path).map_err(|_| if executable {
        "Cosign missing or inaccessible at /usr/bin/cosign. Provision the approved verifier."
    } else {
        "Trust root missing or inaccessible at /etc/kurumiup/trusted_root.json. Provision the approved root."
    })?;
    if meta.is_symlink() {
        return Err(if executable {
            "Cosign symlink rejected. Use the approved regular executable."
        } else {
            "Trust root symlink rejected. Use the approved regular root file."
        });
    }
    if !meta.is_file()
        || meta.len() == 0
        || regular(path).is_err()
        || (executable && meta.permissions().mode() & 0o111 == 0)
    {
        return Err(if executable {
            "Cosign unusable. Check its executable and read permissions."
        } else {
            "Trust root unusable. Check file type, size and read permissions."
        });
    }
    Ok(())
}

pub(crate) fn inspect_input(path: &Path, executable: bool) -> Check<()> {
    prerequisite(path, executable)?;
    let (limit, expected) = if executable {
        (256 << 20, policy::COSIGN_SHA256)
    } else {
        (4 << 20, policy::SERVICE_ROOT_SHA256)
    };
    let input = regular(path)?;
    if input
        .metadata()
        .map_err(|_| "cannot inspect trusted input")?
        .len()
        > limit
    {
        return Err("oversized verification input");
    }
    checksum_file(input, expected)
        .map_err(|_| "SHA-256 mismatch. Restore the approved verification input.")
}

// Linux x86-64 only. Refuse final symlinks and avoid blocking on FIFOs.
fn regular(path: &Path) -> Check<File> {
    const NOFOLLOW: i32 = 0o400000;
    const NONBLOCK: i32 = 0o4000;
    let meta = fs::symlink_metadata(path).map_err(|_| "missing or non-regular release input")?;
    if meta.is_symlink() {
        return Err("Release input symlink rejected. Use a private regular file.");
    }
    if !meta.is_file() {
        return Err("missing or non-regular release input");
    }
    let f = OpenOptions::new()
        .read(true)
        .custom_flags(NOFOLLOW | NONBLOCK)
        .open(path)
        .map_err(|_| "cannot open release input")?;
    if !f.metadata().is_ok_and(|m| m.is_file()) {
        return Err("unsafe release input");
    }
    Ok(f)
}

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Check<Self> {
        let mut random = [0u8; 16];
        File::open("/dev/urandom")
            .and_then(|mut f| f.read_exact(&mut random))
            .map_err(|_| "cannot obtain private directory nonce")?;
        let path = PathBuf::from(format!(
            "/tmp/kurumiup-{:032x}",
            u128::from_le_bytes(random)
        ));
        DirBuilder::new()
            .mode(0o700)
            .create(&path)
            .map_err(|_| "cannot create private directory")?;
        Ok(Self(path))
    }

    fn snapshot(&self, source: &Path, name: &str, limit: u64) -> Check<u64> {
        let input = regular(source)?;
        let mut output = OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(self.0.join(name))
            .map_err(|_| "cannot stage verification input")?;
        let n = io::copy(&mut input.take(limit + 1), &mut output)
            .map_err(|_| "cannot copy verification input")?;
        if n == 0 || n > limit {
            return Err("empty or oversized release input");
        }
        Ok(n)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn checksum(path: &Path, expected: &str) -> Check<()> {
    checksum_file(regular(path)?, expected)
}

pub(crate) fn checksum_file(mut file: File, expected: &str) -> Check<()> {
    file.rewind().map_err(|_| "cannot rewind file")?;
    let out = Command::new("/usr/bin/sha256sum")
        .env_clear()
        .stdin(file)
        .output()
        .map_err(|_| "cannot run trusted SHA-256 utility")?;
    if !out.status.success() || out.stdout != format!("{expected}  -\n").as_bytes() {
        return Err("SHA-256 mismatch");
    }
    Ok(())
}

fn authenticate(dir: &Scratch, p: &Policy, verifier: &Path, root: &Path) -> Check<()> {
    authenticate_input(dir, p, verifier, root, None)
}
fn authenticate_input(
    dir: &Scratch,
    p: &Policy,
    verifier: &Path,
    root: &Path,
    blob: Option<File>,
) -> Check<()> {
    p.check(policy::now()?)?;
    prerequisite(verifier, true)?;
    checksum(verifier, &p.cosign_sha256)?;
    prerequisite(root, false)?;
    dir.snapshot(root, "trusted_root.json", 4 << 20)?;
    checksum(&dir.0.join("trusted_root.json"), &p.root_sha256)?;
    let status = Command::new(verifier)
        .current_dir(&dir.0)
        .env_clear()
        .env("HOME", &dir.0)
        .env("TMPDIR", &dir.0)
        .args([
            "verify-blob",
            "--offline",
            "--new-bundle-format",
            "--timeout",
            "20s",
            "--trusted-root",
            "trusted_root.json",
            "--bundle",
            BUNDLE,
            "--certificate-identity",
            p.identity,
            "--certificate-oidc-issuer",
            p.issuer,
            if blob.is_some() {
                "/proc/self/fd/0"
            } else {
                MANIFEST
            },
        ])
        .stdin(blob.map_or_else(Stdio::null, Stdio::from))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|_| "cannot launch pinned Cosign")?;
    if !status.success() {
        return Err("Cosign rejected manifest or verification failed");
    }
    Ok(())
}

// Only this module constructs the capability. The archive is sealed before
// comparing its digest. Callers never reopen the download or scratch pathname.
pub struct VerifiedRelease {
    _snapshot: Scratch,
    version: String,
    members: Vec<release::Member>,
    archive: File,
    pub(crate) manager_hash: String,
}

impl VerifiedRelease {
    pub(crate) fn receipt(&self) -> &Path {
        &self._snapshot.0
    }
    pub(crate) fn version(&self) -> &str {
        &self.version
    }
    pub fn into_binary(self) -> (String, Vec<release::Member>, File) {
        (self.version, self.members, self.archive)
    }
}

fn sealed(path: &Path, size: u64, hash: &str) -> Check<File> {
    use rustix::fs::{MemfdFlags, SealFlags, fcntl_add_seals, memfd_create};
    let fd = memfd_create("kurumiup", MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING)
        .map_err(|_| "cannot create anonymous archive")?;
    let mut file = File::from(fd);
    if io::copy(&mut regular(path)?.take(size + 1), &mut file).map_err(|_| "archive copy failed")?
        != size
    {
        return Err("archive size changed");
    }
    fcntl_add_seals(
        &file,
        SealFlags::WRITE | SealFlags::GROW | SealFlags::SHRINK | SealFlags::SEAL,
    )
    .map_err(|_| "archive sealing failed")?;
    checksum_file(
        file.try_clone().map_err(|_| "cannot duplicate archive")?,
        hash,
    )?;
    file.rewind().map_err(|_| "cannot rewind archive")?;
    Ok(file)
}

// Package selection and receipt reactivation share the same fixed authority.
// A local rollback cannot select a different trust root or release policy.
fn approved_release(version: &str) -> Check<&'static Policy> {
    let p = policy::production()?;
    if p.version != version {
        return Err("release version differs from approved selection");
    }
    Ok(p)
}

pub fn local(source: &Path, version: &str) -> Check<VerifiedRelease> {
    let p = approved_release(version)?;
    if !cfg!(all(
        target_os = "linux",
        target_arch = "x86_64",
        target_env = "gnu"
    )) {
        return Err("unsupported target");
    }
    verify(source, version, p, Path::new(VERIFIER), Path::new(ROOT))
}

fn verify(
    source: &Path,
    version: &str,
    p: &Policy,
    verifier: &Path,
    root: &Path,
) -> Check<VerifiedRelease> {
    Version::parse(version).ok_or("invalid requested version")?;
    const DIRECTORY: i32 = 0o200000;
    let fd = OpenOptions::new()
        .read(true)
        .custom_flags(DIRECTORY)
        .open(source)
        .map_err(|_| "cannot open local release directory")?;
    if !fd.metadata().is_ok_and(|m| m.is_dir()) {
        return Err("expected release directory");
    }
    let base = PathBuf::from(format!("/proc/self/fd/{}", fd.as_raw_fd()));
    let dir = Scratch::new()?;
    dir.snapshot(&base.join(MANIFEST), MANIFEST, 4096)?;
    dir.snapshot(&base.join(BUNDLE), BUNDLE, 1 << 20)?;
    authenticate(&dir, p, verifier, root)?;
    let files = release::names(version);
    let (parsed, hashes) = read_record(&dir, &base, version, Some(p))?;
    for ((file, hash), size) in files[1..].iter().zip(&hashes[1..]).zip(parsed.sizes) {
        if dir.snapshot(&base.join(file), file, size)? != size {
            return Err("wrong payload size");
        }
        if file != &files[4] {
            checksum(&dir.0.join(file), hash)?;
        }
    }
    let archive = sealed(&dir.0.join(&files[4]), parsed.sizes[3], &hashes[4])?;
    p.check(policy::now()?)?;
    Ok(VerifiedRelease {
        _snapshot: dir,
        version: version.into(),
        members: parsed.binary,
        archive,
        manager_hash: hashes[2].clone(),
    })
}

#[cfg(test)]
mod tests;

fn read_record(
    dir: &Scratch,
    base: &Path,
    version: &str,
    authority: Option<&Policy>,
) -> Check<(release::Record, [String; 5])> {
    let signed = fs::read(dir.0.join(MANIFEST)).map_err(|_| "cannot read manifest")?;
    let files = release::names(version);
    let hashes = release::manifest(&signed, &files)
        .ok_or("unexpected checksum manifest")?
        .map(str::to_owned);
    let record = &files[0];
    dir.snapshot(&base.join(record), record, release::LIMITS[0])?;
    let path = dir.0.join(record);
    checksum(&path, &hashes[0])?;
    let metadata = fs::read(path).map_err(|_| "cannot read release record")?;
    let parsed = release::record(&metadata, version, &files).ok_or("invalid release metadata")?;
    if let Some(p) = authority {
        p.check(policy::now()?)?;
        if p.version != version || p.commit != parsed.commit {
            return Err("release version or commit differs from approved selection");
        }
    }
    Ok((parsed, hashes))
}

pub(crate) const RECEIPT: [&str; 3] = [MANIFEST, BUNDLE, "release.v1"];
pub(crate) fn recheck(path: &Path, version: &str) -> Check<Vec<release::Member>> {
    receipt(
        path,
        version,
        Some((
            approved_release(version)?,
            Path::new(VERIFIER),
            Path::new(ROOT),
        )),
    )
}

// Local-only integrity is sufficient for removal and diagnostics, never activation.
pub(crate) fn receipt(
    path: &Path,
    version: &str,
    auth: Option<(&Policy, &Path, &Path)>,
) -> Check<Vec<release::Member>> {
    let dir = Scratch::new()?;
    dir.snapshot(&path.join(MANIFEST), MANIFEST, 4096)?;
    dir.snapshot(&path.join(BUNDLE), BUNDLE, 1 << 20)?;
    if let Some((p, verifier, root)) = auth {
        authenticate(&dir, p, verifier, root)?;
    }
    Ok(read_record(&dir, path, version, auth.map(|a| a.0))?
        .0
        .binary)
}
