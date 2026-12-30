"""Offline negative controls for release dependency checks."""
from datetime import datetime, timezone
import unittest

from scan import check


class Coverage(unittest.TestCase):
    def setUp(self):
        self.lock = b'''[[package]]
name = "app"
version = "1.0.0"

[[package]]
name = "example"
version = "2.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
'''
        self.audit = {
            "database": {"last-updated": datetime.now(timezone.utc).isoformat()},
            "lockfile": {"dependency-count": 2}, "warnings": {},
            "vulnerabilities": {"count": 0}, "settings": {"ignore": []},
        }
        self.row = {"package": {"name": "example", "version": "2.0.0", "ecosystem": "crates.io"}}
        self.report = {"results": [{"packages": [self.row]}]}

    def test_exact_coverage(self):
        self.assertEqual(check(self.lock, self.audit, self.report), 1)
        self.row["package"]["version"] = "2.0.1"
        with self.assertRaises(ValueError):
            check(self.lock, self.audit, self.report)

    def test_findings_and_stale_data(self):
        self.row["vulnerabilities"] = [{"id": "example"}]
        with self.assertRaises(ValueError):
            check(self.lock, self.audit, self.report)
        del self.row["vulnerabilities"]
        for key, value in [("settings", {"ignore": ["example"]}), ("warnings", {"yanked": [1]}),
                           ("database", {"last-updated": "2020-01-01T00:00:00+00:00"}),
                           ("vulnerabilities", {"count": 1}), ("lockfile", {"dependency-count": 1})]:
            with self.subTest(key=key), self.assertRaises(ValueError):
                check(self.lock, {**self.audit, key: value}, self.report)


if __name__ == "__main__":
    unittest.main()
