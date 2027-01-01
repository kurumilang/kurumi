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

fn procfs_error(error: io::Error) -> io::Error {
    io::Error::other(format!(
        "Kurumi requires procfs access at /proc/self/fd: {error}"
    ))
}

// Only a missing child of a reachable descriptor can mean a missing import.
fn lookup_error(descriptor: &Path, error: io::Error) -> io::Error {
    match std::fs::read_link(descriptor) {
        Ok(_) => error,
        Err(reason) => procfs_error(reason),
    }
}

fn pin(parent: &File, name: &OsStr, directory: bool) -> io::Result<File> {
    let descriptor = handle(parent);
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(O_PATH | O_NOFOLLOW)
        .open(descriptor.join(name))
        .map_err(|error| lookup_error(&descriptor, error))?;
    let meta = file.metadata()?;
    if meta.is_symlink() || (directory && !meta.is_dir()) || (!directory && !meta.is_file()) {
        return Err(io::Error::other(
            "expected a regular source or directory without symlinks",
        ));
    }
    if name != ".."
        && std::fs::read_link(handle(&file))
            .map_err(procfs_error)?
            .file_name()
            != Some(name)
    {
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
    dep_roots: BTreeMap<String, File>,
    files: BTreeMap<(u64, u64), File>,
}

fn pin_dir_path(path: &Path) -> io::Result<File> {
    let mut root = OpenOptions::new()
        .read(true)
        .custom_flags(O_PATH)
        .open(if path.is_absolute() { "/" } else { "." })?;
    for part in path.components() {
        if matches!(part, Component::Normal(_) | Component::ParentDir) {
            root = pin(&root, part.as_os_str(), true)?;
        }
    }
    Ok(root)
}

impl Sources {
    pub fn new(entry: &Path) -> io::Result<Self> {
        let root = pin_dir_path(entry.parent().unwrap_or(Path::new(".")))?;
        let mut dep_roots = BTreeMap::new();
        for (name, src_dir) in crate::manifest::discover_dependencies(entry)? {
            dep_roots.insert(name, pin_dir_path(&src_dir)?);
        }
        Ok(Self {
            root,
            dep_roots,
            files: BTreeMap::new(),
        })
    }

    pub fn read(&mut self, path: &Path, limit: usize) -> io::Result<Vec<u8>> {
        let mut dir = self.root.try_clone()?;
        if let Some(Component::Normal(first)) = path.components().next()
            && let Some(first_str) = first.to_str()
            && let Some(dep_root) = self.dep_roots.get(first_str)
            && path.components().count() >= 2
        {
            dir = dep_root.try_clone()?;
        }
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
        let descriptor = handle(&pinned);
        let file = File::open(&descriptor)
            .map_err(|error| lookup_error(&descriptor, io::Error::other(error)))?;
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
    fn unavailable_descriptor_is_not_a_missing_import() {
        let tmp = crate::staging::Staging::new(&std::env::temp_dir()).unwrap();
        let dir = File::open(&tmp.0).unwrap();
        let missing = |descriptor: &Path| {
            let error = File::open(descriptor.join("absent.krm")).unwrap_err();
            lookup_error(descriptor, error)
        };
        assert_eq!(missing(&handle(&dir)).kind(), io::ErrorKind::NotFound);
        let unavailable = missing(&tmp.0.join("unmounted"));
        assert_eq!(unavailable.kind(), io::ErrorKind::Other);
        assert!(
            unavailable
                .to_string()
                .contains("requires procfs access at /proc/self/fd")
        );
    }

    #[test]
    fn import_after_entry_requires_procfs() {
        let tmp = crate::staging::Staging::new(&std::env::temp_dir()).unwrap();
        fs::write(tmp.0.join("lib.krm"), "pub fn f(){}").unwrap();
        let mut sources = Sources {
            root: File::open(&tmp.0).unwrap(),
            dep_roots: BTreeMap::new(),
            files: BTreeMap::new(),
        };
        // Preload the entry so a masked procfs reaches the import lookup.
        let mut text = String::new();
        let result = kurumi_compiler::check_project("main.krm", &mut text, |name, limit| {
            if name == "main.krm" {
                return Ok(b"import lib.f\nfn main(){f()}".to_vec());
            }
            assert_eq!(name, "lib.krm");
            sources.read(Path::new(name), limit)
        });
        if Path::new("/proc/self/fd").try_exists().unwrap() {
            let analysis = result.unwrap();
            assert!(analysis.diagnostics.is_empty());
            assert_eq!(sources.files.len(), 1);
        } else {
            let error = result.expect_err("procfs failure became a source diagnostic");
            assert_eq!(error.kind(), io::ErrorKind::Other);
            assert!(
                error
                    .to_string()
                    .contains("requires procfs access at /proc/self/fd")
            );
        }
    }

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

pub(crate) mod workspace;
