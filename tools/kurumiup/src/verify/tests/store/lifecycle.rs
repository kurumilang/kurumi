use super::*;
use crate::release::Member;
use crate::store::lifecycle::{FAULT, Store};
use std::os::unix::fs::DirBuilderExt;
// Test-only allowlist. The mock checks identity and manifest binding, not cryptography.
const A: &str = "0.1.0-fixture.1";
const B: &str = "0.1.0-fixture.2";

fn selected(v: &str) -> Check<Fixture> {
    let (identity, commit) = match v {
        A => (
            "https://fixture.invalid/one",
            "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
        ),
        B => (
            "https://fixture.invalid/two",
            "cccccccccccccccccccccccccccccccccccccccc",
        ),
        _ => return Err("unapproved fixture"),
    };
    let mut f = Fixture::new();
    f.policy.version = v.to_owned().into();
    f.policy.commit = commit;
    f.policy.identity = identity;
    let stub = fs::read_to_string(&f.verifier)
        .unwrap()
        .replace(ID, identity)
        .replace(
            "= accept",
            &format!(r#"= "{identity} $(/usr/bin/sha256sum < SHA256SUMS)""#),
        );
    fs::write(&f.verifier, stub).unwrap();
    f.policy.cosign_sha256 = digest(&f.verifier).into();
    Ok(f)
}

fn fixture_package(v: &str) -> Fixture {
    let f = selected(v).unwrap();
    let (raw, list) = sample_for(v);
    let data = gzip(&raw);
    let names = release::names(v);
    fs::write(f.dir.0.join(&names[4]), &data).unwrap();
    fs::write(f.dir.0.join(&names[3]), "test").unwrap();
    let path = f.dir.0.join(&names[0]);
    // V and M may coincide. Change only the compiler header and filenames.
    let old = release::names(VERSION);
    let r = fs::read_to_string(&path)
        .unwrap()
        .replacen(VERSION, v, 1)
        .replace(&"a".repeat(40), f.policy.commit)
        .replace(&old[3], &names[3])
        .replace(&old[4], &names[4]);
    let before = r.split_once("binary ").unwrap().0;
    let r = before.replace(
        &format!("4 {}", names[4]),
        &format!("{} {}", data.len(), names[4]),
    );
    fs::write(path, r + &list).unwrap();
    let mut manifest = String::new();
    for n in names {
        manifest.push_str(&format!("{}  {n}\n", digest(&f.dir.0.join(&n))))
    }
    fs::write(f.dir.0.join(MANIFEST), manifest).unwrap();
    fs::write(
        f.dir.0.join(BUNDLE),
        format!(
            "{} {}  -",
            f.policy.identity,
            digest(&f.dir.0.join(MANIFEST))
        ),
    )
    .unwrap();
    f
}

fn package(v: &str) -> VerifiedRelease {
    let f = fixture_package(v);
    verify(&f.dir.0, v, &f.policy, &f.verifier, &f.root).unwrap()
}

fn auth(path: &Path, v: &str) -> Check<Vec<Member>> {
    let f = selected(v)?;
    receipt(path, v, Some((&f.policy, &f.verifier, &f.root)))
}
fn probe(p: &Path, _: &str) -> Check<()> {
    if fs::read(p).unwrap() == b"data" {
        Ok(())
    } else {
        Err("wrong sample")
    }
}
fn open(path: &Path) -> Check<Store> {
    let bin = path.join("public");
    if !bin.exists() {
        fs::DirBuilder::new().mode(0o700).create(&bin).unwrap();
    }
    Store::open(
        path.into(),
        bin.clone(),
        File::open(path).unwrap(),
        File::open(bin).unwrap(),
        true,
        auth,
        probe,
    )
}
fn install(s: &Store, v: &str) {
    s.change("install", v, Some(package(v))).unwrap()
}
fn active(path: &Path, v: &str) {
    assert_eq!(
        fs::read_link(path.join("current")).unwrap(),
        Path::new("toolchains").join(v).join(TARGET)
    );
    assert_eq!(fs::read(path.join("public/kurumi")).unwrap(), b"data");
}
fn init() -> Scratch {
    let d = Scratch::new().unwrap();
    install(&open(&d.0).unwrap(), A);
    d
}

#[test]
fn version_lifecycle() {
    let d = init();
    let s = open(&d.0).unwrap();
    assert!(open(&d.0).is_err());
    install(&s, A);
    assert!(s.change("update", A, Some(package(A))).is_err());
    install(&s, B);
    active(&d.0, A);
    assert_eq!(s.read("list").unwrap().lines().count(), 2);
    assert!(s.read("current").unwrap().contains(A));
    s.change("default", B, None).unwrap();
    active(&d.0, B);
    assert!(s.change("uninstall", B, None).is_err());
    assert!(s.change("default", A, None).is_err());
    s.change("rollback", A, None).unwrap();
    active(&d.0, A);
    s.change("update", B, Some(package(B))).unwrap();
    active(&d.0, B);
    s.change("uninstall", A, None).unwrap();
    s.change("uninstall", B, None).unwrap();
    assert!(s.read("list").unwrap().is_empty());
    assert!(d.0.join("public/kurumi").symlink_metadata().is_err());
    assert!(s.change("install", A, Some(package(A))).is_err());
}

#[test]
fn preserve_foreign_and_tampered() {
    let d = Scratch::new().unwrap();
    let s = open(&d.0).unwrap();
    let link = d.0.join("public/kurumi");
    fs::write(&link, "mine").unwrap();
    assert!(s.change("install", A, Some(package(A))).is_err());
    assert_eq!(fs::read(&link).unwrap(), b"mine");
    fs::remove_file(link).unwrap();
    install(&s, A);
    s.change("update", B, Some(package(B))).unwrap();
    let p = d.0.join("toolchains").join(A).join(TARGET);
    let foreign = p.join("mine");
    fs::write(&foreign, "user").unwrap();
    assert!(s.change("uninstall", A, None).is_err());
    assert_eq!(fs::read(&foreign).unwrap(), b"user");
    fs::remove_file(foreign).unwrap();
    let receipt = d.0.join("receipts").join(A).join(BUNDLE);
    fs::remove_file(&receipt).unwrap();
    fs::write(&receipt, "deny").unwrap();
    fs::set_permissions(&receipt, fs::Permissions::from_mode(0o400)).unwrap();
    assert!(s.change("rollback", A, None).is_err());
    let elf = p.join("bin/kurumi");
    fs::remove_file(&elf).unwrap();
    fs::write(&elf, "evil").unwrap();
    fs::set_permissions(&elf, fs::Permissions::from_mode(0o500)).unwrap();
    assert!(s.read("doctor").is_err());
    assert!(s.change("uninstall", A, None).is_err());
    active(&d.0, B);
}

#[test]
fn crash_worker() {
    let Some(work) = std::env::var_os("KURUMIUP_TEST_CRASH_DIR") else {
        return;
    };
    let dir = PathBuf::from(work);
    assert!(
        dir.starts_with("/tmp")
            && dir
                .file_name()
                .unwrap()
                .as_encoded_bytes()
                .starts_with(b"kurumiup-")
    );
    let action = std::env::var("KURUMIUP_TEST_CRASH_OPERATION").unwrap();
    let label = std::env::var("KURUMIUP_TEST_CRASH_POINT").unwrap();
    let s = open(&dir).unwrap();
    FAULT.with(|f| f.set(Some((label.leak(), "kill"))));
    match action.as_str() {
        "remove" => s.change("uninstall", A, None).unwrap(),
        "initial" => install(&s, A),
        "switch" => s.change("default", B, None).unwrap(),
        _ => panic!("unknown test operation"),
    }
    panic!("fault site not reached")
}
fn interrupt(d: &Scratch, op: &str, point: &str) {
    use std::io::{BufRead, BufReader};
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "verify::tests::store::lifecycle::crash_worker",
            "--nocapture",
        ])
        .env_clear()
        .env("KURUMIUP_TEST_CRASH_DIR", &d.0)
        .env("KURUMIUP_TEST_CRASH_OPERATION", op)
        .env("KURUMIUP_TEST_CRASH_POINT", point)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    assert!(
        lines.any(|l| l.unwrap().contains("READY-FOR-KILL")),
        "{op}/{point}"
    );
    assert!(open(&d.0).is_err());
    child.kill().unwrap();
    assert!(!child.wait().unwrap().success());
    eprintln!("killed {op}/{point}");
}
#[test]
fn kill_switch() {
    let d = init();
    install(&open(&d.0).unwrap(), B);
    for label in [
        "journal",
        "prepared",
        "switched",
        "public",
        "before-commit",
        "committed",
    ] {
        interrupt(&d, "switch", label);
        let s = open(&d.0).unwrap();
        active(&d.0, if label == "committed" { B } else { A });
        s.read("current").unwrap();
    }
}
#[test]
fn kill_first_and_last() {
    let d = Scratch::new().unwrap();
    for label in [
        "building-sync",
        "receipt",
        "stage-open",
        "extract",
        "extracted",
        "stored",
        "anchor",
        "public",
    ] {
        interrupt(&d, "initial", label);
        let s = open(&d.0).unwrap();
        assert!(s.read("current").is_err());
        assert!(!d.0.join("public/kurumi").is_symlink());
    }
    install(&open(&d.0).unwrap(), A);
    for label in ["detach", "quarantine", "committed"] {
        interrupt(&d, "remove", label);
        let s = open(&d.0).unwrap();
        if label == "committed" {
            assert!(s.read("list").unwrap().is_empty())
        } else {
            active(&d.0, A)
        }
    }
}
#[test]
fn injected_errors() {
    let d = init();
    let s = open(&d.0).unwrap();
    install(&s, B);
    for label in ["journal", "prepared", "switched", "before-commit"] {
        FAULT.with(|f| f.set(Some((label, "space"))));
        assert_eq!(s.change("default", B, None), Err("simulated ENOSPC"));
        active(&d.0, A);
    }
    FAULT.with(|f| f.set(Some(("public", "permission"))));
    assert_eq!(s.change("default", B, None), Err("simulated EACCES"));
    active(&d.0, A);
    FAULT.with(|f| f.set(None));
    s.read("doctor").unwrap();
}

