"""Release-only OpenPGP transport. No imports from the candidate being signed."""
import base64
import hashlib
import io
import json
import os
from pathlib import Path
import re
import resource
import secrets
import signal
import stat
import subprocess
import sys
import tempfile
import time
import zipfile

GPG = Path("/usr/bin/gpg")
LOCAL = "2721faffe5dd60b369a9eea5d09f83d4473ee4c2e45ecb7a20eb508eb4d36888"
COSIGN = "51c91de4d1a42872db0067b48518175e8cb08f6c1d53c21bdc8cb1c552f53afe"
MAX = 60 << 20
# ZIP level zero can still add DEFLATE blocks beyond the runner's 4096-byte allowance.
MAX_UPLOAD = MAX - (64 << 10)
V, M, T = "0.1.0-alpha.1", "0.1.0-alpha.1", "x86_64-unknown-linux-gnu"
H = f"kurumi-manual-{M}-{T}"
NAMES = ["release.v1", f"kurumiup-{M}.sh", f"kurumiup-{M}-{T}",
         f"kurumi-{V}-source.tar.gz", f"kurumi-{V}-{T}.tar.gz",
         "SHA256SUMS", H, H + ".release.v1", "kurumi-launch"]
SIGNED = ("SHA256SUMS", H, H + ".release.v1", "kurumi-launch")
ROLES = "descriptor bootstrap manager source binary checksums helper helper-metadata launcher".split()
LIMITS = [512, 64, 65536, 65536, 131072, 4, 65536, 4, 65536]
PROBE = {"probe.txt": b"kurumi-encrypted-transfer-test-v1\n"}


def sha(data):
    return hashlib.sha256(data).hexdigest()


def require(ok):
    if not ok:
        raise ValueError("invalid release input")


def canonical(obj):
    return json.dumps(obj, sort_keys=True, separators=(",", ":")).encode("ascii")


def verify_tool(pin, version):
    require(sha(GPG.read_bytes()) == pin and re.fullmatch(r"2\.4\.[0-9]+", version))
    result = subprocess.run([str(GPG), "--no-options", "--version"], env={"LC_ALL":"C"},
                            capture_output=True, timeout=10, check=True)
    require(result.stdout.splitlines()[0] == f"gpg (GnuPG) {version}".encode())


def runner_pins(record):
    env = os.environ
    pin = env["RUNNER_GPG_SHA256"]
    version = env["RUNNER_GPG_VERSION"]
    package = env["RUNNER_GPG_PACKAGE"]
    require(re.fullmatch(r"[0-9][0-9a-zA-Z.+:~-]*", package)
            and re.fullmatch(r"2\.4\.[0-9]+", version)
            and re.fullmatch(r"[0-9a-f]{64}", pin)
            and (package, version, pin) == tuple(record.get("runner_gpg_" + k)
                                                for k in ("package", "version", "sha256")))
    return package, version, pin


def check_gpg_file():
    info = GPG.lstat()
    require(stat.S_ISREG(info.st_mode) and info.st_uid == 0 and not info.st_mode & 0o6022)


def check_runner():
    """Check independent Ubuntu pins before passing a key to a later step."""
    env = os.environ
    require("ONE_TIME_KEY" not in env and env["GITHUB_JOB"] == "sign"
            and env.get("RUNNER_DEBUG", "0") == "0")
    package, version, pin = runner_pins(json.loads(env["RECORD"]))
    image = env["ImageVersion"]
    require(env["ImageOS"] == "ubuntu24" and re.fullmatch(r"[0-9]+(?:\.[0-9]+)+", image))
    meta = subprocess.run(
        ["/usr/bin/dpkg-query", "-W", "-f=${Status}|${Architecture}|${Version}", "gpg"],
        env={"LC_ALL":"C"}, capture_output=True, timeout=10, check=True)
    require(meta.stdout == f"install ok installed|amd64|{package}".encode())
    check_gpg_file()
    verify_tool(pin, version)
    print("Ubuntu 24.04", image, "gpg:amd64", package, "GnuPG", version, pin)


