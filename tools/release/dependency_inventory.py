"""List locked Linux dependencies and notice files, without extracting archives."""
import hashlib
import json
from pathlib import Path
import subprocess
import tarfile
import tomllib

ROOT = Path(__file__).resolve().parents[2]
TARGET = "x86_64-unknown-linux-gnu"


def inventory(root):
    lock = tomllib.loads((root / "Cargo.lock").read_text())
    checksums = {(p["name"], p["version"], p["source"]): p["checksum"]
                 for p in lock["package"] if "source" in p}
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--offline", "--format-version", "1",
         "--filter-platform", TARGET], cwd=root))
    records = []
    for package in metadata["packages"]:
        if not package["source"]:
            continue
        name, version = package["name"], package["version"]
        expected = checksums[name, version, package["source"]]
        src = Path(package["manifest_path"]).parent
        if src.parent.parent.name != "src" or src.name != f"{name}-{version}":
            raise ValueError(f"Expected a local Cargo registry archive for {name}")
        archive = src.parents[2] / "cache" / src.parent.name / (src.name + ".crate")
        with archive.open("rb") as stream:
            if hashlib.file_digest(stream, "sha256").hexdigest() != expected:
                raise ValueError(f"Archive checksum differs for {src.name}")
        with tarfile.open(archive, "r:gz") as tar:
            files = sorted(item.name for item in tar if item.isfile() and
                           (Path(item.name).name.upper().startswith(
                               ("LICENSE", "LICENCE", "COPYING", "NOTICE", "COPYRIGHT", "UNLICENSE"))
                            or item.name == f"{src.name}/{package['license_file']}"))
        records.append(dict(name=name, version=version, source=package["source"],
                            sha256=expected, license=package["license"], files=files))
    return sorted(records, key=lambda x: (x["name"], x["version"]))


if __name__ == "__main__":
    print(json.dumps({"target": TARGET, "workspace": inventory(ROOT),
                      "manager": inventory(ROOT / "tools/kurumiup")}, indent=2))