#[test]
fn real_permission_denial_and_foreign_link() {
    let d = init();
    let s = open(&d.0).unwrap();
    install(&s, B);
    let public = d.0.join("public");
    fs::set_permissions(&public, fs::Permissions::from_mode(0o500)).unwrap();
    s.change("uninstall", B, None).unwrap();
    assert!(s.change("uninstall", A, None).is_err());
    active(&d.0, A);
    fs::set_permissions(&public, fs::Permissions::from_mode(0o700)).unwrap();
    let foreign = public.join("kurumi");
    fs::remove_file(&foreign).unwrap();
    symlink("/foreign", &foreign).unwrap();
    assert!(s.change("uninstall", A, None).is_err());
    assert_eq!(fs::read_link(foreign).unwrap(), Path::new("/foreign"));
}

#[test]
fn changed_receipt_or_file_prevents_rollback() {
    let d = init();
    let s = open(&d.0).unwrap();
    s.change("update", B, Some(package(B))).unwrap();
    let path =
        d.0.join("toolchains")
            .join(A)
            .join(TARGET)
            .join("bin/kurumi");
    fs::remove_file(&path).unwrap();
    fs::write(&path, "fake").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o500)).unwrap();
    assert_eq!(s.change("rollback", A, None), Err("SHA-256 mismatch"));
    active(&d.0, B);
}

