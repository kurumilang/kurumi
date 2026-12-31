//! Source snapshots contain only a manifest and UTF-8 Kurumi modules.
//! No Git checkout, archive extraction, hooks or package-supplied commands.
use super::*;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::process::{Command, Stdio};

const MAX: u64 = 32 * 1024 * 1024;
type Files = Vec<(String, String)>;

fn regular(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() || meta.len() > limit {
        return Err(io::Error::other(
            "expected bounded regular file without symlinks",
        ));
    }
    fs::read(path)
}

fn directory(path: &Path) -> io::Result<()> {
    if !fs::symlink_metadata(path)?.is_dir() {
        return Err(io::Error::other("expected directory without symlinks"));
    }
    Ok(())
}

pub(super) fn cache(project: &Path, create: bool) -> io::Result<PathBuf> {
    let path = project.join(".kurumi-cache");
    if create && !path.try_exists()? {
        fs::DirBuilder::new().mode(0o700).create(&path)?;
    }
    directory(&path)
        .map_err(|_| io::Error::other("missing or unsafe package cache (run kurumi fetch)"))?;
    let meta = fs::symlink_metadata(&path)?;
    if meta.mode() & 0o077 != 0 || meta.uid() != fs::metadata("/proc/self")?.uid() {
        return Err(io::Error::other(
            "package cache must be private and owned by the current user",
        ));
    }
    Ok(path)
}

fn safe_name(name: &str) -> bool {
    (name == "package.toml" || name.starts_with("src/") && name.ends_with(".krm"))
        && name.len() <= 1024
        && name.split('/').count() <= 64
        && !name.contains('\\')
        && !name.chars().any(char::is_control)
        && name.split('/').all(|p| !matches!(p, "" | "." | ".."))
}

fn materialize(dir: &Path, files: Files) -> io::Result<()> {
    if files.len() > 1024 {
        return Err(io::Error::other("too many package files"));
    }
    for (name, text) in files {
        if !safe_name(&name) || text.contains('\0') || text.len() > 4 * 1024 * 1024 {
            return Err(io::Error::other("invalid package archive path or contents"));
        }
        let file = dir.join(name);
        fs::create_dir_all(file.parent().unwrap())?;
        use std::io::Write;
        fs::File::create_new(file)?.write_all(text.as_bytes())?;
    }
    Ok(())
}

pub(super) fn versions(root: &Path, name: &str, req: &VersionReq) -> io::Result<Vec<Version>> {
    let dir = root.join(name);
    directory(&dir)?;
    let mut versions = Vec::new();
    for (i, entry) in fs::read_dir(dir)?.enumerate() {
        if i >= 4096 {
            return Err(io::Error::other("registry index limit exceeded"));
        }
        let file = entry?.file_name();
        if let Some(v) = file
            .to_str()
            .and_then(|s| s.strip_suffix(".json"))
            .and_then(|s| Version::parse(s).ok())
            && req.matches(&v)
        {
            versions.push(v);
        }
    }
    versions.sort_unstable_by(|a, b| b.cmp(a));
    Ok(versions)
}

pub(super) fn registry(dir: &Path, root: &Path, name: &str, v: &Version) -> io::Result<()> {
    let base = root.join(name);
    directory(&base)?;
    let bytes = regular(&base.join(format!("{v}.json")), MAX)?;
    let checksum = regular(&base.join(format!("{v}.sha256")), 128)?;
    if std::str::from_utf8(&checksum).ok().map(str::trim) != Some(&hex_encode(&sha256(&bytes))) {
        return Err(io::Error::other("registry archive checksum mismatch"));
    }
    let files: Files =
        serde_json::from_slice(&bytes).map_err(|_| io::Error::other("invalid registry archive"))?;
    materialize(dir, files)
}

