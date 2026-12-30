// All store mutations hold the base directory lock. No user path is a cleanup root.
use super::*;
use crate::version::Version;
use std::{
    collections::BTreeSet,
    fs as disk,
    io::Write,
    os::unix::fs::{OpenOptionsExt, symlink},
    path::PathBuf,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

type Authenticate = fn(&Path, &str) -> Check<Vec<Member>>;
type Probe = fn(&Path, &str) -> Check<()>;

pub(crate) struct Store {
    manager: bool,
    base: File,
    bin: File,
    root: PathBuf,
    public: PathBuf,
    auth: Authenticate,
    probe: Probe,
}

fn sync(p: &Path) -> Check<()> {
    File::open(p)
        .and_then(|d| d.sync_all())
        .map_err(|_| "directory synchronization failed")
}
fn present(p: &Path) -> Check<bool> {
    match p.symlink_metadata() {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        _ => Err("cannot inspect managed path"),
    }
}
fn private(p: &Path) -> Check<()> {
    let m = p
        .symlink_metadata()
        .map_err(|_| "missing managed directory")?;
    if !m.is_dir() || m.uid() != geteuid().as_raw() || m.mode() & 0o7777 != 0o700 {
        return Err("unsafe managed directory");
    }
    Ok(())
}
fn entries(p: &Path) -> Check<BTreeSet<String>> {
    let mut names = BTreeSet::new();
    for e in disk::read_dir(p).map_err(|_| "cannot list store")? {
        if names.len() >= 2048 {
            return Err("too many entries");
        }
        names.insert(
            e.map_err(|_| "invalid directory entry")?
                .file_name()
                .into_string()
                .map_err(|_| "foreign filename")?,
        );
    }
    Ok(names)
}
fn valid(s: &str) -> Check<Version> {
    Version::parse(s).ok_or("invalid stored version")
}
fn mv(from: &Path, to: &Path, flags: RenameFlags) -> Check<()> {
    fs::renameat_with(fs::CWD, from, fs::CWD, to, flags).map_err(|_| "atomic rename failed")
}
fn regular(p: &Path, mode: u32) -> Check<File> {
    let f = disk::OpenOptions::new()
        .read(true)
        .custom_flags((OFlags::NOFOLLOW | OFlags::NONBLOCK).bits() as i32)
        .open(p)
        .map_err(|_| "cannot open managed file")?;
    let m = f.metadata().map_err(|_| "cannot inspect file")?;
    if !m.is_file() || m.uid() != geteuid().as_raw() || m.nlink() != 1 || m.mode() & 0o7777 != mode
    {
        return Err("foreign or modified managed file");
    }
    Ok(f)
}
fn check_receipt(path: &Path) -> Check<()> {
    private(path)?;
    if entries(path)? != verify::RECEIPT.map(String::from).into() {
        return Err("unexpected receipt contents");
    }
    for name in verify::RECEIPT {
        let file = regular(&path.join(name), 0o400)?;
        if name == "SHA256SUMS" && file.metadata().map_err(|_| "manifest stat")?.len() > 4096 {
            return Err("oversized manifest");
        }
    }
    Ok(())
}

fn target(v: &str) -> PathBuf {
    Path::new("toolchains").join(v).join(TARGET)
}
fn tree(path: &Path, members: &[Member], cleanup: bool, manager: bool) -> Check<()> {
    private(path)?;
    let dest = path.join(TARGET);
    let top = entries(path)?;
    if cleanup && top.is_empty() {
        return Ok(());
    }
    if top != [TARGET.to_string()].into() {
        return Err("unexpected version directory contents");
    }
    private(&dest)?;
    let expected: BTreeSet<_> = members.iter().map(|m| m.path.as_str()).collect();
    if expected
        != if manager {
            ["bin/kurumiup"].into()
        } else {
            include_str!("binary-v1.list").lines().collect()
        }
    {
        return Err("invalid receipt inventory");
    }
    let mut dirs = BTreeSet::from([PathBuf::new()]);
    for m in members {
        let p = Path::new(&m.path);
        dirs.extend(p.ancestors().skip(1).map(PathBuf::from));
    }
    for dir in &dirs {
        let p = dest.join(dir);
        if cleanup && !present(&p)? {
            continue;
        }
        private(&p)?;
        for name in entries(&p)? {
            let entry = dir.join(name);
            if !dirs.contains(&entry) && !expected.contains(entry.to_str().ok_or("foreign entry")?)
            {
                return Err("unowned files in toolchain");
            }
        }
    }
    for m in members {
        let p = dest.join(&m.path);
        if cleanup && !present(&p)? {
            continue;
        }
        let f = regular(
            &p,
            if matches!(m.path.as_str(), "bin/kurumi" | "bin/kurumiup") {
                0o500
            } else {
                0o400
            },
        )?;
        if f.metadata().map_err(|_| "file metadata")?.len() != m.length {
            return Err("toolchain size mismatch");
        }
        verify::checksum_file(f, &m.hash)?;
    }
    if cleanup {
        for m in members {
            let p = dest.join(&m.path);
            if present(&p)? {
                disk::remove_file(p).map_err(|_| "incomplete toolchain cleanup")?;
            }
        }
        for dir in dirs.iter().rev() {
            let p = dest.join(dir);
            if present(&p)? {
                sync(&p)?;
                disk::remove_dir(p).map_err(|_| "directory cleanup failed")?;
            }
        }
        sync(path)?;
    }
    Ok(())
}

pub(crate) fn smoke(path: &Path, v: &str) -> Check<()> {
    probe_version(
        path,
        "version",
        &format!("kurumi {v} (native Linux x86-64)\n"),
    )
}
fn probe_version(path: &Path, arg: &str, expected: &str) -> Check<()> {
    let mut f = File::open(path).map_err(|_| "cannot open compiler")?;
    let mut hdr = [0; 64];
    f.read_exact(&mut hdr).map_err(|_| "short ELF")?;
    if &hdr[..6] != b"\x7fELF\x02\x01" || hdr[16..20] != [3, 0, 62, 0] {
        return Err("expected x86-64 PIE");
    }
    use std::os::unix::fs::FileExt;
    let offset = u64::from_le_bytes(hdr[32..40].try_into().unwrap());
    let count = u16::from_le_bytes([hdr[56], hdr[57]]);
    if hdr[54..56] != [56, 0] || count > 128 {
        return Err("invalid ELF program headers");
    }
    const LOADER: &[u8] = b"/lib64/ld-linux-x86-64.so.2\0";
    let mut found = false;
    for i in 0..count {
        let mut ph = [0; 56];
        f.read_exact_at(
            &mut ph,
            offset
                .checked_add(u64::from(i) * 56)
                .ok_or("invalid ELF offset")?,
        )
        .map_err(|_| "short program header")?;
        if ph[..4] == [3, 0, 0, 0] {
            if found || u64::from_le_bytes(ph[32..40].try_into().unwrap()) != LOADER.len() as u64 {
                return Err("invalid ELF interpreter");
            }
            let mut buf = [0; LOADER.len()];
            f.read_exact_at(&mut buf, u64::from_le_bytes(ph[8..16].try_into().unwrap()))
                .map_err(|_| "short interpreter")?;
            if buf != LOADER {
                return Err("unexpected interpreter");
            }
            found = true;
        }
    }
    if !found {
        return Err("missing ELF interpreter");
    }
    // Direct execution also requires the kernel to resolve the ELF interpreter.
    let mut child = Command::new(path)
        .arg(arg)
        .env_clear()
        .current_dir("/")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "compiler loader or execution failure")?;
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) => return Err("compiler version failed"),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("compiler timeout");
            }
        }
    }
    fn output(pipe: impl Read + std::os::fd::AsFd) -> Check<Vec<u8>> {
        fs::fcntl_setfl(&pipe, OFlags::NONBLOCK).map_err(|_| "cannot bound compiler output")?;
        let mut data = Vec::new();
        pipe.take(512)
            .read_to_end(&mut data)
            .map_err(|_| "incomplete compiler output")?;
        Ok(data)
    }
    if !output(child.stderr.take().ok_or("missing stderr")?)?.is_empty()
        || output(child.stdout.take().ok_or("missing stdout")?)? != expected.as_bytes()
    {
        return Err("executable identity mismatch");
    }
    Ok(())
}

