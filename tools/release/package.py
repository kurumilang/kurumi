"""Package two private, independently built roots. No compilation or signing."""
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import time

from collect import collect
from prepare import (V, M, TARGET, MANAGER, WORKFLOW, check_source, git, require,
                     sha, source, validate, materialize, select_helper, inventory)

ROLES = ("kurumi", "kurumiup", "kurumi-manual", "kurumi-launch")
H = f"kurumi-manual-{M}-{TARGET}"


def jammy_prefix(image, scratch):
    # The orchestration host has different tar/gzip versions. Never use those for pair().
    for tool, digest in (
        ("tar", "4ae43159f582756bfee65b6aca1c57ebdce51e49a72382d5402e18186a613dbe"),
        ("gzip", "cc789a57a20d5d48bc5eecb914dff03ccfa1f35962112093a85fb67d29812d5b"),
    ):
        binary = image / "usr/bin" / tool
        require(not binary.is_symlink() and sha(binary.read_bytes()) == digest, "archive tool drift")
    return ["unshare", "-Urn", "bwrap", "--unshare-user", "--uid", "10001", "--gid", "10001",
            "--die-with-parent", "--unshare-pid", "--new-session", "--ro-bind", str(image / "usr"),
            "/usr", "--symlink", "usr/bin", "/bin", "--symlink", "usr/lib", "/lib",
            "--symlink", "usr/lib64", "/lib64", "--dev", "/dev", "--bind", scratch, "/stage",
            "--chdir", "/stage", "--cap-drop", "ALL", "--"]


def archive(kind, root, members, epoch, image):
    rows = []
    env = dict(PATH="/usr/bin:/bin", LC_ALL="C", TZ="UTC")
    with tempfile.TemporaryDirectory() as tmp:
        for name, data in sorted(members.items()):
            require(re.fullmatch(r"[A-Za-z0-9_-][A-Za-z0-9_.-]*(/[A-Za-z0-9_-][A-Za-z0-9_.-]*)*", name)
                    and len(root + "/" + name) <= 100 and 0 < len(data) <= 128 << 20, "archive member")
            path = Path(tmp) / root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
            path.chmod(0o755 if name == "bin/kurumi" else 0o644)
            rows.append(f"{kind} {sha(data)} {len(data)} {name}\n")
        prefix = jammy_prefix(image, tmp) if image is not None else []
        subprocess.run(prefix + ["tar", "--format=ustar", "--sort=name", "--numeric-owner",
                        "--owner=0", "--group=0", f"--mtime=@{epoch}", "--mode=a=rX,u+w",
                        "-cf", "payload.tar", "--", root], check=True, cwd=tmp, env=env)
        blob = subprocess.check_output(prefix + ["gzip", "-n", "-9", "-c", "payload.tar"], cwd=tmp, env=env)
    return blob, "".join(rows)


def package(commit, epoch, expiry, files, bootstrap, inventories, image=None):
    # Both Jammy roots bind their own final launcher before hashing the bootstrap.
    launcher = files["kurumi-launch"]
    pin = b"\nlauncher_size=0\nlauncher_sha=''\n"
    require(bootstrap.count(pin) == 1 and 0 < len(launcher) <= 64 << 20, "launcher binding")
    bootstrap = bootstrap.replace(pin, f"\nlauncher_size={len(launcher)}\nlauncher_sha='{sha(launcher)}'\n".encode())
    assets = {f"kurumiup-{M}.sh": bootstrap, f"kurumiup-{M}-{TARGET}": files["kurumiup"]}
    rows = ""
    require(sum(map(len, inventories.values())) <= 2048 and
            sum(len(b) for x in inventories.values() for b in x.values()) <= 256 << 20, "size")
    for kind, suffix in (("source", "source"), ("binary", TARGET)):
        name = f"kurumi-{V}-{suffix}"
        assets[name + ".tar.gz"], lines = archive(kind, name, inventories[kind], epoch, image)
        rows += lines
    header = f"kurumi-release-v1\n{V}\n{M}\n{TARGET}\n{commit}\n"
    header += "".join(f"{len(b)} {n}\n" for n, b in assets.items())
    assets = {"release.v1": (header + rows).encode(), **assets}
    for data, cap in zip(assets.values(), [512, 64, 65536, 65536, 131072], strict=True):
        require(0 < len(data) <= cap * 1024, "payload limits")
    assets["SHA256SUMS"] = "".join(f"{sha(b)}  {n}\n" for n, b in assets.items()).encode()
    assets[H] = helper = files["kurumi-manual"]
    assets[H + ".release.v1"] = (f"kurumi-manual-release-v1\n{M}\n{TARGET}\n{commit}\n"
                                  f"{expiry}\n{len(helper)} {sha(helper)} {H}\n").encode()
    assets["kurumi-launch"] = files["kurumi-launch"]
    return assets