#[test]
fn public_probe_failure_and_shared_launcher_lock() {
    let d = init();
    let public = d.0.join("public");
    let other = Scratch::new().unwrap();
    let s = Store::open(
        d.0.clone(),
        public.clone(),
        File::open(&d.0).unwrap(),
        File::open(&public).unwrap(),
        true,
        auth,
        |p, v| {
            if p.file_name() == Some(std::ffi::OsStr::new("kurumi"))
                && p.parent().unwrap().ends_with("public")
            {
                Err("public probe refused")
            } else {
                probe(p, v)
            }
        },
    )
    .unwrap();
    assert!(
        Store::open(
            other.0.clone(),
            public.clone(),
            File::open(&other.0).unwrap(),
            File::open(&public).unwrap(),
            true,
            auth,
            probe
        )
        .is_err()
    );
    assert_eq!(
        s.change("update", B, Some(package(B))),
        Err("public probe refused")
    );
    active(&d.0, A);
    assert!(s.read("doctor").unwrap().contains(B));
}

#[test]
fn e6_early_stage_failure() {
    for label in [
        "building-sync",
        "receipts",
        "toolchains",
        "stage-open",
        "receipt",
        "extract",
    ] {
        let d = init();
        let s = open(&d.0).unwrap();
        FAULT.with(|f| f.set(Some((label, "space"))));
        let result = s.change("update", B, Some(package(B)));
        FAULT.with(|f| f.set(None));
        assert_eq!(result, Err("simulated ENOSPC"), "{label}");
        assert_eq!(
            d.0.join("building").symlink_metadata().unwrap_err().kind(),
            std::io::ErrorKind::NotFound
        );
        for dir in ["receipts", "toolchains"] {
            assert!(fs::read_dir(d.0.join(dir)).unwrap().all(|e| {
                !e.unwrap()
                    .file_name()
                    .to_string_lossy()
                    .starts_with(".stage-")
            }));
        }
        active(&d.0, A);
        assert!(s.read("current").unwrap().contains(A));
        drop(s);
        let s = open(&d.0).unwrap();
        s.change("update", B, Some(package(B))).unwrap();
        active(&d.0, B);
    }
}

