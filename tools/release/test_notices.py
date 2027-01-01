"""Check actual ustar payloads without changing the manager's v1 allowlist."""
import hashlib
import io
from pathlib import Path
import tarfile
import unittest

from package import archive

ROOT = Path(__file__).resolve().parents[2]
NOTICES = "THIRD-PARTY-NOTICES.md"
REQUIRED = {
    "LICENSE", "LICENSE-APACHE", "LICENSE-MIT", NOTICES, "docs/DEPENDENCIES.md",
    "docs/LICENSE-INVENTORY.md", "docs/LICENSE-LGPL-2.1.txt", "docs/LICENSE-compiler-rt.txt",
    "licenses/GCC-exception-3.1.txt", "licenses/GPL-3.0.txt", "licenses/LLVM-exception.txt",
    "licenses/Rust-1.100.1-library.html", "licenses/Ubuntu-gcc-11-base.txt",
    "licenses/Ubuntu-libc6.txt", "licenses/Ubuntu-libgcc-s1.txt", "licenses/libm-0.2.16.txt",
}


class Notices(unittest.TestCase):
    def test_archives(self):
        for kind, listing in (("binary", "tools/kurumiup/src/store/binary-v1.list"),
                              ("source", "tools/release/source.list")):
            with self.subTest(kind=kind):
                members = {name: b"fixture" if name == "bin/kurumi" else (ROOT / name).read_bytes()
                           for name in (ROOT / listing).read_text().splitlines()}
                blob, _ = archive(kind, "kurumi", members, 1700000000, None)
                with tarfile.open(fileobj=io.BytesIO(blob), mode="r:gz") as tar:
                    for name in REQUIRED:
                        item = tar.getmember("kurumi/" + name)
                        self.assertTrue(item.isfile() and item.size > 0)
                        self.assertEqual(tar.extractfile(item).read(), (ROOT / name).read_bytes())
                    text = tar.extractfile("kurumi/" + NOTICES).read()
                    # Require explicit review when the upstream appendix changes.
                    self.assertEqual(hashlib.sha256(text).hexdigest(),
                                     "bb48163928452a56f221ec793196edacf387916284160bd21a652283f5dd9810")
                    for path in (ROOT / "licenses/runtime").glob("*.txt"):
                        self.assertIn(path.read_bytes().rstrip(), text)
                        if kind == "source":
                            self.assertEqual(tar.extractfile("kurumi/licenses/runtime/" + path.name).read(),
                                             path.read_bytes())