def crypt(data, key, pin, decrypt):
    require(re.fullmatch(b"[a-f0-9]{64}", key) and len(data) <= MAX)
    require(sha(GPG.read_bytes()) == pin)
    with tempfile.TemporaryDirectory() as home:
        cmd = [str(GPG), "--no-options", "--homedir", home, "--batch", "--no-autostart",
               "--no-symkey-cache", "--pinentry-mode", "loopback", "--passphrase-fd", "0",
               "--status-fd", "2", "--max-output", str(MAX), "--output", "-"]
        if decrypt:
            cmd += ["--decrypt"]
        else:
            cmd += ["--s2k-mode", "3", "--s2k-count", "65011712", "--s2k-digest-algo", "SHA256",
                    "--cipher-algo", "AES256", "--compress-algo", "none", "--force-mdc", "--symmetric"]
        proc = subprocess.run(cmd, input=key + b"\n" + data, capture_output=True,
                              env={"LC_ALL": "C", "HOME": home}, timeout=90)
        require(proc.returncode == 0 and 0 < len(proc.stdout) <= MAX)
        if decrypt:
            status = proc.stderr.splitlines()
            for line in (b"DECRYPTION_OKAY", b"GOODMDC", b"END_DECRYPTION"):
                require(status.count(b"[GNUPG:] " + line) == 1)
            require(any(x.startswith(b"[GNUPG:] DECRYPTION_INFO 2 9") for x in status))
        return proc.stdout


def archive(files):
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, "w", allowZip64=False) as z:
        for name, data in files.items():
            info = zipfile.ZipInfo(name)
            info.create_system = 3
            info.external_attr = (stat.S_IFREG | 0o600) << 16
            z.writestr(info, data)
    return buf.getvalue()


def validate(files, record):
    require(list(files) == NAMES and type(record["expires"]) is int and time.time() < record["expires"])
    require(re.fullmatch("[0-9a-f]{40}", record["commit"]))
    rows = []
    for role, name, cap in zip(ROLES, NAMES, LIMITS, strict=True):
        data = files[name]
        require(0 < len(data) <= cap * 1024)
        rows.append([role, name, len(data), sha(data)])
    require(canonical(rows) == canonical(record["assets"]))
    launcher = files["kurumi-launch"]
    pin = f"\nlauncher_size={len(launcher)}\nlauncher_sha='{sha(launcher)}'\n".encode()
    require(files[NAMES[1]].count(pin) == 1)
    checks = "".join(f"{h}  {n}\n" for _, n, _, h in rows[:5])
    header = f"kurumi-release-v1\n{V}\n{M}\n{T}\n{record['commit']}\n"
    header += "".join(f"{size} {n}\n" for _, n, size, _ in rows[1:5])
    desc = f"kurumi-manual-release-v1\n{M}\n{T}\n{record['commit']}\n{record['expires']}\n"
    desc += f"{len(files[H])} {sha(files[H])} {H}\n"
    require(files[NAMES[0]].startswith(header.encode()) and files[NAMES[5]] == checks.encode()
            and files[NAMES[7]] == desc.encode())


def unpack(data, record, test=False):
    expected = list(PROBE) if test else NAMES
    require(0 < len(data) <= MAX and sha(data) == record["archive_sha256"])
    files = {}
    with zipfile.ZipFile(io.BytesIO(data)) as z:
        require(z.namelist() == expected)
        for i, info in enumerate(z.infolist()):
            require(info.orig_filename == expected[i] and info.compress_type == zipfile.ZIP_STORED
                    and not info.flag_bits and info.external_attr >> 16 == stat.S_IFREG | 0o600
                    and 0 < info.file_size == info.compress_size <= (128 if test else LIMITS[i]*1024))
            files[expected[i]] = z.read(info)
    require(archive(files) == data)
    if test:
        require(files == PROBE)
    else:
        validate(files, record)
    return files


def unseal(cipher, key, record, pin, test=False):
    require(record["purpose"] == ("sealed-test" if test else "qualify"))
    require(sha(key) == record["key_id"] and len(cipher) == record["cipher_size"]
            and sha(cipher) == record["cipher_sha256"])
    return unpack(crypt(cipher, key, pin, True), record, test)