impl Store {
    fn data(&self) -> PathBuf {
        PathBuf::from(format!("/proc/self/fd/{}", self.base.as_raw_fd()))
    }
    fn links(&self) -> PathBuf {
        PathBuf::from(format!("/proc/self/fd/{}", self.bin.as_raw_fd()))
    }
    fn versions(&self) -> PathBuf {
        self.data().join("toolchains")
    }
    fn receipts(&self) -> PathBuf {
        self.data().join("receipts")
    }
    fn executable(&self) -> &'static str {
        if self.manager { "kurumiup" } else { "kurumi" }
    }
    fn launcher(&self) -> PathBuf {
        self.links().join(self.executable())
    }
    fn anchor(&self) -> PathBuf {
        self.links().join(if self.manager {
            ".kurumiup-manager-link"
        } else {
            ".kurumiup-link"
        })
    }
    fn link_target(&self) -> PathBuf {
        self.root.join("current/bin").join(self.executable())
    }
    fn current(&self) -> Check<Option<String>> {
        let path = self.data().join("current");
        if !present(&path)? {
            return Ok(None);
        }
        let value = disk::read_link(path).map_err(|_| "foreign current entry")?;
        let version = value
            .iter()
            .nth(1)
            .and_then(OsStr::to_str)
            .ok_or("invalid current pointer")?;
        valid(version)?;
        if value.as_os_str() != target(version).as_os_str() {
            return Err("invalid current target");
        }
        Ok(Some(version.to_owned()))
    }
    fn check_public(&self) -> Check<()> {
        let a = self
            .anchor()
            .symlink_metadata()
            .map_err(|_| "missing launcher ownership anchor")?;
        let b = self
            .launcher()
            .symlink_metadata()
            .map_err(|_| "missing launcher")?;
        if a.ino() != b.ino()
            || a.dev() != b.dev()
            || a.nlink() != 2
            || a.uid() != geteuid().as_raw()
            || disk::read_link(self.launcher()).map_err(|_| "foreign launcher")?
                != self.link_target()
        {
            return Err("launcher ownership conflict");
        }
        Ok(())
    }
    fn inspect(&self, v: &str, authenticate: bool) -> Check<()> {
        valid(v)?;
        let path = self.receipts().join(v);
        check_receipt(&path)?;
        let files = if self.manager {
            manager_files(&path, v)?
        } else if authenticate {
            (self.auth)(&path, v)?
        } else {
            verify::receipt(&path, v, None)?
        };
        tree(&self.versions().join(v), &files, false, self.manager)
    }
    fn save_receipt(&self, release: &VerifiedRelease) -> Check<()> {
        let receipts = self.receipts();
        let path = receipts.join(if self.manager {
            release::MANAGER
        } else {
            release.version()
        });
        if present(&path)? {
            check_receipt(&path)?;
            let current = disk::read(path.join("SHA256SUMS")).map_err(|_| "receipt read")?;
            if current
                != disk::read(release.receipt().join("SHA256SUMS")).map_err(|_| "manifest read")?
            {
                return Err("version already bound to different bytes");
            }
            return Ok(());
        }
        let parent = directory(&self.base, OsStr::new("receipts"), false)?;
        check_dir(&parent, true)?;
        let nonce = begin_stage(&self.base, "receipts", &parent)?;
        let stage = receipts.join(&nonce);
        let result = (|| {
            for name in verify::RECEIPT {
                let mut out = disk::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o400)
                    .open(stage.join(name))
                    .map_err(|_| "receipt creation failed")?;
                let bytes = disk::read(release.receipt().join(name))
                    .map_err(|_| "receipt source missing")?;
                out.write_all(&bytes)
                    .and_then(|_| out.sync_all())
                    .map_err(|_| "receipt write failed")?;
            }
            point("receipt")?;
            sync(&stage)?;
            mv(&stage, &path, RenameFlags::NOREPLACE)?;
            sync(&receipts)
        })();
        if result.is_err() && present(&stage)? {
            private(&stage)?;
            for name in verify::RECEIPT {
                let p = stage.join(name);
                if present(&p)? {
                    regular(&p, 0o400)?;
                    disk::remove_file(p).map_err(|_| "receipt cleanup failed")?;
                }
            }
            disk::remove_dir(stage).map_err(|_| "receipt staging retained")?;
            sync(&receipts)?;
        }
        finish_stage(&self.base, "receipts", &nonce)?;
        result
    }
}

