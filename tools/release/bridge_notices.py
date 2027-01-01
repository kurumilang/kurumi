"""Collect exact registry texts alongside private bridge builds. No trust or signing changes."""
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tarfile

from dependency_inventory import ROOT, TARGET, inventory


def collect(dest):
    dest.mkdir()
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--offline", "--locked", "--format-version=1",
         "--filter-platform", TARGET], cwd=ROOT))
    sources = {(p["name"], p["version"]): Path(p["manifest_path"]).parent
               for p in metadata["packages"] if p["source"]}
    records = inventory(ROOT)
    notices = (ROOT / "THIRD-PARTY-NOTICES.md").read_text()
    for entry in records:
        name = entry["name"]
        version = entry["version"]
        src = sources[name, version]
        archive = src.parents[2] / "cache" / src.parent.name / (src.name + ".crate")
        entry["texts"] = {}
        with tarfile.open(archive, "r:gz") as tar:
            if not entry["files"]:
                commit = json.load(tar.extractfile(src.name + "/.cargo_vcs_info.json"))["git"]["sha1"]
                if not any(commit in line and src.name in line for line in notices.splitlines()):
                    raise ValueError(f"No matching upstream notice for {src.name}")
                entry["upstream_commit"] = commit
            for path in entry["files"]:
                data = tar.extractfile(path).read()
                if not data:
                    raise ValueError(f"Empty license for {path}")
                digest = hashlib.sha256(data).hexdigest()
                entry["texts"][path] = digest
                (dest / (digest + ".txt")).write_bytes(data)
    (dest / "index.json").write_text(json.dumps(records, indent=2) + "\n")
    (dest / "THIRD-PARTY-NOTICES.md").write_bytes((ROOT / "THIRD-PARTY-NOTICES.md").read_bytes())


if __name__ == "__main__":
    collect(Path(sys.argv[1]))
