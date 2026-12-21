// Recognize one deterministic release format. Never interpret a tar pathname,
// size or type as an instruction. Generate the expected headers from E2.
use crate::{
    release::{Member, TARGET},
    store,
};
use flate2::bufread::GzDecoder;
use std::{
    collections::BTreeMap,
    fs::File,
    io::{BufRead, BufReader, Read},
    time::{Duration, Instant},
};

type Check<T> = Result<T, &'static str>;
const GZIP: [u8; 10] = [31, 139, 8, 0, 0, 0, 0, 0, 2, 3];
const REQUIRED: &str = include_str!("binary-v1.list");

fn plan(members: &[Member]) -> Check<BTreeMap<Vec<&str>, Option<&Member>>> {
    let mut tree = BTreeMap::new();
    tree.insert(Vec::new(), None);
    for m in members {
        let parts: Vec<_> = m.path.split('/').collect();
        if parts.len() > 16
            || parts
                .iter()
                .any(|s| s.is_empty() || s.starts_with('.') || s.contains('\\'))
            || (parts[0] == "bin" && m.path != "bin/kurumi")
        {
            return Err("unsafe inventory path");
        }
        for i in 1..parts.len() {
            if tree.entry(parts[..i].to_vec()).or_insert(None).is_some() {
                return Err("path collision");
            }
        }
        if tree.insert(parts, Some(m)).is_some() || tree.len() > 2048 {
            return Err("duplicate or excessive members");
        }
    }
    if members.len() != REQUIRED.lines().count()
        || REQUIRED
            .lines()
            .any(|n| !members.iter().any(|m| m.path == n))
    {
        return Err("unexpected or missing release member");
    }
    Ok(tree)
}

// GNU tar --format=ustar --numeric-owner, with no extended names or metadata.
fn header(name: &str, mode: u32, size: u64, stamp: &[u8], kind: u8) -> Check<[u8; 512]> {
    if name.len() > 100 {
        return Err("ustar name exceeds release profile");
    }
    let mut b = [0u8; 512];
    b[..name.len()].copy_from_slice(name.as_bytes());
    b[100..108].copy_from_slice(format!("{mode:07o}\0").as_bytes());
    b[108..124].copy_from_slice(b"0000000\x000000000\x00");
    b[124..136].copy_from_slice(format!("{size:011o}\0").as_bytes());
    b[136..148].copy_from_slice(stamp);
    b[148..156].fill(b' ');
    b[156] = kind;
    b[257..265].copy_from_slice(b"ustar\x0000");
    b[329..345].copy_from_slice(b"0000000\x000000000\x00");
    let sum: u32 = b.iter().map(|v| *v as u32).sum();
    b[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
    Ok(b)
}

fn zeroes(r: &mut impl Read, len: usize) -> Check<()> {
    let mut buf = [0; 11264];
    r.read_exact(&mut buf[..len])
        .map_err(|_| "truncated padding")?;
    if buf[..len].iter().any(|b| *b != 0) {
        return Err("nonzero padding or unexpected archive entry");
    }
    Ok(())
}

pub(super) fn extract(file: File, version: &str, members: &[Member], dest: &File) -> Check<()> {
    let tree = plan(members)?;
    let start = Instant::now();
    let root = format!("kurumi-{version}-{TARGET}");
    let mut input = BufReader::new(file);
    if !input
        .fill_buf()
        .map_err(|_| "gzip input")?
        .starts_with(&GZIP)
    {
        return Err("noncanonical gzip header");
    }
    let mut stream = GzDecoder::new(input);
    let mut stamp = [0; 12];
    let mut total = 0usize;
    for (parts, entry) in tree {
        if start.elapsed() > Duration::from_secs(120) {
            return Err("archive time budget exceeded");
        }
        let mut actual = [0; 512];
        stream
            .read_exact(&mut actual)
            .map_err(|_| "truncated archive header")?;
        if parts.is_empty() {
            stamp.copy_from_slice(&actual[136..148]);
            if stamp[11] != 0 || !stamp[..11].iter().all(|b| matches!(b, b'0'..=b'7')) {
                return Err("invalid release epoch");
            }
        }
        let mut name = format!("{root}/{}", parts.join("/"));
        let (mode, len, kind) = match entry {
            Some(m) => (
                if m.path == "bin/kurumi" { 0o755 } else { 0o644 },
                m.length,
                b'0',
            ),
            None => {
                if !parts.is_empty() {
                    name.push('/')
                }
                (0o755, 0, b'5')
            }
        };
        if actual != header(&name, mode, len, &stamp, kind)? {
            return Err("archive header differs from signed release profile");
        }
        total += 512;
        if let Some(m) = entry {
            store::write_member(dest, &parts, m, &mut stream)?;
            let pad = (512 - len as usize % 512) % 512;
            zeroes(&mut stream, pad)?;
            total += len as usize + pad;
        } else if !parts.is_empty() {
            store::make_dir(dest, &parts)?;
        }
    }
    zeroes(&mut stream, (total + 1024).next_multiple_of(10240) - total)?;
    if stream
        .read(&mut [0])
        .map_err(|_| "gzip integrity failure")?
        != 0
        || !stream
            .into_inner()
            .fill_buf()
            .map_err(|_| "gzip input")?
            .is_empty()
    {
        return Err("trailing archive or gzip data");
    }
    Ok(())
}