pub(super) fn point(label: &str) -> Check<()> {
    #[cfg(test)]
    if let Some(failure) = FAULT.with(|f| f.get()).filter(|x| x.0 == label) {
        match failure.1 {
            "kill" => {
                println!("READY-FOR-KILL");
                std::io::stdout().flush().unwrap();
                std::thread::sleep(Duration::from_secs(20));
                panic!("parent did not terminate test");
            }
            "space" => return Err("simulated ENOSPC"),
            _ => return Err("simulated EACCES"),
        }
    }
    let _ = label;
    Ok(())
}
#[cfg(test)]
thread_local! {pub(crate) static FAULT:std::cell::Cell<Option<(&'static str,&'static str)>>=const{std::cell::Cell::new(None)};}

fn unlink_link(p: &Path, expected: &Path) -> Check<()> {
    if present(p)? {
        if disk::read_link(p)
            .map_err(|_| "unexpected transaction entry")?
            .as_os_str()
            != expected.as_os_str()
        {
            return Err("transaction pointer changed");
        }
        disk::remove_file(p).map_err(|_| "pointer cleanup failed")?;
    }
    Ok(())
}

impl Store {
    fn journal(&self) -> Check<bool> {
        Ok(present(&self.data().join("pending"))? || present(&self.data().join("committed"))?)
    }

