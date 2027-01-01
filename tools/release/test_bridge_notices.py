import hashlib
import json
from pathlib import Path
import tempfile
import unittest

from bridge_notices import collect


class BridgeNotices(unittest.TestCase):
    def test_every_locked_linux_entry_has_a_text_or_a_pinned_upstream(self):
        with tempfile.TemporaryDirectory() as tmp:
            dest = Path(tmp) / "licenses"
            collect(dest)
            records = json.loads((dest / "index.json").read_bytes())
            self.assertTrue(records)
            notices = (dest / "THIRD-PARTY-NOTICES.md").read_text()
            for entry in records:
                self.assertTrue(entry["license"])
                if entry["files"]:
                    self.assertEqual(set(entry["files"]), set(entry["texts"]))
                    for digest in entry["texts"].values():
                        data = (dest / (digest + ".txt")).read_bytes()
                        self.assertEqual(hashlib.sha256(data).hexdigest(), digest)
                else:
                    self.assertIn(entry["upstream_commit"], notices)
                    self.assertIn(entry["name"] + "-" + entry["version"], notices)
