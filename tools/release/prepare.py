"""Offline, in a private build root. Never modify the checkout or sign anything."""
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import time

V = "0.1.0-alpha.1"
M = "0.1.0-alpha.1"
TARGET = "x86_64-unknown-linux-gnu"
ISSUER = "https://token.actions.githubusercontent.com"
SIGNER = f"https://github.com/kurumilang/kurumi/.github/workflows/release.yml@refs/tags/v{V}"
CHALLENGE = b"kurumi-public-identity-probe-v1\n"
COSIGN = "51c91de4d1a42872db0067b48518175e8cb08f6c1d53c21bdc8cb1c552f53afe"
ROOT = "6494e21ea73fa7ee769f85f57d5a3e6a08725eae1e38c755fc3517c9e6bc0b66"
MANAGER = "tools/kurumiup"
WORKFLOW = ".github/workflows/release.yml"


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def git(*args):
    return subprocess.check_output(["git", *args], env={
        "PATH": "/usr/bin:/bin", "GIT_NO_REPLACE_OBJECTS": "1",
        "GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": "/dev/null",
        "GIT_NO_LAZY_FETCH": "1", "GIT_OPTIONAL_LOCKS": "0"})


def source(commit, name):
    return git("cat-file", "blob", f"{commit}:{name}")


def check_source(commit):
    require(re.fullmatch("[a-f0-9]{40}", commit) and int(commit, 16), "commit")
    require(git("rev-parse", "HEAD").decode().strip() == commit, "wrong checkout")
    require(not git("status", "--porcelain", "-uall"), "dirty checkout")
    for name in ("prepare.py", "package.py", "sealed.py", "manager.sh", "rustc", "source.list", "map-cc", "collect.py"):
        require(source(commit, "tools/release/" + name) ==
                Path(__file__).with_name(name).read_bytes(), "recipe changed")


def validate(raw, approved, commit, workflow, bundle, now):
    # approved is supplied from the independently retained owner decision, never the bundle.
    require(sha(raw) == approved, "unapproved selection")
    p = json.loads(raw)
    require(json.dumps(p, sort_keys=True, separators=(",", ":")).encode() == raw, "record encoding")
    start, expiry = p["not_before"], p["expires"]
    require(type(start) is int and type(expiry) is int and 0 < start <= now < expiry < 2**63,
            "policy window")
    require(p == dict(commit=commit, workflow_sha256=sha(workflow), signer=SIGNER, issuer=ISSUER,
                      compiler=V, manager=M, target=TARGET, probe_sha256=sha(bundle),
                      not_before=start, expires=expiry, cosign_sha256=COSIGN, root_sha256=ROOT),
            "selection mismatch")
    return start, expiry


def replace(text, old, new):
    require(text.count(old) == 1, "unexpected template")
    return text.replace(old, new)


def render(tree, commit, start, expiry):
    shell = tree / "bootstrap.sh"
    text = shell.read_text()
    for key, value in dict(issuer=ISSUER, identity=SIGNER, commit=commit, version=V,
                           not_before=start, expires=expiry).items():
        default = "''" if isinstance(value, str) else "0"
        text = replace(text, f"\n{key}={default}\n", f"\n{key}={value!r}\n")
    policy = tree / "src/policy.rs"
    rust = policy.read_text()
    for pin in (COSIGN, ROOT):
        require(pin in text and pin in rust, "trust pin drift")
    require(f"manager='{M}'" in text and f"target='{TARGET}'" in text, "bootstrap drift")
    rust = replace(rust, "const PRODUCTION: Option<Policy> = None;", f"""const PRODUCTION: Option<Policy> = Some(Policy {{
    identity: "{SIGNER}", issuer: "{ISSUER}",
    cosign_sha256: std::borrow::Cow::Borrowed(COSIGN_SHA256),
    root_sha256: std::borrow::Cow::Borrowed(SERVICE_ROOT_SHA256),
    not_before: {start}, expires: {expiry},
    version: std::borrow::Cow::Borrowed("{V}"), commit: "{commit}",
}});""")
    shell.write_text(text)
    policy.write_text(rust)


def select_helper(tree, commit, start, expiry, helper):
    require(0 < len(helper) <= 64 << 20 and helper.startswith(b"\x7fELF"), "helper")
    path = tree / "src/verify/launcher.rs"
    text = replace(path.read_text(), "const APPROVED: Option<Selection> = None;", "")
    text = replace(text, 'let s = APPROVED.ok_or("helper selection unavailable")?;', f'''let s = Selection {{
            commit: "{commit}", digest: "{sha(helper)}".to_owned(),
            start: {start}, expiry: {expiry}, size: {len(helper)},
        }};''')
    path.write_text(text)


def materialize(tree, commit, start, expiry, helper=None):
    tree.mkdir(mode=0o700)
    for n in git("ls-tree", "-r", "--name-only", commit, MANAGER).decode().splitlines():
        dest = tree / Path(n).relative_to(MANAGER)
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_bytes(source(commit, n))
    render(tree, commit, start, expiry)
    if helper is not None:
        select_helper(tree, commit, start, expiry, helper)


def fail_walk(error):
    raise error


def inventory(root, tree):
    require(tree.resolve() == tree.absolute(), "indirect source root")
    files = []
    for directory, dirs, names in os.walk(tree, onerror=fail_walk):
        if Path(directory) == tree and "target" in dirs:
            require(not (tree / "target").is_symlink(), "indirect target")
            dirs.remove("target")
        for name in dirs + names:
            require(not (Path(directory) / name).is_symlink(), "indirect source")
        for name in names:
            path = Path(directory) / name
            require(path.is_file() and path.stat().st_nlink == 1, "non-regular input")
            files.append(path)
    files.sort()
    return "".join(f"{sha(p.read_bytes())}  {p.relative_to(root)}\n" for p in files)