    // A single durable rename is the decision point. Before it undo the
    // operation. After it finish disposal, never attempt an inverse switch.
    fn transaction(&self, remove: bool, old: Option<&str>, v: &str) -> Check<()> {
        let root = self.data();
        let pending = root.join("pending");
        let current = root.join("current");
        let next = root.join(".next");
        let trash = self.versions().join(".trash");
        if present(&next)? || present(&trash)? || self.journal()? {
            return Err("reserved transaction path occupied");
        }
        let intent = format!(
            "{}/{}/{v}",
            if remove { "del" } else { "set" },
            old.unwrap_or("-")
        );
        symlink(&intent, &pending).map_err(|_| "cannot create journal")?;
        let result = (|| {
            sync(&root)?;
            point("journal")?;
            if remove {
                if old == Some(v) {
                    self.check_public()?;
                    disk::remove_file(self.launcher()).map_err(|_| "launcher detach failed")?;
                    sync(&self.links())?;
                    point("detach")?;
                    mv(&current, &next, RenameFlags::NOREPLACE)?;
                    sync(&root)?;
                }
                mv(&self.versions().join(v), &trash, RenameFlags::NOREPLACE)?;
                sync(&self.versions())?;
                point("quarantine")?;
            } else {
                symlink(target(v), &next).map_err(|_| "cannot stage pointer")?;
                sync(&root)?;
                point("prepared")?;
                mv(
                    &next,
                    &current,
                    if old.is_some() {
                        RenameFlags::EXCHANGE
                    } else {
                        RenameFlags::NOREPLACE
                    },
                )?;
                sync(&root)?;
                point("switched")?;
                if old.is_none() {
                    symlink(self.link_target(), self.anchor())
                        .map_err(|_| "cannot create launcher anchor")?;
                    sync(&self.links())?;
                    point("anchor")?;
                    disk::hard_link(self.anchor(), self.launcher())
                        .map_err(|_| "public link occupied")?;
                    sync(&self.links())?;
                }
                self.check_public()?;
                point("public")?;
                (self.probe)(&self.public.join(self.executable()), v)?;
            }
            point("before-commit")?;
            mv(&pending, &root.join("committed"), RenameFlags::NOREPLACE)
        })();
        if let Err(e) = result {
            self.recover()
                .map_err(|_| "rollback incomplete, journal retained")?;
            return Err(e);
        }
        sync(&root).map_err(|_| "commit sync uncertain, check journal")?;
        point("committed")?;
        self.recover()
    }