#[test]
fn rollback_requires_a_preinstalled_trusted_pair() {
    let d = init();
    let s = open(&d.0).unwrap();
    s.change("update", B, Some(package(B))).unwrap();
    assert!(selected(VERSION).is_err());
    assert!(selected("0.0.1").is_err());
    assert!(s.change("rollback", A, Some(package(A))).is_err());
    assert!(s.change("rollback", "0.0.1", None).is_err());
    let path = d.0.join("receipts").join(A);
    let mut old = selected(A).unwrap();
    old.policy.commit = selected(B).unwrap().policy.commit;
    assert!(receipt(&path, A, Some((&old.policy, &old.verifier, &old.root))).is_err());
    old.policy.commit = selected(A).unwrap().policy.commit;
    old.policy.expires = 1;
    assert!(receipt(&path, A, Some((&old.policy, &old.verifier, &old.root))).is_err());
    let bundle = path.join(BUNDLE);
    let original = fs::read(&bundle).unwrap();
    fs::remove_file(&bundle).unwrap();
    assert!(s.change("rollback", A, None).is_err());
    fs::write(
        &bundle,
        fs::read(d.0.join("receipts").join(B).join(BUNDLE)).unwrap(),
    )
    .unwrap();
    fs::set_permissions(&bundle, fs::Permissions::from_mode(0o400)).unwrap();
    assert!(s.change("rollback", A, None).is_err());
    active(&d.0, B);
    fs::remove_file(&bundle).unwrap();
    fs::write(&bundle, original).unwrap();
    fs::set_permissions(&bundle, fs::Permissions::from_mode(0o400)).unwrap();
    s.change("rollback", A, None).unwrap();
    active(&d.0, A);
}

#[test]
fn unauthorized_or_unsigned_older_package_is_never_admitted() {
    let old = fixture_package(A);
    let current = selected(B).unwrap();
    let check = |v, p: &Fixture| verify(&old.dir.0, v, &p.policy, &p.verifier, &p.root);
    assert!(check(A, &current).is_err());
    assert!(check("0.0.1", &old).is_err());
    fs::remove_file(old.dir.0.join(BUNDLE)).unwrap();
    assert!(check(A, &old).is_err());
}

#[test]
fn offline_signed_lifecycle() {
    // Keep both public keys alive for the store's receipt callback on this test thread.
    thread_local! {
        static SIGNED: [Fixture; 2] = [A, B].map(|v| sign_fixture(fixture_package(v)));
    }
    fn signed_auth(path: &Path, v: &str) -> Check<Vec<Member>> {
        SIGNED.with(|pair| {
            let f = pair
                .iter()
                .find(|f| f.policy.version == v)
                .ok_or("unknown fixture")?;
            receipt(path, v, Some((&f.policy, &f.verifier, &f.root)))
        })
    }
    fn signed_package(index: usize) -> VerifiedRelease {
        SIGNED.with(|pair| {
            let f = &pair[index];
            verify(&f.dir.0, &f.policy.version, &f.policy, &f.verifier, &f.root).unwrap()
        })
    }
    let d = Scratch::new().unwrap();
    let bin = d.0.join("public");
    fs::DirBuilder::new().mode(0o700).create(&bin).unwrap();
    let s = Store::open(
        d.0.clone(),
        bin.clone(),
        File::open(&d.0).unwrap(),
        File::open(bin).unwrap(),
        true,
        signed_auth,
        probe,
    )
    .unwrap();
    s.change("install", A, Some(signed_package(0))).unwrap();
    active(&d.0, A);
    s.change("update", B, Some(signed_package(1))).unwrap();
    active(&d.0, B);
    assert!(s.change("update", A, Some(signed_package(0))).is_err());
    active(&d.0, B);
    s.change("rollback", A, None).unwrap();
    active(&d.0, A);
    s.change("uninstall", B, None).unwrap();
    s.change("uninstall", A, None).unwrap();
    assert!(!d.0.join("public/kurumi").exists());
    assert!(s.read("list").unwrap().is_empty());
}
