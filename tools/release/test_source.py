"""Exercise the release source inventory without signing or publishing."""
import io
from pathlib import Path
import subprocess
import tarfile
import tempfile
import unittest

from package import V, archive, compare

ROOT = Path(__file__).resolve().parents[2]


class SourceArchive(unittest.TestCase):
    def test_workspace_and_reproducible_archive(self):
        names = (ROOT / "tools/release/source.list").read_text().splitlines()
        self.assertEqual(names, sorted(set(names)))
        tracked = subprocess.check_output(
            ["git", "ls-files", "-z", "--", "crates", "examples", "packages"],
            cwd=ROOT,
        ).decode().split("\0")
        missing = sorted(set(tracked) - set(names) - {""})
        self.assertFalse(missing, f"Review missing source files: {missing}")
        members = {}
        for name in names:
            path = ROOT / name
            self.assertFalse(path.is_symlink())
            self.assertTrue(path.resolve().is_relative_to(ROOT))
            members[name] = path.read_bytes()
        prefix = f"kurumi-{V}-source"
        first, manifest = archive("source", prefix, members, 1700000000, None)
        second, replay = archive("source", prefix, dict(reversed(list(members.items()))), 1700000000, None)
        compare({"source": first}, {"source": second})
        self.assertEqual(manifest, replay)
        with tempfile.TemporaryDirectory() as tmp:
            with tarfile.open(fileobj=io.BytesIO(first), mode="r:gz") as tar:
                tar.extractall(tmp, filter="data")
            tree = Path(tmp) / prefix
            for name, data in members.items():
                self.assertEqual((tree / name).read_bytes(), data)
            subprocess.run(
                ["cargo", "metadata", "--no-deps", "--locked", "--offline", "--format-version=1"],
                cwd=tree, check=True, stdout=subprocess.DEVNULL,
            )


if __name__ == "__main__":
    unittest.main()