    fn recover(&self) -> Check<()> {
        let root = self.data();
        let done = present(&root.join("committed"))?;
        if done && present(&root.join("pending"))? {
            return Err("conflicting journals");
        }
        let journal = root.join(if done { "committed" } else { "pending" });
        if !present(&journal)? {
            return Ok(());
        }
        let intent = disk::read_link(&journal).map_err(|_| "invalid journal")?;
        let fields: Vec<_> = intent
            .to_str()
            .ok_or("invalid journal")?
            .split('/')
            .collect();
        let [op, prev, v] = fields[..] else {
            return Err("invalid journal");
        };
        valid(v)?;
        let old = if prev == "-" {
            None
        } else {
            valid(prev)?;
            Some(prev)
        };
        let current = root.join("current");
        let next = root.join(".next");
        let active = self.current()?;
        let at = active.as_deref();
        match op {
            "set" if old != Some(v) => {
                if done {
                    if at != Some(v) {
                        return Err("committed target changed");
                    }
                    self.check_public()?;
                    if let Some(previous) = old {
                        unlink_link(&next, &target(previous))?;
                    }
                } else if let Some(previous) = old {
                    if at == Some(v) {
                        self.inspect(previous, false)?;
                        if disk::read_link(&next).ok() != Some(target(previous)) {
                            return Err("lost prior pointer");
                        }
                        mv(&next, &current, RenameFlags::EXCHANGE)?;
                        sync(&root)?;
                    } else if at != old {
                        return Err("unknown active version");
                    }
                    unlink_link(&next, &target(v))?;
                } else {
                    if present(&self.launcher())? {
                        self.check_public()?;
                        disk::remove_file(self.launcher()).map_err(|_| "cannot undo launcher")?;
                    }
                    unlink_link(&self.anchor(), &self.link_target())?;
                    sync(&self.links())?;
                    unlink_link(&current, &target(v))?;
                    unlink_link(&next, &target(v))?;
                }
            }
            "del" => {
                let trash = self.versions().join(".trash");
                let version = self.versions().join(v);
                if done {
                    if present(&version)? {
                        return Err("removed version replaced");
                    }
                    if old == Some(v) {
                        if at.is_some() || present(&self.launcher())? {
                            return Err("unexpected launcher");
                        }
                        unlink_link(&next, &target(v))?;
                        unlink_link(&self.anchor(), &self.link_target())?;
                        sync(&self.links())?;
                    }
                    if present(&trash)? {
                        let receipt = self.receipts().join(v);
                        check_receipt(&receipt)?;
                        let files = if self.manager {
                            manager_files(&receipt, v)?
                        } else {
                            verify::receipt(&receipt, v, None)?
                        };
                        tree(&trash, &files, true, self.manager)?;
                        disk::remove_dir(&trash).map_err(|_| "cleanup incomplete")?;
                    }
                } else {
                    if present(&trash)? {
                        mv(&trash, &version, RenameFlags::NOREPLACE)?;
                        sync(&self.versions())?;
                    }
                    if old == Some(v) {
                        self.inspect(v, false)?;
                        if at.is_none() {
                            if disk::read_link(&next).ok() != Some(target(v)) {
                                return Err("prior pointer missing");
                            }
                            mv(&next, &current, RenameFlags::NOREPLACE)?;
                            sync(&root)?;
                        } else if at != old {
                            return Err("unexpected current pointer");
                        }
                        if !present(&self.launcher())? {
                            if disk::read_link(self.anchor()).ok() != Some(self.link_target()) {
                                return Err("launcher changed");
                            }
                            disk::hard_link(self.anchor(), self.launcher())
                                .map_err(|_| "cannot restore launcher")?;
                            sync(&self.links())?;
                        }
                        self.check_public()?;
                    }
                }
                sync(&self.versions())?;
            }
            _ => return Err("invalid journal operation"),
        }
        sync(&root)?;
        unlink_link(&journal, &intent)?;
        sync(&root)
    }
}

