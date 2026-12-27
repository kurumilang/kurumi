"""Offline OpenPGP round trips. GitHub and signing are never contacted."""
import base64
import contextlib
import io
import json
import os
from pathlib import Path
import stat
import subprocess
import tempfile
import unittest
from unittest.mock import patch
import warnings
import zipfile

import sealed as s
import test_workflow
from test_workflow import COMMIT, WORKFLOW, PRODUCER_BYTES


class Encrypted(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        fixture = test_workflow.Workflow()
        fixture.setUp()
        cls.files = fixture.files
        cls.cipher, cls.key, cls.record = s.seal(cls.files, fixture.record)

    def test_real_round_trip(self):
        files = s.unseal(self.cipher, self.key, self.record, s.LOCAL)
        self.assertEqual(files, self.files)
        raw = s.export(self.cipher, dict(self.record, blob=s.blob_id(self.cipher)), self.key, False)
        self.assertEqual(base64.b64decode(json.loads(raw)["content"]), self.cipher)
        self.assertNotIn(self.key, raw)
        self.assertNotIn(self.files["SHA256SUMS"], self.cipher)
        self.assertNotIn(self.key, s.canonical(self.record))

    def test_wrong_key_and_tamper_even_if_outer_hash_replaced(self):
        wrong = s.secrets.token_hex(32).encode()
        changed = self.cipher[:-1] + bytes([self.cipher[-1] ^ 1])
        for key, data in [(wrong, self.cipher), (self.key, changed)]:
            r = dict(self.record, key_id=s.sha(key), cipher_sha256=s.sha(data))
            with self.assertRaises(ValueError):
                s.unseal(data, key, r, s.LOCAL)
        with self.assertRaises(ValueError):
            s.unseal(self.cipher, self.key, self.record, "0"*64)

    def test_immutable_inputs(self):
        for fields in [dict(purpose="sealed-test"), dict(commit="b"*40),
                       dict(expires=1), dict(assets=self.record["assets"][:-1])]:
            with self.assertRaises(ValueError):
                s.unseal(self.cipher, self.key, dict(self.record, **fields), s.LOCAL)

    def test_flat_inventory(self):
        files = self.files
        for bad in [dict(list(files.items())[1:]), dict(files, extra=b"x"),
                    dict(files, **{s.H:b"replacement"}), dict(files, SHA256SUMS=b"x"*4097),
                    dict(files, **{"../x":b"x"}), dict(files, **{"/absolute":b"x"})]:
            data = s.archive(bad)
            with self.assertRaises(ValueError):
                s.unpack(data, dict(self.record, archive_sha256=s.sha(data)))
        for kind in [stat.S_IFLNK, stat.S_IFIFO, stat.S_IFREG]:
            out = io.BytesIO()
            with zipfile.ZipFile(out, "w") as z, warnings.catch_warnings():
                warnings.simplefilter("ignore", UserWarning)
                for n, v in files.items():
                    i = zipfile.ZipInfo(n)
                    i.external_attr = ((kind if n == s.H else stat.S_IFREG) | 0o600) << 16
                    z.writestr(i, v)
                if kind == stat.S_IFREG:
                    z.writestr(s.H, b"duplicate")
            data = out.getvalue()
            with self.assertRaises(ValueError):
                s.unpack(data, dict(self.record, archive_sha256=s.sha(data)))

    def test_manifests_with_new_outer_digests(self):
        for index in [0,5,7]:
            name = s.NAMES[index]
            bad = dict(self.files, **{name:b"incorrect"})
            rows = [list(row) for row in self.record["assets"]]
            rows[index][2:] = [len(bad[name]), s.sha(bad[name])]
            with self.assertRaises(ValueError):
                s.validate(bad, dict(self.record, assets=rows))

    def test_fresh_keys_and_local_abort(self):
        with tempfile.TemporaryDirectory() as tmp:
            seen = []
            for attempt in ("first","next"):
                out = Path(tmp)/attempt
                log = io.StringIO()
                with contextlib.redirect_stdout(log), patch("builtins.input", side_effect=EOFError), \
                        self.assertRaises(EOFError):
                    s.prepare(None, None, out, True)
                keypath = Path(log.getvalue().splitlines()[0].split()[-1])
                self.assertFalse(keypath.exists())
                self.assertEqual(sorted(p.name for p in out.iterdir()), ["sealed.gpg","selection.json"])
                seen.append(json.loads((out/"selection.json").read_bytes())["key_id"])
            self.assertNotEqual(*seen)

    def environment(self):
        raw = s.canonical(self.record)
        return dict(GITHUB_REPOSITORY_ID="1505778230", GITHUB_REF_PROTECTED="true", GITHUB_ACTOR_ID="283932871",
                    GITHUB_REPOSITORY="kurumilang/kurumi", GITHUB_EVENT_NAME="workflow_dispatch",
                    GITHUB_WORKFLOW_REF="kurumilang/kurumi/.github/workflows/release.yml@refs/tags/v"+s.V,
                    GITHUB_SHA=COMMIT, GITHUB_WORKFLOW_SHA=COMMIT, GITHUB_RUN_ATTEMPT="1",
                    GITHUB_JOB="sign", GITHUB_RUN_ID="33", GITHUB_REF="refs/tags/v"+s.V,
                    ONE_TIME_KEY=self.key.decode(), RECORD=raw.decode(), EXPECTED=s.sha(raw),
                    RUNNER_GPG_SHA256=s.LOCAL, RUNNER_GPG_VERSION="2.4.9",
                    APPROVAL="sign:33:"+s.sha(raw))

    def test_unauthorized_job(self):
        for field, value in dict(GITHUB_JOB="probe", GITHUB_ACTOR_ID="1", GITHUB_WORKFLOW_REF="other",
                                 GITHUB_SHA="b"*40, GITHUB_RUN_ATTEMPT="2", APPROVAL="sign:34:",
                                 GITHUB_REF="refs/heads/main", EXPECTED="").items():
            with patch.dict(os.environ, {**self.environment(),field:value}, clear=True), \
                    patch.object(s, "unseal") as opened, self.assertRaises(ValueError):
                s.sign()
            opened.assert_not_called()
        with patch.dict(os.environ, self.environment(), clear=True), patch("time.time",return_value=2e9), \
                self.assertRaises(ValueError):
            s.sign()

    def test_inert_cli(self):
        script = str(Path(s.__file__).resolve())
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "session"
            with subprocess.Popen(["/usr/bin/python3", "-I", script, "sealed-test", str(out)],
                                  stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE) as proc:
                try:
                    path = Path(proc.stdout.readline().decode().strip().split()[-1])
                    digest = proc.stdout.readline().decode().strip().split()[-1]
                    self.assertEqual(stat.S_IMODE(path.stat().st_mode),0o600)
                    args = ["/usr/bin/python3","-I",script,"test-request",str(out),digest,str(path)]
                    res = subprocess.run(args, capture_output=True, check=True)
                    self.assertEqual(base64.b64decode(json.loads(res.stdout)["content"]),
                                     (out/"sealed.gpg").read_bytes())
                    self.assertFalse(path.read_bytes() in res.stdout)
                    self.assertNotEqual(subprocess.run(args,capture_output=True).returncode,0)
                finally:
                    proc.communicate(b"\n",timeout=10)
            self.assertEqual(proc.returncode,0)
            self.assertFalse(path.exists())

    def test_no_plaintext_or_key_on_failure(self):
        invoked = []
        def mock_tool(cmd, **kwargs):
            if cmd[0] != "./cosign":
                return original(cmd, **kwargs)
            self.assertNotIn("ONE_TIME_KEY", os.environ)
            self.assertNotIn(self.key.decode(), str(cmd))
            path = Path(cmd[-1])
            invoked.append(path)
            self.assertEqual(path.read_bytes(), self.files[path.name])
            return subprocess.CompletedProcess(cmd, 1)
        original = subprocess.run
        with tempfile.TemporaryDirectory() as tmp, contextlib.chdir(tmp):
            Path("sealed.gpg").write_bytes(self.cipher)
            Path("cosign").write_bytes(b"mock only")
            log = io.StringIO()
            with patch.dict(os.environ, self.environment(), clear=True), patch("time.time", return_value=1900000000), \
                    patch.object(s,"COSIGN",s.sha(b"mock only")), patch.object(subprocess,"run",mock_tool), \
                    contextlib.redirect_stdout(log), contextlib.redirect_stderr(log), self.assertRaises(ValueError):
                s.sign()
            self.assertEqual(len(invoked),1)
            self.assertFalse(invoked[0].parent.exists())
            self.assertEqual(log.getvalue(),"")

    def test_permissions(self):
        self.assertNotIn(b"secrets.",PRODUCER_BYTES)
        self.assertNotIn(b"releases/",PRODUCER_BYTES)
        before, signing = WORKFLOW.split(b"\n  sign:\n")
        self.assertNotIn(b"KURUMI_KEY_",before)
        self.assertEqual(WORKFLOW.count(b"id-token: write"),2)
        self.assertNotIn(b"id-token:",before.split(b"\n  probe:\n")[0])
        self.assertNotIn(b"upload-artifact",WORKFLOW)
        self.assertIn(b"environment: signing",signing)
        self.assertIn(b"KURUMI_KEY_{0}",signing)
        self.assertIn(b"github.ref_protected",signing)


if __name__ == "__main__":
    unittest.main()
