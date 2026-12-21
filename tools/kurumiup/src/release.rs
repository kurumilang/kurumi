// The signed manifest has one canonical representation. No release-provided
// filename becomes a filesystem operand.
use crate::{policy::hex, version::Version};
use std::collections::HashSet;

pub const TARGET: &str = "x86_64-unknown-linux-gnu";
pub const MANAGER: &str = env!("CARGO_PKG_VERSION");
pub const LIMITS: [u64; 5] = [512 * 1024, 64 * 1024, 64 << 20, 64 << 20, 128 << 20];

pub fn names(version: &str) -> [String; 5] {
    names_for(version, MANAGER)
}
pub fn names_for(version: &str, manager: &str) -> [String; 5] {
    [
        "release.v1".into(),
        format!("kurumiup-{manager}.sh"),
        format!("kurumiup-{manager}-{TARGET}"),
        format!("kurumi-{version}-source.tar.gz"),
        format!("kurumi-{version}-{TARGET}.tar.gz"),
    ]
}

fn lines(bytes: &[u8]) -> Option<impl Iterator<Item = &str>> {
    let s = std::str::from_utf8(bytes).ok()?.strip_suffix('\n')?;
    s.bytes()
        .all(|b| b == b'\n' || b == b' ' || b.is_ascii_graphic())
        .then(|| s.split('\n'))
}

pub fn manifest<'a>(bytes: &'a [u8], files: &[String; 5]) -> Option<[&'a str; 5]> {
    let mut rows = lines(bytes)?;
    let mut hashes = [""; 5];
    for (file, hash) in files.iter().zip(&mut hashes) {
        let (value, name) = rows.next()?.split_once("  ")?;
        if !hex(value, 64) || name != file {
            return None;
        }
        *hash = value;
    }
    rows.next().is_none().then_some(hashes)
}

fn size(s: &str, cap: u64) -> Option<u64> {
    let value = s.parse::<u64>().ok()?;
    (value > 0 && value <= cap && value.to_string() == s).then_some(value)
}

pub struct Member {
    pub path: String,
    pub hash: String,
    pub length: u64,
}
pub struct Record {
    pub commit: String,
    pub sizes: [u64; 4],
    pub binary: Vec<Member>,
}

pub fn record(bytes: &[u8], version: &str, files: &[String; 5]) -> Option<Record> {
    Version::parse(version)?;
    let mut rows = lines(bytes)?;
    for expected in ["kurumi-release-v1", version, MANAGER, TARGET] {
        if rows.next()? != expected {
            return None;
        }
    }
    let commit = rows.next()?;
    if !hex(commit, 40) {
        return None;
    }
    let mut sizes = [0; 4];
    for (i, value) in sizes.iter_mut().enumerate() {
        let (length, name) = rows.next()?.split_once(' ')?;
        if name != files[i + 1] {
            return None;
        }
        *value = size(length, LIMITS[i + 1])?;
    }
    let mut binary = Vec::new();
    let mut seen = HashSet::new();
    let mut expanded = 0;
    let mut roots = [false; 2];
    for row in rows {
        let mut fields = row.split(' ');
        let kind = fields.next()?;
        let hash = fields.next()?;
        let length = size(fields.next()?, 128 << 20)?;
        let path = fields.next()?;
        if fields.next().is_some()
            || !hex(hash, 64)
            || path.len() > 255
            || !path
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-/".contains(&b))
            || path.split('/').any(|s| s.is_empty() || s.starts_with('.'))
            || !seen.insert((kind, path))
            || seen.len() > 2048
        {
            return None;
        }
        expanded += length;
        if expanded > 256 << 20 {
            return None;
        }
        match kind {
            "source" => roots[0] |= path == "Cargo.lock",
            "binary" => {
                roots[1] |= path == "bin/kurumi";
                binary.push(Member {
                    path: path.into(),
                    hash: hash.into(),
                    length,
                });
            }
            _ => return None,
        }
    }
    for &(kind, path) in &seen {
        if path
            .match_indices('/')
            .any(|(i, _)| seen.contains(&(kind, &path[..i])))
        {
            return None;
        }
    }
    (roots == [true, true]).then_some(Record {
        commit: commit.to_owned(),
        sizes,
        binary,
    })
}
