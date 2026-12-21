use super::*;
use crate::{release::TARGET, store::deposit};
use flate2::{Compression, GzBuilder};
use std::{io::Write, os::unix::fs::MetadataExt};

const FILES: &str = include_str!("../../store/binary-v1.list");

fn gzip(raw: &[u8]) -> Vec<u8> {
    let mut w = GzBuilder::new()
        .operating_system(3)
        .write(Vec::new(), Compression::best());
    w.write_all(raw).unwrap();
    w.finish().unwrap()
}

// GNU tar produces the independent positive control. It never extracts.
fn sample() -> (Vec<u8>, String) {
    sample_for(VERSION)
}
fn sample_for(version: &str) -> (Vec<u8>, String) {
    let d = Scratch::new().unwrap();
    let name = format!("kurumi-{version}-{TARGET}");
    let mut list = String::new();
    for path in FILES.split_whitespace() {
        let file = d.0.join(&name).join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, "data").unwrap();
        if path == "bin/kurumi" {
            fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap()
        }
        list.push_str(&format!("binary {} 4 {path}\n", digest(&file)));
    }
    let tar = Command::new("/usr/bin/tar")
        .current_dir(&d.0)
        .env_clear()
        .args([
            "--format=ustar",
            "--sort=name",
            "--owner=0",
            "--group=0",
            "--numeric-owner",
            "--mtime=@1797759911",
            "--mode=a=rX,u+w",
            "-cf",
            "-",
            &name,
        ])
        .output()
        .unwrap();
    assert!(tar.status.success());
    // Host GNU tar 1.35 encodes unused device fields as NUL bytes.
    // Normalize only these known fixture headers to the pinned D4 encoding.
    let mut raw = tar.stdout;
    for block in raw.as_chunks_mut::<512>().0 {
        if &block[257..265] == b"ustar\x0000" && block[329..345] == [0; 16] {
            block[329..345].copy_from_slice(b"0000000\x000000000\x00");
            fix_sum(block);
        }
    }
    (raw, list)
}

fn verified(data: &[u8], list: &str) -> Check<VerifiedRelease> {
    let f = Fixture::new();
    let names = release::names(VERSION);
    fs::write(f.dir.0.join(&names[4]), data).unwrap();
    let path = f.dir.0.join(&names[0]);
    let r = fs::read_to_string(&path).unwrap();
    let (before, _) = r.split_once("binary ").unwrap();
    let r = before.replace(
        &format!("4 {}", names[4]),
        &format!("{} {}", data.len(), names[4]),
    );
    fs::write(path, r + list).unwrap();
    f.refresh();
    f.run()
}
fn put(d: &Scratch, v: VerifiedRelease) -> Check<()> {
    let base = File::open(&d.0).unwrap();
    let result = deposit(&base, v);
    // Mirror Store::drop even if a parallel child inherited the descriptor.
    base.unlock().unwrap();
    result
}
fn reject(data: &[u8], list: &str) {
    let d = Scratch::new().unwrap();
    let v = verified(data, list).unwrap();
    assert!(put(&d, v).is_err());
    assert_eq!(fs::read_dir(d.0.join("toolchains")).unwrap().count(), 0);
}

#[test]
fn verified_only_and_no_clobber() {
    let (raw, list) = sample();
    let d = Scratch::new().unwrap();
    let data = gzip(&raw);
    let mut v = verified(&data, &list).unwrap();
    assert!(v.archive.write_all(b"bad").is_err());
    fs::write(v._snapshot.0.join(&release::names(VERSION)[4]), "different").unwrap();
    put(&d, v).unwrap();
    let bin =
        d.0.join("toolchains")
            .join(VERSION)
            .join(TARGET)
            .join("bin/kurumi");
    let meta = fs::metadata(&bin).unwrap();
    assert_eq!(meta.mode() & 0o7777, 0o500);
    assert_eq!(meta.nlink(), 1);
    assert_eq!(fs::read(&bin).unwrap(), b"data");
    assert!(put(&d, verified(&data, &list).unwrap()).is_err());
    assert_eq!(fs::metadata(bin).unwrap().ino(), meta.ino());
    assert!(!d.0.join("current").exists());
}

fn fix_sum(header: &mut [u8]) {
    header[148..156].fill(32);
    let sum: u32 = header[..512].iter().map(|b| *b as u32).sum();
    header[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
}

#[test]
fn hostile_headers_with_valid_checksums() {
    let (raw, list) = sample();
    for ty in b"12346xgLS" {
        let mut bad = raw.clone();
        bad[512 + 156] = *ty;
        if matches!(ty, b'1' | b'2') {
            bad[512 + 157..512 + 163].copy_from_slice(b"../out")
        }
        fix_sum(&mut bad[512..]);
        reject(&gzip(&bad), &list);
    }
    for name in ["../out", "/abs", "bad\\file", "extra", "bad//file"] {
        let mut bad = raw.clone();
        bad[512..612].fill(0);
        bad[512..512 + name.len()].copy_from_slice(name.as_bytes());
        fix_sum(&mut bad[512..]);
        reject(&gzip(&bad), &list);
    }
    let mut bad = raw.clone();
    bad[612..619].copy_from_slice(b"0004777");
    fix_sum(&mut bad[512..]);
    reject(&gzip(&bad), &list);
    bad = raw.clone();
    bad.copy_within(512..1536, 1536);
    reject(&gzip(&bad), &list);
}

#[test]
fn truncation_bombs_and_inventory() {
    let (raw, list) = sample();
    for index in [148, 1024, 1030, raw.len() - 1] {
        let mut bad = raw.clone();
        bad[index] ^= 1;
        reject(&gzip(&bad), &list);
    }
    let mut data = gzip(&raw);
    data.pop();
    reject(&data, &list);
    let data = gzip(&raw);
    reject(&[data.clone(), gzip(&[])].concat(), &list);
    reject(&gzip(&vec![0; 4 << 20]), &list);
    reject(&data, list.split_once('\n').unwrap().1);
    reject(&data, &format!("{list}binary {HASH} 4 unexpected\n"));
    let mut large = list.clone();
    for i in 0..2048 {
        large.push_str(&format!("binary {HASH} 1 file{i}\n"));
    }
    assert!(verified(&data, &large).is_err());
    assert!(verified(&data, &list.replace(" 4 ", " 134217728 ")).is_err());
}

#[test]
fn refuses_foreign_destinations_and_contention() {
    let (raw, list) = sample();
    let data = gzip(&raw);
    let d = Scratch::new().unwrap();
    let other = Scratch::new().unwrap();
    let path = d.0.join("toolchains");
    symlink(&other.0, &path).unwrap();
    assert!(put(&d, verified(&data, &list).unwrap()).is_err());
    assert_eq!(fs::read_dir(&other.0).unwrap().count(), 0);
    fs::remove_file(&path).unwrap();
    let lock = File::open(&d.0).unwrap();
    lock.try_lock().unwrap();
    assert!(put(&d, verified(&data, &list).unwrap()).is_err());
    assert!(!path.exists());
    lock.unlock().unwrap();
    drop(lock);
    fs::set_permissions(&d.0, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(put(&d, verified(&data, &list).unwrap()).is_err());
}

mod lifecycle;
