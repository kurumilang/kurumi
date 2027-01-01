use super::*;
use std::os::unix::fs::{PermissionsExt, symlink};
const VERSION: &str = "0.1.0-alpha.1";
const ID: &str = "https://fixture.invalid/release";
const ISSUER: &str = "https://issuer.invalid";
const HASH: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

fn digest(path: &Path) -> String {
    let out = Command::new("/usr/bin/sha256sum")
        .arg(path)
        .output()
        .unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout[..64].to_vec()).unwrap()
}

struct Fixture {
    dir: Scratch,
    verifier: PathBuf,
    root: PathBuf,
    policy: Policy,
}

impl Fixture {
    fn new() -> Self {
        let dir = Scratch::new().unwrap();
        let verifier = dir.0.join("stub");
        let root = dir.0.join("root");
        fs::write(&root, "fixture").unwrap();
        // This subprocess validates argument wiring only. No signature is made.
        fs::write(&verifier,format!(r#"#!/bin/sh
set -eu
test "$*" = "verify-blob --offline --new-bundle-format --timeout 20s --trusted-root trusted_root.json --bundle SHA256SUMS.sigstore.json --certificate-identity {ID} --certificate-oidc-issuer {ISSUER} SHA256SUMS"
test "$(/usr/bin/cat trusted_root.json)" = fixture
test "$(/usr/bin/cat SHA256SUMS.sigstore.json)" = accept
test -s SHA256SUMS
"#)).unwrap();
        fs::set_permissions(&verifier, fs::Permissions::from_mode(0o700)).unwrap();
        let policy = Policy {
            identity: ID,
            issuer: ISSUER,
            cosign_sha256: digest(&verifier).into(),
            root_sha256: digest(&root).into(),
            not_before: 1,
            version: VERSION.into(),
            commit: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            expires: u64::MAX,
        };
        let files = release::names(VERSION);
        fs::write(dir.0.join(BUNDLE), "accept").unwrap();
        let mut r = format!(
            "kurumi-release-v1\n{VERSION}\n{}\n{}\n{}\n",
            release::MANAGER,
            release::TARGET,
            "a".repeat(40)
        );
        for file in &files[1..] {
            fs::write(dir.0.join(file), "test").unwrap();
            r.push_str(&format!("4 {file}\n"));
        }
        r.push_str(&format!(
            "source {HASH} 4 Cargo.lock\nbinary {HASH} 4 bin/kurumi\n"
        ));
        fs::write(dir.0.join("release.v1"), r).unwrap();
        let f = Self {
            dir,
            verifier,
            root,
            policy,
        };
        f.refresh();
        f
    }
    fn refresh(&self) {
        let mut data = String::new();
        for file in release::names(VERSION) {
            data.push_str(&format!("{}  {file}\n", digest(&self.dir.0.join(&file))));
        }
        fs::write(self.dir.0.join(MANIFEST), data).unwrap();
    }
    fn run(&self) -> Check<VerifiedRelease> {
        verify(
            &self.dir.0,
            VERSION,
            &self.policy,
            &self.verifier,
            &self.root,
        )
    }
}

#[test]
fn exact_bytes_are_private() {
    let f = Fixture::new();
    let verified = f.run().unwrap();
    let path = verified._snapshot.0.clone();
    let file = &release::names(VERSION)[4];
    fs::write(f.dir.0.join(file), "evil").unwrap();
    assert_eq!(fs::read(path.join(file)).unwrap(), b"test");
    drop(verified);
    assert!(!path.exists());
    assert_eq!(f.run().err(), Some("SHA-256 mismatch"));
    fs::write(f.dir.0.join(file), "tes").unwrap();
    assert_eq!(f.run().err(), Some("wrong payload size"));
}

#[test]
fn doctor_rejects_unpinned_inputs() {
    let f = Fixture::new();
    for (path, executable) in [(&f.verifier, true), (&f.root, false)] {
        assert!(
            inspect_input(path, executable)
                .unwrap_err()
                .contains("SHA-256 mismatch")
        );
    }
}

#[test]
fn reject_before_parsing() {
    let mut f = Fixture::new();
    f.policy.identity = "https://other.invalid";
    assert!(f.run().is_err());
    f.policy.identity = ID;
    f.policy.issuer = "https://wrong.invalid";
    assert!(f.run().is_err());
    f.policy.issuer = ISSUER;
    fs::write(f.dir.0.join(BUNDLE), "deny").unwrap();
    fs::write(f.dir.0.join(MANIFEST), "invalid").unwrap();
    assert_eq!(
        f.run().err(),
        Some("Cosign rejected manifest or verification failed")
    );
    fs::write(&f.root, "substituted").unwrap();
    assert_eq!(f.run().err(), Some("SHA-256 mismatch"));
    fs::write(&f.verifier, "tampered").unwrap();
    assert_eq!(f.run().err(), Some("SHA-256 mismatch"));
    fs::remove_file(&f.verifier).unwrap();
    assert!(f.run().is_err());
    f.policy.expires = 42;
    assert!(f.policy.check(42).is_err());
}

#[test]
fn selected_release_required_for_install_and_reactivation() {
    let mut f = Fixture::new();
    let now = policy::now().unwrap();
    f.policy.not_before = now + 3600;
    assert!(f.run().is_err());
    assert!(f.policy.check(now + 3600).is_ok());
    f.policy.not_before = 1;
    f.policy.version = "0.1.0-alpha.2".into();
    assert!(f.run().is_err());
    f.policy.version = VERSION.into();
    let path = f.dir.0.join("release.v1");
    let metadata = fs::read_to_string(&path).unwrap();
    fs::write(path, metadata.replace(f.policy.commit, &"b".repeat(40))).unwrap();
    f.refresh();
    let reason = Some("release version or commit differs from approved selection");
    assert_eq!(f.run().err(), reason);
    assert_eq!(
        receipt(&f.dir.0, VERSION, Some((&f.policy, &f.verifier, &f.root))).err(),
        reason
    );
}

#[test]
fn reject_manifest_variants() {
    let files = release::names(VERSION);
    let valid = files
        .iter()
        .map(|n| format!("{HASH}  {n}\n"))
        .collect::<String>();
    assert!(release::manifest(valid.as_bytes(), &files).is_some());
    for bad in [
        valid.replace(&files[4], &files[1]),
        valid.replace("release.v1", "../release.v1"),
        valid.replace("  ", " "),
        valid.replace(HASH, &HASH.to_uppercase()),
        valid.trim_end().into(),
        format!("{valid}{valid}"),
        valid.replace('\n', "\r\n"),
        valid.replace(VERSION, "1.0.0"),
    ] {
        assert!(release::manifest(bad.as_bytes(), &files).is_none());
    }
}

#[test]
fn metadata_and_limits() {
    let f = Fixture::new();
    let path = f.dir.0.join("release.v1");
    let r = fs::read_to_string(&path).unwrap();
    let files = release::names(VERSION);
    for bad in [
        r.replacen(VERSION, "1.0.0", 1),
        r.replacen(
            &format!("\n{VERSION}\n{}\n", release::MANAGER),
            &format!("\n{VERSION}\n0.1.0\n"),
            1,
        ),
        r.replace("release-v1", "release-v2"),
        r.replace("bin/kurumi", "../kurumi"),
        r.replace("4 Cargo", "0 Cargo"),
        r.replace("4 Cargo", "04 Cargo"),
        r.replace("4 Cargo", "9999999999 Cargo"),
        format!("{r}binary {HASH} 4 bin\n"),
        format!("{r}binary {HASH} 4 bin/kurumi\n"),
    ] {
        assert!(release::record(bad.as_bytes(), VERSION, &files).is_none());
    }
    fs::write(&path, r.replace(release::TARGET, "other")).unwrap();
    assert_eq!(f.run().err(), Some("SHA-256 mismatch"));
    f.refresh();
    assert_eq!(f.run().err(), Some("invalid release metadata"));
    fs::write(f.dir.0.join(MANIFEST), [1; 4097]).unwrap();
    assert_eq!(f.run().err(), Some("empty or oversized release input"));
}

#[test]
fn reject_links_and_missing_files() {
    let f = Fixture::new();
    let file = f.dir.0.join(&release::names(VERSION)[3]);
    fs::remove_file(&file).unwrap();
    assert!(f.run().is_err());
    symlink(f.dir.0.join(&release::names(VERSION)[4]), file).unwrap();
    assert_eq!(
        f.run().err(),
        Some("Release input symlink rejected. Use a private regular file.")
    );
}

fn bootstrap(f: &Fixture, script: &str) -> std::process::Output {
    Command::new("/bin/sh")
        .arg(script)
        .current_dir(&f.dir.0)
        .env_clear()
        .env("HOME", &f.dir.0)
        .output()
        .unwrap()
}

#[test]
fn bootstrap_gate() {
    let f = Fixture::new();
    let names = release::names(VERSION);
    let home = &f.dir.0;
    let template = include_str!("../../bootstrap.sh");
    fs::write(home.join(&names[1]), template).unwrap();
    let denied = bootstrap(&f, &names[1]);
    assert_eq!(denied.status.code(), Some(4));
    assert!(String::from_utf8_lossy(&denied.stderr).contains("production trust disabled"));
    // Substitute only in an isolated test copy. The shipped script has no overrides.
    let instance = template
        .replace("identity=''", &format!("identity='{ID}'"))
        .replace("issuer=''", &format!("issuer='{ISSUER}'"))
        .replace("https://github.com/kurumilang/kurumi/.github/workflows/release.yml@refs/tags/v$version", ID)
        .replace("https://token.actions.githubusercontent.com", ISSUER)
        .replace("not_before=0", "not_before=1")
        .replace("expires=0", "expires=4102444800")
        .replace("version=''", &format!("version='{VERSION}'"))
        .replace("commit=''", &format!("commit='{}'", "a".repeat(40)))
        .replace(
            &format!("cosign_sha='{}'", policy::COSIGN_SHA256),
            &format!("cosign_sha='{}'", f.policy.cosign_sha256),
        )
        .replace(
            &format!("root_sha='{}'", policy::SERVICE_ROOT_SHA256),
            &format!("root_sha='{}'", f.policy.root_sha256),
        )
        .replace("/usr/bin/cosign", f.verifier.to_str().unwrap())
        .replace("/etc/kurumiup/trusted_root.json", f.root.to_str().unwrap());
    for invalid in [
        instance.replace("not_before=1", "not_before=4102444799"),
        instance.replace(
            "identity='https://fixture.invalid/release'",
            "identity='https://other.invalid'",
        ),
        instance.replace(
            "issuer='https://issuer.invalid'",
            "issuer='https://other.invalid'",
        ),
        instance.replace(
            &format!("root_sha='{}'", f.policy.root_sha256),
            "root_sha='abc'",
        ),
    ] {
        fs::write(home.join(&names[1]), invalid).unwrap();
        let rejected = bootstrap(&f, &names[1]);
        assert_eq!(rejected.status.code(), Some(4));
        assert!(String::from_utf8_lossy(&rejected.stderr).contains("policy rejected"));
    }
    let manager = format!(
        "#!/bin/sh\ncase \"$*\" in '--bootstrap {VERSION} --from .') ;; '--no-color --quiet --bootstrap {VERSION} --from .') test \"$XDG_DATA_HOME\" = \"$HOME/data space\" || exit 8 ;; *) exit 9 ;; esac\necho verified-handoff\nexit 3\n"
    );
    fs::write(home.join(&names[1]), &instance).unwrap();
    fs::write(home.join(&names[2]), &manager).unwrap();
    let meta = home.join("release.v1");
    let header = fs::read_to_string(&meta)
        .unwrap()
        .replace(
            &format!("4 {}", names[1]),
            &format!("{} {}", instance.len(), names[1]),
        )
        .replace(
            &format!("4 {}", names[2]),
            &format!("{} {}", manager.len(), names[2]),
        );
    fs::write(&meta, &header).unwrap();
    f.refresh();
    let launch = bootstrap(&f, &names[1]);
    assert_eq!(launch.status.code(), Some(3), "{:?}", launch);
    assert_eq!(launch.stdout, b"verified-handoff\n");
    let quiet = Command::new("/bin/sh")
        .arg(&names[1])
        .arg("--quiet")
        .current_dir(home)
        .env_clear()
        .env("HOME", home)
        .env("XDG_DATA_HOME", home.join("data space"))
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    assert_eq!(quiet.status.code(), Some(3));
    assert!(quiet.stderr.is_empty());
    assert_eq!(quiet.stdout, b"verified-handoff\n");
    for (path, missing, link) in [
        (&f.verifier, "Cosign missing", "Cosign symlink"),
        (&f.root, "Trust root missing", "Trust root symlink"),
    ] {
        let saved = path.with_extension("saved");
        fs::rename(path, &saved).unwrap();
        for reason in [missing, link] {
            if reason == link {
                symlink(&saved, path).unwrap();
            }
            assert!(f.run().err().unwrap().contains(reason));
            let o = bootstrap(&f, &names[1]);
            assert_eq!(o.status.code(), Some(4));
            assert!(
                o.stdout.is_empty() && String::from_utf8_lossy(&o.stderr).contains(reason),
                "{o:?}"
            );
        }
        fs::remove_file(path).unwrap();
        fs::rename(saved, path).unwrap();
    }
    fs::write(&meta, header.replace(release::TARGET, "wrong")).unwrap();
    f.refresh();
    for reason in [
        "metadata mismatch",
        "payload mismatch",
        "authentication failed",
    ] {
        let denied = bootstrap(&f, &names[1]);
        assert_eq!(denied.status.code(), Some(4));
        assert!(denied.stdout.is_empty());
        assert!(
            String::from_utf8_lossy(&denied.stderr).contains(reason),
            "{denied:?}"
        );
        if reason == "metadata mismatch" {
            fs::write(home.join(&names[4]), "evil").unwrap();
        } else {
            fs::write(home.join(BUNDLE), "deny").unwrap();
        }
    }
}

mod store;

#[test]
fn manager_bootstrap_owns_only_its_link() {
    let d = Scratch::new().unwrap();
    let public = Scratch::new().unwrap();
    let compiler = public.0.join("kurumi");
    fs::write(&compiler, "leave intact").unwrap();
    let link = public.0.join("kurumiup");
    let s = crate::store::lifecycle::manager_fixture(&d.0, &public.0);
    let f = Fixture::new();
    let package = f.run().unwrap();
    let source = || File::open(f.dir.0.join(&release::names(VERSION)[2])).unwrap();
    fs::write(&link, "existing").unwrap();
    assert!(s.bootstrap(&package, source()).is_err());
    assert_eq!(fs::read(&link).unwrap(), b"existing");
    fs::remove_file(&link).unwrap();
    let other = f.dir.0.join("other");
    fs::write(&other, "evil").unwrap();
    assert!(s.bootstrap(&package, File::open(other).unwrap()).is_err());
    assert!(!link.exists());
    s.bootstrap(&package, source()).unwrap();
    s.bootstrap(&package, source()).unwrap();
    assert_eq!(fs::read(&link).unwrap(), b"test");
    s.change("uninstall", release::MANAGER, None).unwrap();
    assert!(link.symlink_metadata().is_err());
    assert_eq!(fs::read(compiler).unwrap(), b"leave intact");
}

// Exercise the offline manifest boundary with a real ephemeral signature.
// This adapter is test-only and does not model Sigstore certificate or log checks.
fn sign_fixture(mut f: Fixture) -> Fixture {
    let run = |args: &[&str]| {
        assert!(
            Command::new("/usr/bin/openssl")
                .current_dir(&f.dir.0)
                .env_clear()
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    };
    run(&["genpkey", "-algorithm", "ED25519", "-out", "ephemeral"]);
    run(&["pkey", "-in", "ephemeral", "-pubout", "-out", "root"]);
    run(&[
        "pkeyutl",
        "-sign",
        "-rawin",
        "-inkey",
        "ephemeral",
        "-in",
        MANIFEST,
        "-out",
        BUNDLE,
    ]);
    fs::remove_file(f.dir.0.join("ephemeral")).unwrap();
    fs::write(&f.verifier, r#"#!/bin/sh
exec /usr/bin/openssl pkeyutl -verify -rawin -pubin -inkey trusted_root.json -in SHA256SUMS -sigfile SHA256SUMS.sigstore.json
"#).unwrap();
    f.policy.cosign_sha256 = digest(&f.verifier).into();
    f.policy.root_sha256 = digest(&f.root).into();
    f
}

#[test]
fn offline_signed_manifest_and_policy() {
    let mut f = sign_fixture(Fixture::new());
    f.run().unwrap();
    let binary = f.dir.0.join(&release::names(VERSION)[4]);
    fs::write(&binary, "evil").unwrap();
    assert!(f.run().is_err());
    fs::write(binary, "test").unwrap();
    let signature = f.dir.0.join(BUNDLE);
    let mut bytes = fs::read(&signature).unwrap();
    bytes[0] ^= 1;
    fs::write(&signature, &bytes).unwrap();
    assert_eq!(
        f.run().err(),
        Some("Cosign rejected manifest or verification failed")
    );
    bytes[0] ^= 1;
    fs::write(signature, bytes).unwrap();
    f.run().unwrap();
    f.policy.expires = policy::now().unwrap();
    assert_eq!(f.run().err(), Some("invalid or expired verifier policy"));
}
