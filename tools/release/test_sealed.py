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


class RunnerPins(unittest.TestCase):
    def setUp(self):
        self.pin = s.sha(b"synthetic gpg")
        self.record = dict(runner_gpg_package="2.4.0-1fixture", runner_gpg_version="2.4.0",
                           runner_gpg_sha256=self.pin)
        self.env = dict(GITHUB_JOB="sign", ImageOS="ubuntu24", ImageVersion="1.2.3",
                        RUNNER_GPG_PACKAGE="2.4.0-1fixture", RUNNER_GPG_VERSION="2.4.0",
                        RUNNER_GPG_SHA256=self.pin, RECORD=json.dumps(self.record))

    def check(self, package=b"install ok installed|amd64|2.4.0-1fixture",
              mode=stat.S_IFREG | 0o755, uid=0, banner=b"gpg (GnuPG) 2.4.0\n", **changes):
        calls = []
        self.calls = calls
        def tool(cmd, **kwargs):
            calls.append(cmd[0])
            self.assertEqual(kwargs["env"], {"LC_ALL":"C"})
            data = package if cmd[0] == "/usr/bin/dpkg-query" else banner
            return subprocess.CompletedProcess(cmd, 0, data)
        output = io.StringIO()
        with patch.dict(os.environ, {**self.env, **changes}, clear=True), \
                patch.object(subprocess, "run", tool), patch.object(s,"GPG") as binary, \
                contextlib.redirect_stdout(output):
            binary.lstat.return_value = os.stat_result((mode,0,0,0,uid,0,0,0,0,0))
            binary.read_bytes.return_value = b"synthetic gpg"
            binary.__str__.return_value = "/usr/bin/gpg"
            s.check_runner()
        return output.getvalue()

    def test_matching_pins(self):
        self.assertIn(self.pin, self.check())
        self.assertEqual(self.calls, ["/usr/bin/dpkg-query", "/usr/bin/gpg"])
        with self.assertRaises(ValueError):
            self.check(banner=b"gpg (GnuPG) 2.4.1\n")
        self.assertEqual(self.calls, ["/usr/bin/dpkg-query", "/usr/bin/gpg"])

    def test_refuse_before_execution(self):
        for change in [dict(ONE_TIME_KEY="unexpected"), dict(GITHUB_JOB="probe"),
                       dict(RUNNER_DEBUG="1"), dict(RUNNER_DEBUG="false"), dict(RUNNER_DEBUG=""),
                       dict(ImageOS="ubuntu22"), dict(ImageVersion="1.2.3\n"), dict(ImageVersion="latest"),
                       dict(mode=stat.S_IFLNK | 0o755), dict(uid=1000),
                       *(dict(mode=stat.S_IFREG | 0o755 | bit) for bit in (0o002,0o020,0o4000,0o2000)),
                       dict(package=b"deinstall ok config-files|amd64|2.4.0-1fixture"),
                       dict(package=b"install ok installed|amd64|2.4.0-2fixture"),
                       dict(RUNNER_GPG_VERSION="2.4.1"),
                       dict(RUNNER_GPG_PACKAGE=""), dict(RUNNER_GPG_PACKAGE="2.4.0-2fixture"),
                       dict(package=b"install ok installed|arm64|2.4.0-1fixture"),
                       dict(RUNNER_GPG_SHA256="0"*64), dict(RECORD='{"runner_gpg_sha256":"other"}')]:
            with self.subTest(change=change):
                with self.assertRaises(ValueError):
                    self.check(**change)
                self.assertNotIn("/usr/bin/gpg", self.calls)
        wrong = dict(self.record, runner_gpg_sha256="1"*64)
        with self.assertRaises(ValueError):
            self.check(RECORD=json.dumps(wrong), RUNNER_GPG_SHA256="1"*64)
        self.assertEqual(self.calls, ["/usr/bin/dpkg-query"])
        self.assertNotIn("/usr/bin/gpg", self.calls)

    def test_preflight_scope(self):
        fixture = test_workflow.Workflow()
        fixture.setUp()
        preflight = WORKFLOW.decode().split("  preflight:\n")[1].split("    steps:")[0]
        self.assertNotIn("environment:", preflight)
        for key in ("PACKAGE", "VERSION", "SHA256"):
            flag = "GLOBAL_GPG_" + key
            name = "KURUMI_SIGNING_GPG_" + key
            line, = [line for line in preflight.splitlines() if flag + ":" in line]
            self.assertIn("vars." + name + " != ''", line)
            self.assertIn('contains(toJSON(vars), \'"' + name + '"\')', line)
            self.assertIn("&& 'blocked' || 'clear'", line)
            # GitHub merges organization and repository variables before preflight.
            for value in ("blocked", "", "unknown"):
                with self.subTest(key=key, flag=value), self.assertRaisesRegex(SystemExit, "environment only"):
                    fixture.verify("preflight", fixture.record, **{flag:value})
        for key in ("runner_gpg_package", "runner_gpg_version"):
            bad = fixture.record.copy()
            del bad[key]
            with self.subTest(key=key), self.assertRaisesRegex(SystemExit, "package or version"):
                fixture.verify("preflight", bad)

    def test_step_boundary(self):
        before, sign = WORKFLOW.split(b"\n  sign:\n")
        self.assertNotIn(b"check-runner", before)
        checks, last = sign.split(b"      - name: F4b ")
        self.assertIn(b"sealed.py check-runner", checks)
        self.assertIn(b"KURUMI_SIGNING_GPG_PACKAGE", checks)
        self.assertNotIn(b"ONE_TIME_KEY", checks)
        self.assertEqual(WORKFLOW.count(b"ONE_TIME_KEY:"), 1)
        self.assertIn(b"ONE_TIME_KEY:", last)

    def test_upload_reserve(self):
        self.assertEqual(s.MAX_UPLOAD, 62849024)
        with patch.object(s, "MAX_UPLOAD", 3), patch.object(s, "unseal") as validate:
            for data in (b"", b"abcd"):
                with self.assertRaises(ValueError):
                    s.export(data, {"blob":s.blob_id(data)}, b"", False)
            validate.assert_not_called()
            self.assertEqual(s.export(b"abc", {"blob":s.blob_id(b"abc")}, b"", False),
                             b'{"content":"YWJj","encoding":"base64"}')
            validate.assert_called_once()
            with patch.object(s, "verify_tool"), patch.object(s, "validate"), \
                    patch.object(s, "crypt", return_value=b"abcd"), self.assertRaises(ValueError):
                s.seal({}, {})
            validate.assert_called_once()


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
        for index in [0,5,7,8]:
            name = s.NAMES[index]
            bad = dict(self.files, **{name:b"incorrect"})
            rows = [list(row) for row in self.record["assets"]]
            rows[index][2:] = [len(bad[name]), s.sha(bad[name])]
            with self.assertRaises(ValueError):
                s.validate(bad, dict(self.record, assets=rows))

    def test_launcher_is_approved_before_ingress(self):
        with tempfile.TemporaryDirectory() as tmp:
            src = Path(tmp).resolve()
            for name in ("a", "b"):
                (src / name).mkdir()
                for file, data in self.files.items():
                    (src / name / file).write_bytes(data)
            approval = {k: self.record[k] for k in ("assets", "commit", "expires")}
            for bad in [approval, dict(approval, launcher=approval["assets"][6])]:
                raw = s.canonical(bad)
                (src / "approved.json").write_bytes(raw)
                with patch.object(s, "seal") as seal, self.assertRaises(ValueError):
                    s.prepare(src, s.sha(raw), src / "out", False)
                seal.assert_not_called()
            raw = s.canonical(dict(approval, launcher=approval["assets"][8]))
            (src / "approved.json").write_bytes(raw)
            with patch.object(s, "seal", side_effect=InterruptedError) as seal, self.assertRaises(InterruptedError):
                s.prepare(src, s.sha(raw), src / "out", False)
            seal.assert_called_once_with(self.files, approval, False)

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
                    RUNNER_GPG_SHA256=s.LOCAL, RUNNER_GPG_VERSION="2.4.9", RUNNER_GPG_PACKAGE="2.4.9-1fixture",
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

    def test_sign_rechecks_debug_and_pins(self):
        for field, value in [("RUNNER_DEBUG", x) for x in ("1", "true", "", "00", "invalid")] + [
                ("RUNNER_GPG_VERSION","2.4.8"), ("RUNNER_GPG_PACKAGE","2.4.9-2fixture"),
                ("RUNNER_GPG_SHA256","0"*64)]:
            with self.subTest(field=field, value=value), \
                    patch.dict(os.environ, {**self.environment(),field:value}, clear=True), \
                    patch("time.time",return_value=1900000000), patch.object(s,"unseal") as opened, \
                    patch.object(subprocess,"run") as command:
                with self.assertRaises(ValueError):
                    s.sign()
                command.assert_not_called()
                opened.assert_not_called()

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

    def test_four_signatures_are_all_or_nothing(self):
        targets = ["SHA256SUMS", s.H, s.H + ".release.v1", "kurumi-launch"]
        original = subprocess.run
        invoked = []

        def simulated(cmd, **kwargs):
            if cmd[0] != "./cosign":
                return original(cmd, **kwargs)
            path = Path(cmd[-1])
            invoked.append(path.name)
            self.assertEqual(path.read_bytes(), self.files[path.name])
            self.assertNotIn("ONE_TIME_KEY", os.environ)
            if path.name == targets[-1] and fault == "missing":
                return subprocess.CompletedProcess(cmd, 1)
            data = self.files[s.H] if fault == "other" and path.name == targets[-1] else path.read_bytes()
            digest = base64.b64encode(bytes.fromhex(s.sha(data))).decode()
            sig = "" if fault == "empty" and path.name == targets[-1] else "bW9jaw=="
            # Synthetic envelope for exercising routing only, never valid Sigstore evidence.
            body = {"messageSignature": {"signature": sig, "messageDigest": {
                "algorithm": "SHA2_256", "digest": digest}}}
            Path(cmd[-2]).write_bytes(s.canonical(body))
            return subprocess.CompletedProcess(cmd, 0)

        with tempfile.TemporaryDirectory() as tmp, contextlib.chdir(tmp):
            Path("sealed.gpg").write_bytes(self.cipher)
            Path("cosign").write_bytes(b"mock only")
            for fault in ("missing", "other", "empty", "approval", None):
                invoked.clear()
                env = self.environment()
                if fault == "approval":
                    raw = s.canonical(dict(self.record, launcher=self.record["assets"][6]))
                    env.update(RECORD=raw.decode(), EXPECTED=s.sha(raw), APPROVAL="sign:33:"+s.sha(raw))
                out = io.StringIO()
                with patch.dict(os.environ, env, clear=True), patch("time.time", return_value=1900000000), \
                        patch.object(s, "check_gpg_file"), patch.object(s, "COSIGN", s.sha(b"mock only")), \
                        patch.object(subprocess, "run", simulated), contextlib.redirect_stdout(out):
                    if fault:
                        with self.assertRaises(ValueError):
                            s.sign()
                        self.assertEqual(out.getvalue(), "")
                    else:
                        s.sign()
                        lines = out.getvalue().splitlines()
                        self.assertEqual(len(lines), 8)
                        for i, name in enumerate(targets):
                            bundle = base64.b64decode(lines[2*i+1], validate=True)
                            self.assertEqual(lines[2*i].split(), [name, s.sha(self.files[name]), s.sha(bundle)])
                self.assertEqual(invoked, [] if fault == "approval" else targets)
                self.assertFalse(self.key.decode() in out.getvalue())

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
                    patch.object(s,"check_gpg_file"), \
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
