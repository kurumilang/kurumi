// Linux O_PATH pins the selected object without opening devices or FIFOs.
// Only kernel-owned /proc/self/fd links are followed. Each user component
// is opened separately with O_NOFOLLOW while its parent handle is live.
use std::{
    collections::BTreeMap,
    ffi::OsStr,
    fs::{File, Metadata, OpenOptions},
    io::{self, Read},
    os::{
        fd::AsRawFd,
        unix::fs::{MetadataExt, OpenOptionsExt},
    },
    path::{Component, Path, PathBuf},
};

const O_PATH: i32 = 0o10000000;
const O_NOFOLLOW: i32 = 0o400000;

fn handle(file: &File) -> PathBuf {
    PathBuf::from(format!("/proc/self/fd/{}", file.as_raw_fd()))
}

fn pin(parent: &File, name: &OsStr, directory: bool) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(O_PATH | O_NOFOLLOW)
        .open(handle(parent).join(name))?;
    let meta = file.metadata()?;
    if meta.is_symlink() || (directory && !meta.is_dir()) || (!directory && !meta.is_file()) {
        return Err(io::Error::other(
            "expected a regular source or directory without symlinks",
        ));
    }
    if name != ".." && std::fs::read_link(handle(&file))?.file_name() != Some(name) {
        return Err(io::Error::other("source path spelling or identity changed"));
    }
    Ok(file)
}

fn fingerprint(meta: &Metadata) -> (u64, u64, u64, i64, i64, i64, i64) {
    (
        meta.dev(),
        meta.ino(),
        meta.size(),
        meta.mtime(),
        meta.mtime_nsec(),
        meta.ctime(),
        meta.ctime_nsec(),
    )
}

pub struct Sources {
    root: File,
    files: BTreeMap<(u64, u64), File>,
}

impl Sources {
    pub fn new(entry: &Path) -> io::Result<Self> {
        let mut root = OpenOptions::new()
            .read(true)
            .custom_flags(O_PATH)
            .open(if entry.is_absolute() { "/" } else { "." })?;
        for part in entry.parent().unwrap_or(Path::new(".")).components() {
            if matches!(part, Component::Normal(_) | Component::ParentDir) {
                root = pin(&root, part.as_os_str(), true)?;
            }
        }
        Ok(Self {
            root,
            files: BTreeMap::new(),
        })
    }

    pub fn read(&mut self, path: &Path, limit: usize) -> io::Result<Vec<u8>> {
        let mut dir = self.root.try_clone()?;
        let mut parts = path.components().peekable();
        let pinned = loop {
            let Some(Component::Normal(name)) = parts.next() else {
                return Err(io::Error::other("invalid module path"));
            };
            let more = parts.peek().is_some();
            let file = pin(&dir, name, more)?;
            if !more {
                break file;
            }
            dir = file;
        };
        let file = File::open(handle(&pinned)).map_err(io::Error::other)?;
        let before = file.metadata()?;
        let key = (before.dev(), before.ino());
        if self.files.contains_key(&key) {
            return Err(io::Error::other(
                "different module paths identify the same file",
            ));
        }
        let bytes = read_snapshot(&file, &before, limit)?;
        self.files.insert(key, file);
        Ok(bytes)
    }
}

fn read_snapshot(mut file: &File, before: &Metadata, limit: usize) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    file.by_ref()
        .take(limit as u64)
        .read_to_end(&mut bytes)
        .map_err(io::Error::other)?;
    if fingerprint(before) != fingerprint(&file.metadata()?)
        || bytes.len() as u64 != before.size().min(limit as u64)
    {
        return Err(io::Error::other("source changed during read"));
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn pinned_directory_and_snapshot_survive_replacement() {
        let tmp = crate::staging::Staging::new(&std::env::temp_dir()).unwrap();
        let root = tmp.0.join("src");
        fs::create_dir(&root).unwrap();
        fs::write(root.join("x.krm"), b"old").unwrap();
        let mut reader = Sources::new(&root.join("main.krm")).unwrap();
        fs::rename(&root, tmp.0.join("moved")).unwrap();
        fs::create_dir(&root).unwrap();
        fs::write(root.join("x.krm"), b"new").unwrap();
        assert!(reader.read(Path::new("../x.krm"), 8).is_err());
        assert_eq!(reader.read(Path::new("x.krm"), 8).unwrap(), b"old");
        let file = File::open(root.join("x.krm")).unwrap();
        fs::rename(root.join("x.krm"), root.join("old.krm")).unwrap();
        fs::write(root.join("x.krm"), b"replaced").unwrap();
        assert_eq!(
            read_snapshot(&file, &file.metadata().unwrap(), 16).unwrap(),
            b"new"
        );
        let file = File::open(root.join("x.krm")).unwrap();
        let before = file.metadata().unwrap();
        fs::write(root.join("x.krm"), b"changed").unwrap();
        assert!(read_snapshot(&file, &before, 16).is_err());
    }
}
