import hashlib
import os
from pathlib import Path
import tomllib

cache = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")) / "registry/cache"
packages = tomllib.loads(Path("Cargo.lock").read_text())["package"]
for p in packages:
    if "source" in p:
        archive = next(cache.glob(f"*/{p['name']}-{p['version']}.crate"))
        if hashlib.sha256(archive.read_bytes()).hexdigest() != p["checksum"]:
            raise SystemExit(f"checksum mismatch: {archive.name}")
print("Verified", sum("source" in p for p in packages), "registry archives")
