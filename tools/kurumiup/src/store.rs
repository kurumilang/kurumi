mod archive;
pub(crate) mod lifecycle;
use crate::{
    release::{Member, TARGET},
    verify::{self, VerifiedRelease},
};
use rustix::{
    fs::{self, AtFlags, FlockOperation, Mode, OFlags, RenameFlags, ResolveFlags},
    io::Errno,
    process::geteuid,
};
use std::{
    ffi::OsStr,
    fs::File,
    io::{self, Read},
    os::{fd::AsRawFd, unix::fs::MetadataExt},
    path::{Component, Path},
};

type Check<T> = Result<T, &'static str>;
const PRIVATE: Mode = Mode::RWXU;

fn directory(parent: &File, name: &OsStr, create: bool) -> Check<File> {
    let open = || {
        fs::openat(
            parent,
            name,
            OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::RDONLY,
            Mode::empty(),
        )
    };
    match open() {
        Ok(fd) => Ok(fd.into()),
        Err(Errno::NOENT) if create => {
            fs::mkdirat(parent, name, PRIVATE).map_err(|_| "cannot create private directory")?;
            parent
                .sync_all()
                .map_err(|_| "cannot sync directory creation")?;
            open().map(File::from).map_err(|_| "cannot pin directory")
        }
        _ => Err("unsafe or inaccessible directory"),
    }
}

fn check_dir(file: &File, private: bool) -> Check<()> {
    let m = file.metadata().map_err(|_| "cannot inspect directory")?;
    let owner = m.uid() == geteuid().as_raw();
    if !m.is_dir()
        || (!owner && m.uid() != 0)
        || m.mode() & 0o022 != 0
        || (private && (!owner || m.mode() & 0o7777 != 0o700))
    {
        return Err("unsafe directory ownership or permissions");
    }
    Ok(())
}

// Inspect the closest existing directory. Never create a test file or follow a link.
pub(crate) fn available(path: &Path) -> Check<u64> {
    if !path.is_absolute() {
        return Err("relative data path");
    }
    let mut dir = File::open("/").map_err(|_| "cannot open root")?;
    for c in path.components().skip(1) {
        let Component::Normal(name) = c else {
            return Err("invalid data path");
        };
        match fs::openat(
            &dir,
            name,
            OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::RDONLY,
            Mode::empty(),
        ) {
            Ok(next) => dir = next.into(),
            Err(Errno::NOENT) => break,
            _ => return Err("unsafe or inaccessible directory"),
        }
    }
    let v = fs::fstatvfs(dir).map_err(|_| "cannot read capacity")?;
    Ok(v.f_bavail.saturating_mul(v.f_frsize))
}

fn root(path: &Path, create: bool, private: bool) -> Check<File> {
    if !path.is_absolute()
        || path.components().any(|c| c == Component::ParentDir)
        || geteuid().is_root()
        || rustix::process::getuid() != geteuid()
    {
        return Err("use an absolute unprivileged data directory");
    }
    let mut dir = File::open("/").map_err(|_| "cannot open root")?;
    for component in path.components().skip(1) {
        let Component::Normal(name) = component else {
            return Err("invalid data path");
        };
        check_dir(&dir, false)?;
        dir = directory(&dir, name, create)?;
    }
    check_dir(&dir, private)?;
    if dir.metadata().map_err(|_| "directory owner")?.uid() != geteuid().as_raw() {
        return Err("require user-owned root");
    }
    Ok(dir)
}

fn parent<'a>(dest: &File, parts: &'a [&str]) -> Check<(File, &'a str)> {
    let (name, ancestors) = parts.split_last().ok_or("missing member")?;
    if parts
        .iter()
        .any(|p| p.is_empty() || p.starts_with('.') || p.contains('/'))
    {
        return Err("invalid component");
    }
    let mut dir = dest.try_clone().map_err(|_| "directory descriptor")?;
    for a in ancestors {
        let fd = fs::openat2(
            &dir,
            *a,
            OFlags::DIRECTORY | OFlags::CLOEXEC | OFlags::RDONLY,
            Mode::empty(),
            ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_XDEV,
        )
        .map_err(|_| "unsafe member ancestor")?;
        dir = fd.into();
        check_dir(&dir, true)?;
    }
    Ok((dir, name))
}