impl Store {
    pub(crate) fn open(
        root: PathBuf,
        public: PathBuf,
        base: File,
        bin: File,
        write: bool,
        auth: Authenticate,
        probe: Probe,
    ) -> Check<Self> {
        Self::open_inner(root, public, base, bin, write, Some((auth, probe)))
    }
    fn open_inner(
        root: PathBuf,
        public: PathBuf,
        base: File,
        bin: File,
        write: bool,
        compiler: Option<(Authenticate, Probe)>,
    ) -> Check<Self> {
        let manager = compiler.is_none();
        let (auth, probe) = compiler.unwrap_or((manager_files, manager_probe));
        check_dir(&base, true)?;
        check_dir(&bin, false)?;
        for dir in [&base, &bin] {
            fs::flock(
                dir,
                if write {
                    FlockOperation::NonBlockingLockExclusive
                } else {
                    FlockOperation::NonBlockingLockShared
                },
            )
            .map_err(|_| "store busy or locking unavailable")?;
        }
        let s = Self {
            manager,
            root,
            public,
            base,
            bin,
            auth,
            probe,
        };
        for name in ["toolchains", "receipts"] {
            check_dir(&directory(&s.base, OsStr::new(name), write)?, true)?;
        }
        if write {
            recover_stage(&s)?;
            s.recover()?;
        }
        Ok(s)
    }
    fn installed(&self) -> Check<Vec<String>> {
        let mut names = Vec::new();
        for name in entries(&self.versions())? {
            let key = valid(&name).map_err(|_| "unexpected or interrupted version staging")?;
            private(&self.versions().join(&name))?;
            check_receipt(&self.receipts().join(&name))?;
            names.push((key, name));
        }
        names.sort();
        Ok(names.into_iter().map(|(_, s)| s).collect())
    }
    fn active(&self) -> Check<Option<String>> {
        let old = self.current()?;
        if let Some(v) = &old {
            self.check_public()?;
            private(&self.versions().join(v))?;
        } else if present(&self.launcher())? || present(&self.anchor())? {
            return Err("refusing to replace existing kurumi or unrelated launcher");
        }
        Ok(old)
    }
    pub(crate) fn read(&self, cmd: &str) -> Check<String> {
        if self.journal()? || present(&self.data().join("building"))? {
            return Err("pending recovery: retry a managed operation");
        }
        let old = self.active()?;
        let mut result = String::new();
        if cmd == "doctor" {
            let stat = fs::fstatvfs(&self.base).map_err(|_| "cannot inspect store space")?;
            result += &format!(
                "Store available bytes: {}\n",
                stat.f_bavail.saturating_mul(stat.f_frsize)
            );
            result.push_str(
                "Store checks local file integrity only. Signature policy reported separately.\n",
            );
            if entries(&self.data())?
                .iter()
                .any(|name| name.starts_with("interrupted.stage-"))
            {
                result.push_str("Warning: interrupted staging retained for manual review.\n");
            }
        }
        for v in self.installed()? {
            if cmd == "doctor" || old.as_ref() == Some(&v) {
                self.inspect(&v, false)?;
            }
            if cmd != "current" || old.as_ref() == Some(&v) {
                let dir = self.receipts().join(&v);
                check_receipt(&dir)?;
                let mut manifest = String::new();
                regular(&dir.join("SHA256SUMS"), 0o400)?
                    .take(4097)
                    .read_to_string(&mut manifest)
                    .map_err(|_| "receipt unreadable")?;
                let binary = verify_digest(&manifest, &v)?;
                result += &format!(
                    "{} {v} {TARGET} {binary}\n",
                    if old.as_ref() == Some(&v) { "*" } else { "-" }
                );
            }
        }
        if cmd == "current" && result.is_empty() {
            return Err("no active toolchain");
        }
        Ok(result)
    }
    pub(crate) fn change(&self, cmd: &str, v: &str, input: Option<VerifiedRelease>) -> Check<()> {
        self.change_report(cmd, v, input, &|_| {})
    }
    fn change_report(
        &self,
        cmd: &str,
        v: &str,
        input: Option<VerifiedRelease>,
        report: &dyn Fn(&str),
    ) -> Check<()> {
        let requested = valid(v)?;
        let current = self.active()?;
        let old = current.as_deref();
        let versions = self.installed()?;
        let exists = versions.iter().any(|s| s == v);
        if let Some(active) = old {
            self.inspect(active, false)?;
        }
        if cmd == "uninstall" {
            if !exists {
                return Err("version not installed");
            }
            if old == Some(v) && versions.len() > 1 {
                return Err("switch versions before removing active toolchain");
            }
            if old != Some(v) {
                self.inspect(v, false)?;
            }
            return self.transaction(true, old, v);
        }
        let highest = entries(&self.receipts())?
            .iter()
            .map(|n| valid(n))
            .collect::<Check<Vec<_>>>()?
            .into_iter()
            .max();
        let older = highest.is_some_and(|h| requested < h);
        match cmd {
            "install" if old.is_none() && older => return Err("implicit downgrade refused"),
            "install" => {}
            "update" if !older && old.is_some_and(|s| valid(s).is_ok_and(|x| requested > x)) => {}
            "default"
                if exists
                    && old.is_none_or(|s| valid(s).is_ok_and(|x| requested >= x))
                    && (!older || old.is_some()) => {}
            "rollback"
                if input.is_none()
                    && exists
                    && old.is_some_and(|s| valid(s).is_ok_and(|x| requested < x)) => {}
            _ => return Err("invalid version transition: use explicit rollback for downgrades"),
        }
        if let Some(package) = input {
            if package.version() != v {
                return Err("wrong release identity");
            }
            self.save_receipt(&package)?;
            if !exists {
                report("Extracting verified archive into private storage.");
                deposit(&self.base, package)?;
                point("stored")?;
            }
        } else if !exists {
            return Err("not installed");
        }
        report("Checking signed receipt and installed files.");
        self.inspect(v, true)?;
        (self.probe)(&self.root.join(target(v)).join("bin/kurumi"), v)?;
        if old == Some(v) || cmd == "install" && old.is_some() {
            return Ok(());
        }
        report("Version probe passed. Switching the active toolchain.");
        self.transaction(false, old, v)
    }
}

fn verify_digest<'a>(text: &'a str, v: &str) -> Check<&'a str> {
    Ok(
        release::manifest(text.as_bytes(), &release::names(v)).ok_or("invalid receipt manifest")?
            [4],
    )
}

use crate::{host, release};

use crate::Route;
fn paths(route: Route) -> Check<(PathBuf, PathBuf)> {
    let mut data = host::data_root()?;
    if route == Route::Manual {
        data.set_file_name("kurumi-manual");
    }
    let home = std::env::var_os("HOME").ok_or("missing HOME")?;
    let public = PathBuf::from(home).join(route.bin());
    if data.starts_with(&public) || public.starts_with(&data) {
        return Err("overlapping data and launcher directories");
    }
    Ok((data, public))
}