pub(super) fn git(dir: &Path, project: &Path, source: &str, rev: &str) -> io::Result<()> {
    let repo = Staging::new(project)?;
    let (remote, protocol) = if source.starts_with("https://") {
        let url = url::Url::parse(source).map_err(io::Error::other)?;
        if !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || url.scheme() != "https"
        {
            return Err(io::Error::other("expected credential-free Git HTTPS URL"));
        }
        (url.to_string(), "https")
    } else {
        let path = project.join(source).canonicalize()?;
        (
            url::Url::from_file_path(path)
                .map_err(|_| io::Error::other("invalid local Git repository"))?
                .to_string(),
            "file",
        )
    };
    let run = |args: &[&str]| -> io::Result<Vec<u8>> {
        let out = Command::new("git")
            .current_dir(&repo.0)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_ALLOW_PROTOCOL", protocol)
            .stdin(Stdio::null())
            .args([
                "-c",
                "core.hooksPath=/dev/null",
                "-c",
                "http.followRedirects=false",
                "-c",
                "fetch.fsckObjects=true",
                "-c",
                "http.lowSpeedLimit=1",
                "-c",
                "http.lowSpeedTime=30",
            ])
            .args(args)
            .output()?;
        if !out.status.success() {
            return Err(io::Error::other(
                "Git snapshot failed, check the repository and pinned revision",
            ));
        }
        Ok(out.stdout)
    };
    run(&["init", "--bare", "--template="])?;
    run(&[
        "fetch",
        "--depth=1",
        "--no-tags",
        "--no-recurse-submodules",
        "--",
        &remote,
        rev,
    ])?;
    if run(&["cat-file", "-t", rev])? != b"commit\n" {
        return Err(io::Error::other("expected a Git commit"));
    }
    let listing = run(&["ls-tree", "-rlz", rev, "--", "package.toml", "src"])?;
    let mut files = Vec::new();
    let mut total = 0;
    for line in listing.split(|b| *b == 0).filter(|l| !l.is_empty()) {
        let (header, path) = std::str::from_utf8(line)
            .map_err(io::Error::other)?
            .split_once('\t')
            .ok_or_else(|| io::Error::other("invalid Git tree"))?;
        let fields = header.split_whitespace().collect::<Vec<_>>();
        if fields.len() != 4 || !matches!(fields[0], "100644" | "100755") || fields[1] != "blob" {
            return Err(io::Error::other(
                "Git symlinks and submodules are unsupported",
            ));
        }
        if !path.ends_with(".krm") && path != "package.toml" {
            continue;
        }
        let size = fields[3].parse::<u64>().map_err(io::Error::other)?;
        if size > 4 * 1024 * 1024 || total + size > MAX || files.len() >= 1024 {
            return Err(io::Error::other("Git package too large"));
        }
        total += size;
        files.push((
            path.to_owned(),
            String::from_utf8(run(&["cat-file", "blob", fields[2]])?).map_err(io::Error::other)?,
        ));
    }
    materialize(dir, files)
}

pub(super) fn pack(target: &Path) -> io::Result<u8> {
    let cwd = std::env::current_dir()?;
    let meta = load_package_meta(&cwd)?;
    if meta
        .dependencies
        .values()
        .any(|d| !matches!(d.source, Source::Inherited))
    {
        return Err(io::Error::other(
            "registry dependencies must specify version only",
        ));
    }
    let version = Version::parse(&meta.version).map_err(io::Error::other)?;
    fn collect(root: &Path, dir: &Path, files: &mut Files, total: &mut u64) -> io::Result<()> {
        directory(dir)?;
        if dir.strip_prefix(root).unwrap().components().count() > 64 {
            return Err(io::Error::other("package depth exceeded"));
        }
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                collect(root, &entry.path(), files, total)?;
            } else if entry.file_type()?.is_symlink() {
                return Err(io::Error::other("package symlink"));
            } else if entry.path().extension().is_some_and(|s| s == "krm") {
                let name = entry
                    .path()
                    .strip_prefix(root)
                    .unwrap()
                    .to_str()
                    .ok_or_else(|| io::Error::other("invalid path"))?
                    .to_owned();
                let bytes = regular(&entry.path(), 4 * 1024 * 1024)?;
                *total += bytes.len() as u64;
                if !safe_name(&name) || *total > MAX || files.len() >= 1024 {
                    return Err(io::Error::other("invalid or oversized package"));
                }
                files.push((name, String::from_utf8(bytes).map_err(io::Error::other)?));
            }
        }
        Ok(())
    }
    let mut files = vec![("package.toml".into(), fs::read_to_string("package.toml")?)];
    collect(&cwd, &meta.src_dir, &mut files, &mut 0)?;
    files.sort();
    let bytes = serde_json::to_vec(&files)?;
    if bytes.len() as u64 > MAX {
        return Err(io::Error::other("package exceeds 32 MiB"));
    }
    let dest = target.join(&meta.name);
    fs::create_dir_all(&dest)?;
    directory(&dest)?;
    let stage = Staging::new(&dest)?;
    let data = stage.0.join("data");
    let sum = stage.0.join("sum");
    fs::write(&data, &bytes)?;
    fs::write(&sum, hex_encode(&sha256(&bytes)))?;
    fs::hard_link(sum, dest.join(format!("{version}.sha256")))?;
    fs::hard_link(data, dest.join(format!("{version}.json")))?;
    println!("Packed {} {version}", meta.name);
    Ok(0)
}