fn make_dir(dest: &File, parts: &[&str]) -> Check<()> {
    let (dir, name) = parent(dest, parts)?;
    fs::mkdirat(&dir, name, PRIVATE).map_err(|_| "cannot create member directory")?;
    dir.sync_all().map_err(|_| "directory sync")
}

fn write_member(dest: &File, parts: &[&str], member: &Member, r: &mut impl Read) -> Check<()> {
    let (dir, name) = parent(dest, parts)?;
    let mut out = File::from(
        fs::openat(
            &dir,
            name,
            OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::RDWR,
            Mode::RUSR | Mode::WUSR,
        )
        .map_err(|_| "cannot create member exclusively")?,
    );
    if io::copy(&mut r.take(member.length), &mut out).map_err(|_| "member write failed")?
        != member.length
    {
        return Err("truncated member");
    }
    verify::checksum_file(
        out.try_clone().map_err(|_| "member descriptor")?,
        &member.hash,
    )?;
    let mode = if matches!(member.path.as_str(), "bin/kurumi" | "bin/kurumiup") {
        Mode::RUSR | Mode::XUSR
    } else {
        Mode::RUSR
    };
    fs::fchmod(&out, mode).map_err(|_| "member mode")?;
    out.sync_all().map_err(|_| "member sync")?;
    let m = out.metadata().map_err(|_| "member metadata")?;
    let named = fs::statat(&dir, name, AtFlags::SYMLINK_NOFOLLOW).map_err(|_| "member replaced")?;
    let (visible_dir, _) = parent(dest, parts)?;
    let visible = visible_dir.metadata().map_err(|_| "member ancestor")?;
    let original = dir.metadata().map_err(|_| "member ancestor")?;
    if (visible.dev(), visible.ino()) != (original.dev(), original.ino()) {
        return Err("member ancestor replaced");
    }
    if m.nlink() != 1 || named.st_ino != m.ino() || named.st_dev != m.dev() {
        return Err("member replaced");
    }
    dir.sync_all().map_err(|_| "member directory sync")
}

fn same_dir(parent: &File, name: &str, dir: &File) -> bool {
    let Ok(named) = fs::statat(parent, name, AtFlags::SYMLINK_NOFOLLOW) else {
        return false;
    };
    dir.metadata()
        .is_ok_and(|m| m.ino() == named.st_ino && m.dev() == named.st_dev)
}

pub(crate) fn deposit(base: &File, release: VerifiedRelease) -> Check<()> {
    let (version, members, file) = release.into_binary();
    let bytes = members.iter().map(|m| m.length).sum::<u64>();
    publish(base, &version, bytes, |dest| {
        archive::extract(file, &version, &members, dest)
    })
}