fn path_check(public: &Path, exe: &str) -> Check<()> {
    for path in std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()) {
        if path == public {
            return Ok(());
        }
        if present(&path.join(exe))? {
            return Err("PATH conflict: another executable precedes the managed launcher");
        }
    }
    Ok(())
}

fn open(route: Route, write: bool) -> Check<Store> {
    let (data, public) = paths(route)?;
    let base = root(&data, write, true)?;
    let bin = root(&public, write, false)?;
    Store::open(data, public, base, bin, write, verify::recheck, smoke)
}
pub(crate) fn read(route: Route, cmd: &str) -> Check<String> {
    let (data, public) = paths(route)?;
    if cmd == "doctor" {
        path_check(&public, "kurumi")?;
    }
    if !present(&data)? {
        if present(&public.join("kurumi"))? {
            return Err("unmanaged kurumi launcher");
        }
        return if cmd == "current" {
            Err("no active toolchain")
        } else {
            Ok(String::new())
        };
    }
    open(route, false)?.read(cmd)
}
pub(crate) fn change(
    route: Route,
    cmd: &str,
    v: &str,
    input: Option<VerifiedRelease>,
    ui: &crate::ui::Ui,
) -> Check<()> {
    if cmd != "uninstall" {
        crate::policy::production()?;
    }
    let (data, public) = paths(route)?;
    if input.is_none() && !present(&data)? {
        return Err("no managed installation");
    }
    if cmd != "uninstall" {
        path_check(&public, "kurumi")?;
    }
    open(route, true)?.change_report(cmd, v, input, &|message| ui.status(message))
}

// Release explicitly even if a concurrent fork still holds a duplicate of
// this open file description until exec. Kernel close covers process death.
impl Drop for Store {
    fn drop(&mut self) {
        let _ = fs::flock(&self.bin, FlockOperation::Unlock);
        let _ = fs::flock(&self.base, FlockOperation::Unlock);
    }
}

// A crash can leave a partially populated directory. Preserve it outside the
// installed namespace instead of guessing which unverified files can be deleted.
pub(super) fn begin_stage(base: &File, kind: &str, parent: &File) -> Check<String> {
    let mut nonce = [0; 16];
    File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut nonce))
        .map_err(|_| "stage nonce")?;
    let name = format!(".stage-{:032x}", u128::from_le_bytes(nonce));
    let path = PathBuf::from(format!("/proc/self/fd/{}", base.as_raw_fd()));
    let entry = Path::new(kind).join(&name);
    if present(&path.join(&entry))? {
        return Err("stage name occupied");
    }
    symlink(&entry, path.join("building")).map_err(|_| "cannot reserve stage")?;
    // On failure before mkdir succeeds we own only the marker, never a colliding directory.
    if let Err(e) = point("building-sync")
        .and_then(|_| sync(&path))
        .and_then(|_| point(kind))
        .and_then(|_| {
            fs::mkdirat(parent, name.as_str(), PRIVATE).map_err(|_| "cannot create stage")
        })
    {
        finish_stage(base, kind, &name)?;
        return Err(e);
    }
    Ok(name)
}

pub(super) fn finish_stage(base: &File, kind: &str, name: &str) -> Check<()> {
    let marker = PathBuf::from(format!("/proc/self/fd/{}/building", base.as_raw_fd()));
    unlink_link(&marker, &Path::new(kind).join(name))?;
    base.sync_all().map_err(|_| "stage journal sync")
}

fn recover_stage(s: &Store) -> Check<()> {
    let root = s.data();
    let marker = root.join("building");
    if !present(&marker)? {
        return Ok(());
    }
    if s.journal()? {
        return Err("conflicting staging journal");
    }
    let intent = disk::read_link(&marker).map_err(|_| "invalid stage journal")?;
    let (kind, name) = intent
        .to_str()
        .and_then(|x| x.split_once('/'))
        .ok_or("bad stage path")?;
    if !matches!(kind, "receipts" | "toolchains")
        || !name
            .strip_prefix(".stage-")
            .is_some_and(|n| crate::policy::hex(n, 32))
    {
        return Err("bad stage name");
    }
    let source = root.join(&intent);
    if present(&source)? {
        private(&source)?;
        mv(
            &source,
            &root.join(format!("interrupted{name}")),
            RenameFlags::NOREPLACE,
        )?;
        sync(&root.join(kind))?;
        sync(&root)?;
    }
    finish_stage(&s.base, kind, name)
}