def build_set(run, commit, epoch, approved, image):
    proof = run / "prepared"
    start, expiry = validate((proof / "selection.json").read_bytes(), approved, commit,
                             source(commit, WORKFLOW), (proof / "probe.sigstore.json").read_bytes(),
                             time.time())
    with tempfile.TemporaryDirectory() as tmp:
        tree = Path(tmp)
        tree = tree / "expected"
        materialize(tree, commit, start, expiry)
        bootstrap = (tree / "bootstrap.sh").read_bytes()
        for stage in (proof / "manager", run / "launcher"):
            if stage == run / "launcher":
                select_helper(tree, commit, start, expiry, (run / "bin/kurumi-manual").read_bytes())
            require(inventory(tree, tree) == inventory(stage, stage), "manager source drift")
    spec = run / "roles.tsv"
    for line in spec.read_text().splitlines():
        role, _, staged = line.split("\t")
        require(role in ROLES and Path(staged) == run / "bin" / role, "foreign staged binary")
    maps = collect(run / "links", spec, ROLES)
    files = {}
    for row in maps:
        role, digest, *_ = row.split("\t")
        path = run / "bin" / role
        data = path.read_bytes()
        require(not path.is_symlink() and 0 < len(data) <= 64 << 20 and
                data.startswith(b"\x7fELF") and sha(data) == digest, "ELF/map mismatch")
        files[role] = data
    inventories = {}
    for kind, listing in (("source", "tools/release/source.list"),
                          ("binary", MANAGER + "/src/store/binary-v1.list")):
        names = source(commit, listing).decode().splitlines()
        require(names == sorted(set(names)), "inventory")
        inventories[kind] = {n: files["kurumi"] if n == "bin/kurumi" else source(commit, n)
                             for n in names}
    return package(commit, epoch, expiry, files, bootstrap, inventories, image), maps, expiry


def compare(a, b):
    require(a.keys() == b.keys(), "inventory mismatch")
    for name, data in a.items():
        require(sha(data) == sha(b[name]) and data == b[name], "different bytes: " + name)


def pair(commit, approved, left, right, dest, image):
    image = image.resolve(strict=True)
    check_source(commit)
    roots = [p.resolve(strict=True) for p in (left, right)]
    a, b = roots
    require(a != b and a not in b.parents and b not in a.parents, "independent roots")
    for name in ["links", "prepared", "launcher", "roles.tsv", *("bin/" + role for role in ROLES)]:
        for root in roots:
            path = root / name
            require(path.resolve(strict=True) == path, "indirect run path")
            if path.is_file():
                require(path.stat().st_nlink == 1, "hardlinked output")
        require(not (a / name).samefile(b / name), "shared input")
    epoch = int(git("show", "-s", "--format=%ct", commit))
    first, maps_a, expiry_a = build_set(a, commit, epoch, approved, image)
    second, maps_b, expiry_b = build_set(b, commit, epoch, approved, image)
    compare(first, second)
    require(time.time() < expiry_a == expiry_b, "expired or changed selection")
    dest.mkdir(mode=0o700)
    for label, assets, maps in (("a", first, maps_a), ("b", second, maps_b)):
        (dest / label).mkdir()
        (dest / (label + ".maps")).write_text("\n".join(maps) + "\n")
        for name, data in assets.items():
            (dest / label / name).write_bytes(data)
    (dest / "matched.sha256").write_text("".join(f"{sha(v)}  {k}\n" for k,v in first.items()))


if __name__ == "__main__":
    _, commit, approved, left, right, dest, image = sys.argv
    pair(commit, approved, Path(left), Path(right), Path(dest), Path(image))