fn publish(
    base: &File,
    version: &str,
    bytes: u64,
    write: impl FnOnce(&File) -> Check<()>,
) -> Check<()> {
    check_dir(base, true)?;
    fs::flock(base, FlockOperation::NonBlockingLockExclusive)
        .map_err(|_| "version store busy or locking unavailable")?;
    let versions = directory(base, OsStr::new("toolchains"), true)?;
    check_dir(&versions, true)?;

    if !matches!(
        fs::statat(&versions, version, AtFlags::SYMLINK_NOFOLLOW),
        Err(Errno::NOENT)
    ) {
        return Err("version already exists or inaccessible");
    }
    let free = fs::fstatvfs(&versions).map_err(|_| "cannot check free space")?;
    let required = bytes + (16 << 20);
    if free.f_bavail.saturating_mul(free.f_frsize) < required {
        return Err("insufficient space");
    }
    let name = lifecycle::begin_stage(base, "toolchains", &versions)?;
    let stage = match lifecycle::point("stage-open")
        .and_then(|_| directory(&versions, OsStr::new(&name), false))
    {
        Ok(dir) => dir,
        Err(e) => {
            // Only remove an empty nonce directory. Retain the journal if cleanup fails.
            fs::unlinkat(&versions, name.as_str(), AtFlags::REMOVEDIR)
                .map_err(|_| "empty stage cleanup failed, journal retained")?;
            versions
                .sync_all()
                .map_err(|_| "cleanup sync failed, journal retained")?;
            lifecycle::finish_stage(base, "toolchains", &name)?;
            return Err(e);
        }
    };
    let result = (|| {
        check_dir(&stage, true)?;
        let dest = directory(&stage, OsStr::new(TARGET), true)?;
        check_dir(&dest, true)?;
        lifecycle::point("extract")?;
        write(&dest)?;
        lifecycle::point("extracted")?;
        dest.sync_all()
            .and_then(|_| stage.sync_all())
            .map_err(|_| "stage sync failed")?;
        if !same_dir(&versions, &name, &stage)
            || !same_dir(&stage, TARGET, &dest)
            || !same_dir(base, "toolchains", &versions)
        {
            return Err("stage replaced");
        }
        fs::renameat_with(
            &versions,
            name.as_str(),
            &versions,
            version,
            RenameFlags::NOREPLACE,
        )
        .map_err(|_| "cannot publish without replacement")?;
        versions.sync_all().map_err(|_| "version sync failed")
    })();
    if result.is_err() && same_dir(&versions, &name, &stage) {
        // Resolve only our fresh nonce through the held parent. std's Linux
        // removal walks by descriptor and does not follow directory symlinks.
        std::fs::remove_dir_all(format!("/proc/self/fd/{}/{}", versions.as_raw_fd(), name))
            .map_err(|_| "failed stage cleanup")?;
        versions
            .sync_all()
            .map_err(|_| "cleanup sync failed, journal retained")?;
    }
    lifecycle::finish_stage(base, "toolchains", &name)?;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs as disk;
    use std::os::unix::fs::symlink;

    fn scratch() -> std::path::PathBuf {
        let mut nonce = [0; 16];
        File::open("/dev/urandom")
            .unwrap()
            .read_exact(&mut nonce)
            .unwrap();
        let path =
            std::env::temp_dir().join(format!("kurumiup-swap-{:032x}", u128::from_le_bytes(nonce)));
        use std::os::unix::fs::DirBuilderExt;
        disk::DirBuilder::new().mode(0o700).create(&path).unwrap();
        path
    }

    #[test]
    fn e6_mkdir_denied() {
        use std::os::unix::fs::PermissionsExt;
        let path = scratch();
        let base = File::open(&path).unwrap();
        for kind in ["receipts", "toolchains"] {
            let parent = directory(&base, OsStr::new(kind), true).unwrap();
            // Change permissions after pinning the parent to reach mkdirat itself.
            parent
                .set_permissions(disk::Permissions::from_mode(0o500))
                .unwrap();
            let result = lifecycle::begin_stage(&base, kind, &parent);
            parent
                .set_permissions(disk::Permissions::from_mode(0o700))
                .unwrap();
            assert_eq!(result, Err("cannot create stage"));
            assert_eq!(
                path.join("building").symlink_metadata().unwrap_err().kind(),
                std::io::ErrorKind::NotFound
            );
            disk::remove_dir(path.join(kind)).unwrap();
        }
        disk::remove_dir(path).unwrap();
    }

    #[test]
    fn swapping_an_ancestor_cannot_redirect_the_writer() {
        let path = scratch();
        let dest = File::open(&path).unwrap();
        make_dir(&dest, &["bin"]).unwrap();
        make_dir(&dest, &["outside"]).unwrap();
        let (pinned, name) = parent(&dest, &["bin", "kurumi"]).unwrap();
        disk::rename(path.join("bin"), path.join("old")).unwrap();
        symlink("outside", path.join("bin")).unwrap();
        assert!(parent(&dest, &["bin", "kurumi"]).is_err());
        assert!(!same_dir(&dest, "bin", &pinned));
        fs::mkdirat(pinned, name, PRIVATE).unwrap();
        assert!(path.join("old/kurumi").is_dir());
        assert!(!path.join("outside/kurumi").exists());
        disk::remove_dir_all(path).unwrap();
    }
}