// Manager receipts bind the compiler release that carried this manager.
// Local checks never grant execution authority. Bootstrap also requires a
// freshly authenticated release and a byte-identical running executable.
fn manager_files(path: &Path, v: &str) -> Check<Vec<Member>> {
    let mut record = String::new();
    regular(&path.join("release.v1"), 0o400)?
        .take(release::LIMITS[0] + 1)
        .read_to_string(&mut record)
        .map_err(|_| "invalid manager record")?;
    if record.len() as u64 > release::LIMITS[0] {
        return Err("oversized manager record");
    }
    let mut rows = record.lines();
    if rows.next() != Some("kurumi-release-v1") {
        return Err("invalid receipt format");
    }
    let version = rows.next().ok_or("missing compiler version")?;
    valid(version)?;
    if rows.next() != Some(v) || rows.next() != Some(TARGET) {
        return Err("wrong manager or target");
    }
    let names = release::names_for(version, v);
    let signed = disk::read(path.join("SHA256SUMS")).map_err(|_| "missing manager manifest")?;
    let hashes = release::manifest(&signed, &names).ok_or("invalid manager manifest")?;
    verify::checksum_file(regular(&path.join("release.v1"), 0o400)?, hashes[0])?;
    let (size, name) = rows
        .nth(2)
        .and_then(|s| s.split_once(' '))
        .ok_or("missing manager size")?;
    let length = size.parse::<u64>().map_err(|_| "invalid manager size")?;
    if name != names[2] || length == 0 || length > release::LIMITS[2] {
        return Err("invalid manager metadata");
    }
    Ok(vec![Member {
        path: "bin/kurumiup".into(),
        hash: hashes[2].into(),
        length,
    }])
}

fn manager_probe(path: &Path, v: &str) -> Check<()> {
    probe_version(
        path,
        "--version",
        &format!("kurumiup {v} (x86_64-linux-gnu)\n"),
    )
}
pub(crate) fn manager(v: &str, input: Option<VerifiedRelease>) -> Check<()> {
    let (data, public) = paths(Route::Managed)?;
    let data = data.join("manager");
    let install = input.is_some();
    if let Some(package) = &input {
        crate::policy::production()?;
        path_check(&public, "kurumiup")?;
        verify::checksum_file(
            File::open("/proc/self/exe").map_err(|_| "cannot identify running manager")?,
            &package.manager_hash,
        )?;
    } else if !present(&data)? {
        return Err("no managed manager installation");
    }
    let parent = data.parent().ok_or("missing manager root")?;
    let _base = root(parent, install, true)?;
    let base = root(&data, install, true)?;
    let bin = root(&public, install, false)?;
    let s = Store::open_inner(data, public, base, bin, true, None)?;
    match input {
        None => s.change("uninstall", v, None),
        Some(package) => s.bootstrap(
            &package,
            File::open("/proc/self/exe").map_err(|_| "cannot open running manager")?,
        ),
    }
}
impl Store {
    pub(crate) fn bootstrap(&self, package: &VerifiedRelease, mut executable: File) -> Check<()> {
        if !self.manager {
            return Err("wrong store for manager");
        }
        let v = release::MANAGER;
        let requested = valid(v)?;
        let old = self.active()?;
        if let Some(previous) = &old {
            self.inspect(previous, false)?;
        }
        for known in entries(&self.receipts())? {
            if valid(&known)? > requested {
                return Err("manager downgrade refused");
            }
        }
        let exists = self.installed()?.iter().any(|n| n == v);
        self.save_receipt(package)?;
        let receipt = self.receipts().join(v);
        check_receipt(&receipt)?;
        let files = manager_files(&receipt, v)?;
        let member = &files[0];
        if member.hash != package.manager_hash
            || executable.metadata().map_err(|_| "manager metadata")?.len() != member.length
        {
            return Err("wrong bootstrap executable");
        }
        if !exists {
            publish(&self.base, v, member.length, |dest| {
                make_dir(dest, &["bin"])?;
                write_member(dest, &["bin", "kurumiup"], member, &mut executable)
            })?;
        }
        self.inspect(v, false)?;
        (self.probe)(&self.root.join(target(v)).join("bin/kurumiup"), v)?;
        if old.as_deref() == Some(v) {
            return Ok(());
        }
        self.transaction(false, old.as_deref(), v)
    }
}

#[cfg(test)]
pub(crate) fn manager_fixture(root: &Path, public: &Path) -> Store {
    let mut s = Store::open_inner(
        root.into(),
        public.into(),
        File::open(root).unwrap(),
        File::open(public).unwrap(),
        true,
        None,
    )
    .unwrap();
    s.probe = |p, _| {
        if disk::read(p).unwrap() == b"test" {
            Ok(())
        } else {
            Err("unexpected mock manager")
        }
    };
    s
}