def prepare(commit, evidence, approved, out):
    check_source(commit)
    raw = (evidence / "selection.json").read_bytes()
    bundle = (evidence / "probe.sigstore.json").read_bytes()
    start, expiry = validate(raw, approved, commit, source(commit, WORKFLOW), bundle, time.time())
    require(0 < len(bundle) <= 1 << 20, "bundle")
    out.mkdir(mode=0o700)
    for name, digest in [("cosign", COSIGN), ("trusted_root.json", ROOT)]:
        data = (evidence / name).read_bytes()
        require(sha(data) == digest, "verifier inputs")
        (out / name).write_bytes(data)
    (out / "cosign").chmod(0o500)
    (out / "probe.sigstore.json").write_bytes(bundle)
    (out / "challenge").write_bytes(CHALLENGE)
    subprocess.run(["./cosign", "verify-blob", "--offline", "--new-bundle-format",
                    "--trusted-root", "trusted_root.json", "--bundle", "probe.sigstore.json",
                    "--certificate-identity", SIGNER, "--certificate-oidc-issuer", ISSUER,
                    "challenge"], cwd=out, check=True, timeout=30,
                   env={"HOME": str(out.resolve()), "PATH": "/usr/bin:/bin"})
    tree = out / "manager"
    materialize(tree, commit, start, expiry)
    (out / "manager.sha256").write_text(inventory(out.parent, tree))
    require(start <= time.time() < expiry, "expired")
    (out / "selection.json").write_bytes(raw)


def launcher(commit, approved, run):
    # Regenerate from C on the offline host, never copy a populated Cargo target.
    check_source(commit)
    run = Path(run)
    proof = run / "prepared"
    start, expiry = validate((proof / "selection.json").read_bytes(), approved, commit,
                             source(commit, WORKFLOW), (proof / "probe.sigstore.json").read_bytes(),
                             time.time())
    path = run / "bin/kurumi-manual"
    require(path.is_file() and not path.is_symlink() and path.stat().st_nlink == 1, "helper path")
    helper = path.read_bytes()
    tree = run / "launcher"
    materialize(tree, commit, start, expiry, helper)
    (run / "launcher.sha256").write_text(inventory(run, tree))
    (run / "helper.sha256").write_text(f"{sha(helper)}  bin/kurumi-manual\n")


def verify_bundles(commit, approved, sign_digest, evidence, payload, bundles):
    """Offline release-host check. All inputs come from independent private snapshots."""
    import sealed
    import tempfile

    check_source(commit)
    workflow = source(commit, WORKFLOW)
    probe = (evidence / "probe.sigstore.json").read_bytes()
    _, expiry = validate((evidence / "selection.json").read_bytes(), approved, commit,
                         workflow, probe, time.time())
    raw = (evidence / "sign.json").read_bytes()
    require(sha(raw) == sign_digest, "unapproved signing record")
    r = json.loads(raw)
    require(sealed.canonical(r) == raw and r["phase"] == "sign" and r["purpose"] == "qualify"
            and r["commit"] == commit and r["expires"] == expiry and r["signer"] == SIGNER
            and r["issuer"] == ISSUER and r["workflow_sha256"] == sha(workflow)
            and r["opener_sha256"] == sha(source(commit, "tools/release/sealed.py"))
            and r["probe_evidence_sha256"] == sha(probe), "signing provenance")

    def read(path, limit):
        require(path.is_file() and not path.is_symlink() and 0 < path.stat().st_size <= limit,
                "invalid input: " + path.name)
        return path.read_bytes()

    require(sorted(p.name for p in payload.iterdir()) == sorted(sealed.NAMES), "payload inventory")
    files = {n: read(payload / n, cap * 1024)
             for n, cap in zip(sealed.NAMES, sealed.LIMITS, strict=True)}
    sealed.validate(files, r)
    require(r["launcher"] == r["assets"][8], "launcher approval")
    names = [n + ".sigstore.json" for n in sealed.SIGNED]
    require(sorted(p.name for p in bundles.iterdir()) == sorted(names), "bundle inventory")
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        for name, pin in (("cosign", COSIGN), ("trusted_root.json", ROOT)):
            data = read(evidence / name, 256 << 20)
            require(sha(data) == pin, "verifier inputs")
            (root / name).write_bytes(data)
        (root / "cosign").chmod(0o500)
        for name, bundle in zip(sealed.SIGNED, names, strict=True):
            (root / name).write_bytes(files[name])
            (root / bundle).write_bytes(read(bundles / bundle, 1 << 20))
            subprocess.run(["./cosign", "verify-blob", "--offline", "--new-bundle-format",
                            "--trusted-root", "trusted_root.json", "--bundle", bundle,
                            "--certificate-identity", SIGNER, "--certificate-oidc-issuer", ISSUER,
                            name], cwd=root, check=True, timeout=30, stdin=subprocess.DEVNULL,
                           env={"HOME": tmp, "TMPDIR": tmp, "PATH": "/usr/bin:/bin"})
        require(time.time() < expiry, "expired selection")
        for name, bundle in zip(sealed.SIGNED, names, strict=True):
            print(name, sha(files[name]), sha((root / bundle).read_bytes()))


if __name__ == "__main__":
    if sys.argv[1] == "verify-bundles":
        _, _, commit, approved, sign_digest, evidence, payload, bundles = sys.argv
        verify_bundles(commit, approved, sign_digest, Path(evidence), Path(payload), Path(bundles))
    elif sys.argv[1] == "launcher":
        launcher(*sys.argv[2:])
    else:
        _, commit, evidence, approved, output = sys.argv
        prepare(commit, Path(evidence), approved, Path(output))
