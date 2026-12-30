"""Collect dependency evidence for both workspaces with isolated scanner state."""
import argparse
from datetime import datetime, timedelta, timezone
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import tomllib

ROOT = Path(__file__).resolve().parents[2]


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def check(lock, audit, osv):
    packages = tomllib.loads(lock.decode())["package"]
    expected = set()
    for pkg in packages:
        if "source" in pkg:
            if pkg["source"] != "registry+https://github.com/rust-lang/crates.io-index":
                raise ValueError("unsupported registry or Git dependency")
            expected.add((pkg["name"], pkg["version"]))
    seen = set()
    for source in osv["results"]:
        for row in source["packages"]:
            pkg = row["package"]
            if pkg["ecosystem"] != "crates.io" or row.get("vulnerabilities"):
                raise ValueError("unexpected ecosystem or OSV finding")
            seen.add((pkg["name"], pkg["version"]))
    if not expected or seen != expected or audit["lockfile"]["dependency-count"] != len(packages):
        raise ValueError("incomplete lockfile coverage")
    if audit["warnings"] or audit["vulnerabilities"]["count"] or audit["settings"]["ignore"]:
        raise ValueError("RustSec findings or exclusions require review")
    age = datetime.now(timezone.utc) - datetime.fromisoformat(audit["database"]["last-updated"])
    if not timedelta(0) <= age <= timedelta(days=7):
        raise ValueError("review RustSec database freshness")
    return len(expected)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("audit", type=Path)
    parser.add_argument("osv", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    audit, osv = (str(tool.resolve(strict=True)) for tool in (args.audit, args.osv))
    out = args.output.resolve()
    out.mkdir(mode=0o700)
    home = out / "home"
    home.mkdir()
    env = dict(PATH="/usr/bin:/bin", HOME=str(home), CARGO_HOME=str(home / ".cargo"),
               OSV_SCANNER_LOCAL_DB_CACHE_DIRECTORY=str(out / "cache"))

    def run(name, command):
        proc = subprocess.run(command, cwd=out, env=env, capture_output=True, timeout=300)
        (out / (name + ".json")).write_bytes(proc.stdout)
        (out / (name + ".stderr")).write_bytes(proc.stderr)
        with (out / "commands.jsonl").open("a") as log:
            print(json.dumps([datetime.now(timezone.utc).isoformat(), command, proc.returncode]), file=log)
        proc.check_returncode()
        if name.endswith("audit") and proc.stderr:
            raise ValueError("inspect cargo-audit diagnostics")
        return json.loads(proc.stdout)

    hashes = {"cargo-audit": digest(Path(audit)), "osv-scanner": digest(Path(osv))}
    for label, source in (("compiler", ROOT), ("manager", ROOT / "tools/kurumiup")):
        lock = out / label / "Cargo.lock"
        lock.parent.mkdir()
        data = (source / "Cargo.lock").read_bytes()
        lock.write_bytes(data)
        hashes[label] = digest(lock)
        command = [osv, "scan", "source", "--offline", "--all-packages", "--format", "json", "-L", str(lock)]
        if label == "compiler":
            initial = run("download", command + ["--download-offline-databases"])
            db = out / "cache/osv-scalibr/crates.io/all.zip"
            hashes["osv-db"] = digest(db)
        replay = run(label + "-osv", command)
        if digest(db) != hashes["osv-db"] or (label == "compiler" and initial != replay):
            raise ValueError("OSV replay changed")
        report = run(label + "-audit", [audit, "audit", "--json", "--file", str(lock)])
        if lock.read_bytes() != data or (source / "Cargo.lock").read_bytes() != data:
            raise ValueError("lock changed during scan")
        print(label, check(data, report, replay), "registry packages")
    (out / "sha256.json").write_text(json.dumps(hashes, sort_keys=True, indent=2))


if __name__ == "__main__":
    main()
