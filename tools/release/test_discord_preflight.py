import runpy
import unittest
from pathlib import Path

check = runpy.run_path(str(Path(__file__).resolve().parents[2] /
                          "examples/discord/preflight.py"))["check"]


class TestPreflight(unittest.TestCase):
    def test_read_only_scope(self):
        expected = {
            "/oauth2/applications/@me": {"id": "a"},
            "/users/@me/guilds?limit=2": [{"id": "g"}],
            "/guilds/g/members/o": {"user": {"id": "o"}},
            "/applications/a/guilds/g/commands": [],
        }
        self.assertTrue(check(expected.__getitem__, "g", "o", "a"))
        for key, value in zip(expected, [
            {"id": "wrong"}, [{"id": "g"}, {"id": "prod"}],
            {"user": {"id": "o", "bot": True}}, [{"name": "keep"}],
        ], strict=True):
            with self.subTest(key=key):
                self.assertFalse(check({**expected, key: value}.__getitem__, "g", "o", "a"))