def seal(files, record, test=False):
    verify_tool(LOCAL, "2.4.9")
    if test:
        require(files == PROBE)
    else:
        validate(files, record)
    key = secrets.token_hex(32).encode()
    plain = archive(files)
    cipher = crypt(plain, key, LOCAL, False)
    require(len(cipher) <= MAX_UPLOAD)
    meta = dict(record, purpose="sealed-test" if test else "qualify", key_id=sha(key),
                archive_sha256=sha(plain), cipher_size=len(cipher), cipher_sha256=sha(cipher))
    require(unseal(cipher, key, meta, LOCAL, test) == files)
    return cipher, key, meta


def blob_id(cipher):
    return hashlib.sha1(f"blob {len(cipher)}\0".encode() + cipher).hexdigest()


def export(cipher, record, key, test):
    # Verify the exact bytes again before handing anything to the owner CLI.
    require(0 < len(cipher) <= MAX_UPLOAD and record["blob"] == blob_id(cipher))
    unseal(cipher, key, record, LOCAL, test)
    return canonical({"encoding": "base64", "content": base64.b64encode(cipher).decode("ascii")})


def prepare(source, expected, dest, test=False):
    require(dest.is_absolute() and not dest.exists() and dest.parent.resolve() == dest.parent)
    if test:
        files, record = PROBE, {}
    else:
        raw = (source / "approved.json").read_bytes()
        record = json.loads(raw)
        require(sha(raw) == expected and canonical(record) == raw
                and set(record) == {"assets", "commit", "expires", "launcher"})
        # The owner's additional approval belongs to check/sign, not the producer tuple.
        assets = record["assets"]
        require(isinstance(assets, list) and len(assets) == len(NAMES)
                and canonical(record.pop("launcher")) == canonical(assets[8]))
        files = {}
        for root in (source / "a", source / "b"):
            require(root.resolve() == root and sorted(p.name for p in root.iterdir()) == sorted(NAMES))
        for name in NAMES:
            path = source / "a" / name
            require(path.resolve() == path and path.is_file() and path.stat().st_nlink == 1
                    and 0 < path.stat().st_size <= MAX - sum(map(len, files.values())))
            files[name] = path.read_bytes()
            other = source / "b" / name
            require(other.resolve() == other and other.is_file() and other.stat().st_nlink == 1
                    and other.stat().st_size == len(files[name]) and other.read_bytes() == files[name])
    cipher, key, meta = seal(files, record, test)
    dest.mkdir(mode=0o700)
    meta["blob"] = blob_id(cipher)
    for name, data in [("sealed.gpg", cipher), ("selection.json", canonical(meta))]:
        with (dest / name).open("xb") as out:
            out.write(data)
    # No persistent key. Operator keeps this process alive until delivery or abort.
    with tempfile.TemporaryDirectory(dir="/dev/shm", prefix="kurumi-") as tmp:
        path = Path(tmp) / "once"
        with path.open("xb") as out:
            os.fchmod(out.fileno(), 0o600)
            out.write(key)
        print("Private key path", path, flush=True)
        print("Selection SHA-256", sha(canonical(meta)), flush=True)
        input("Press Enter after key delivery or to discard this transfer. ")


def local_request(folder, digest, key_path, test):
    raw = (folder / "selection.json").read_bytes()
    require(sha(raw) == digest and folder.resolve() == folder)
    require(key_path.resolve() == key_path and key_path.parent.parent == Path("/dev/shm")
            and key_path.stat().st_uid == os.getuid() and stat.S_IMODE(key_path.stat().st_mode) == 0o600
            and key_path.is_file() and key_path.stat().st_nlink == 1 and not sys.stdout.isatty())
    cipher = (folder / "sealed.gpg").read_bytes()
    request = export(cipher, json.loads(raw), key_path.read_bytes(), test)
    # Consume the local upload authorization even if the downstream pipe fails.
    (folder / "request.started").touch(mode=0o600, exist_ok=False)
    sys.stdout.buffer.write(request)


