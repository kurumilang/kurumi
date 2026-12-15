#[cfg(unix)]
use std::os::unix::fs::DirBuilderExt;
use std::{
    fs, io,
    path::{Path, PathBuf},
    process,
};

pub struct Staging(pub PathBuf);

impl Staging {
    pub fn new(parent: &Path) -> io::Result<Self> {
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        builder.mode(0o700);
        for attempt in 0..64 {
            let path = parent.join(format!(".kurumi-{}-{attempt}", process::id()));
            match builder.create(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "cannot reserve private build directory",
        ))
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.0) {
            eprintln!("warning: could not remove temporary files: {error}");
        }
    }
}

pub fn output_parent(target: &Path) -> &Path {
    target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}
