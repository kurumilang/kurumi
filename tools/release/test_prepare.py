"""Only fixtures. No network, signing, real trust record or release build."""
import json
from pathlib import Path
import shutil
import tempfile
import unittest

from prepare import (V, M, TARGET, ISSUER, SIGNER, COSIGN, ROOT, sha, validate,
                     render, select_helper, inventory)
from package import package, compare, H, jammy_prefix

C = "a" * 40


class Preparation(unittest.TestCase):
    def test_selection(self):
        record = dict(commit=C, workflow_sha256=sha(b"workflow"), signer=SIGNER, issuer=ISSUER,
                      compiler=V, manager=M, target=TARGET, probe_sha256=sha(b"fixture"),
                      not_before=10, expires=11, cosign_sha256=COSIGN, root_sha256=ROOT)

        def check(p, now=10, approval=None):
            raw = json.dumps(p, sort_keys=True, separators=(",", ":")).encode()
            return validate(raw, approval or sha(raw), C, b"workflow", b"fixture", now)

        self.assertEqual(check(record), (10, 11))
        for key in record.keys() - {"not_before", "expires"}:
            with self.subTest(key=key), self.assertRaises(ValueError):
                check(dict(record, **{key: "*"}))
        for now in (9, 11):
            with self.assertRaises(ValueError):
                check(record, now)
        with self.assertRaises(ValueError):
            check(record, approval="0" * 64)

    def test_templates(self):
        src = Path(__file__).resolve().parents[1] / "kurumiup"
        with tempfile.TemporaryDirectory() as tmp:
            tree = Path(tmp)
            for name in ("bootstrap.sh", "src/policy.rs", "src/verify/launcher.rs"):
                (tree / name).parent.mkdir(exist_ok=True, parents=True)
                shutil.copyfile(src / name, tree / name)
            render(tree, C, 1, 2)
            for name in ("bootstrap.sh", "src/policy.rs"):
                for expected in (SIGNER, ISSUER, COSIGN, ROOT, C):
                    self.assertIn(expected, (tree / name).read_text())
            with self.assertRaises(ValueError):
                render(tree, C, 1, 2)
            helper = b"\x7fELFfixture"
            select_helper(tree, C, 1, 2, helper)
            self.assertIn(sha(helper), (tree / "src/verify/launcher.rs").read_text())

    def test_stage_inventory(self):
        with tempfile.TemporaryDirectory() as tmp:
            tree = Path(tmp)
            (tree / "Cargo.lock").write_bytes(b"lock")
            original = inventory(tree, tree)
            (tree / "target").mkdir()
            (tree / "target/out").write_bytes(b"generated")
            self.assertEqual(inventory(tree, tree), original)
            (tree / "Cargo.toml").write_bytes(b"extra")
            self.assertNotEqual(inventory(tree, tree), original)
            (tree / "indirect").symlink_to("Cargo.lock")
            with self.assertRaisesRegex(ValueError, "indirect"):
                inventory(tree, tree)

    def test_wrong_archive_tool(self):
        with tempfile.TemporaryDirectory() as tmp:
            tools = Path(tmp) / "usr/bin"
            tools.mkdir(parents=True)
            (tools / "tar").write_bytes(b"fixture")
            with self.assertRaisesRegex(ValueError, "drift"):
                jammy_prefix(Path(tmp), tmp)

    def test_packaging(self):
        files = {"kurumiup": b"manager", "kurumi-manual": b"helper", "kurumi-launch": b"launcher"}
        def run(epoch):
            return package(C, epoch, 100, files, b"script",
                           {"source": {"Cargo.lock": b"lock"}, "binary": {"bin/kurumi": b"elf"}})
        a, b = run(1), run(1)
        compare(a, b)
        self.assertEqual(len(a), 9)
        self.assertIn(sha(files["kurumi-manual"]).encode(), a[H + ".release.v1"])
        self.assertEqual(len(a["SHA256SUMS"].splitlines()), 5)
        for bad in (run(2), dict(b, extra=b"x"), dict(b, **{H: b"other"})):
            with self.assertRaises(ValueError):
                compare(a, bad)


if __name__ == "__main__":
    unittest.main()