def sign():
    require(os.environ.get("RUNNER_DEBUG", "0") == "0")
    key = os.environ.pop("ONE_TIME_KEY").encode("ascii")
    raw = os.environ.pop("RECORD").encode("ascii")
    r = json.loads(raw)
    require(os.environ["GITHUB_REPOSITORY_ID"] == "1505778230" and os.environ["GITHUB_ACTOR_ID"] == "283932871"
            and os.environ["GITHUB_REPOSITORY"] == "kurumilang/kurumi"
            and os.environ["GITHUB_WORKFLOW_REF"] == "kurumilang/kurumi/.github/workflows/release.yml@refs/tags/v" + V
            and os.environ["GITHUB_WORKFLOW_SHA"] == r["commit"]
            and os.environ["GITHUB_EVENT_NAME"] == "workflow_dispatch"
            and os.environ["GITHUB_REF_PROTECTED"] == "true")
    require(os.environ["GITHUB_JOB"] == r["phase"] == "sign" and os.environ["GITHUB_RUN_ATTEMPT"] == "1"
            and os.environ["GITHUB_SHA"] == r["commit"] and os.environ["GITHUB_REF"] == "refs/tags/v" + V
            and os.environ.pop("APPROVAL") == f"sign:{os.environ['GITHUB_RUN_ID']}:{sha(raw)}"
            and sha(raw) == os.environ["EXPECTED"] and canonical(r) == raw
            and time.time() < min(r["until"], r["expires"]))
    _, version, pin = runner_pins(r)
    require(sha(Path("cosign").read_bytes()) == COSIGN)
    check_gpg_file()
    verify_tool(pin, version)
    require(sha(Path(__file__).read_bytes()) == r["opener_sha256"])
    files = unseal(Path("sealed.gpg").read_bytes(), key, r, pin)
    del key
    launcher = files["kurumi-launch"]
    require(canonical(r.get("launcher")) == canonical(
        ["launcher", "kurumi-launch", len(launcher), sha(launcher)]))
    bundles = []
    with tempfile.TemporaryDirectory(dir="/dev/shm") as tmp:
        for name in SIGNED:
            require(time.time() < min(r["until"], r["expires"]))
            path = Path(tmp) / name
            path.write_bytes(files[name])
            bundle = path.with_suffix(path.suffix + ".sigstore.json")
            proc = subprocess.run(["./cosign", "sign-blob", "--yes", "--bundle", str(bundle), str(path)],
                                  stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                  stderr=subprocess.DEVNULL, timeout=120)
            require(proc.returncode == 0 and 0 < bundle.stat().st_size <= 1048576)
            data = bundle.read_bytes()
            path.unlink()
            message = json.loads(data)["messageSignature"]
            require(base64.b64decode(message["signature"], validate=True))
            digest = message["messageDigest"]
            require(digest["algorithm"] == "SHA2_256" and
                    base64.b64decode(digest["digest"], validate=True) == hashlib.sha256(files[name]).digest())
            bundles.append((name, sha(files[name]), data))
    require(time.time() < min(r["until"], r["expires"]))
    for name, digest, bundle in bundles:
        print(name, digest, sha(bundle))
        print(base64.b64encode(bundle).decode("ascii"))


if __name__ == "__main__":
    os.umask(0o077)
    resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
    for sig in (signal.SIGTERM, signal.SIGHUP):
        signal.signal(sig, lambda *_: sys.exit(1))
    try:
        if sys.argv[1:] == ["check-runner"]:
            check_runner()
        elif sys.argv[1:] == ["sign"]:
            sign()
        elif len(sys.argv) == 5 and sys.argv[1] in ("request", "test-request"):
            local_request(Path(sys.argv[2]), sys.argv[3], Path(sys.argv[4]), sys.argv[1] == "test-request")
        elif len(sys.argv) == 3 and sys.argv[1] == "sealed-test":
            prepare(None, None, Path(sys.argv[2]), True)
        else:
            _, mode, directory, expected, dest = sys.argv
            require(mode == "seal")
            prepare(Path(directory), expected, Path(dest))
    except Exception:
        sys.exit("Rejected: sealed transfer failed")
