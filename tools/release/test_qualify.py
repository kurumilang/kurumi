"""Offline dispatch, ciphertext and artifact fixtures. No runner, token or signing."""
import json
import os
from pathlib import Path
import resource
import subprocess
import tempfile
import textwrap
import unittest
from unittest.mock import patch

import test_workflow as consumer
from test_workflow import PRODUCER, PRODUCER_BYTES, COMMIT, REPO, sha, transport

YML = PRODUCER_BYTES.decode()
CODE = compile(textwrap.dedent(YML.split("python3 -I - <<'PY'\n")[1].split("\n          PY\n")[0]),
               "qualify", "exec")
NOW = 1_900_000_000
RUN = "/actions/runs/7"
ART = "/actions/artifacts/8"


class Transfer(unittest.TestCase):
    def setUp(self):
        self.consumer = consumer.Workflow()
        self.consumer.setUp()
        self.api = self.consumer.api
        self.api[""].update(default_branch="main", private=True, visibility="private")
        self.api[RUN].update(status="in_progress", conclusion=None)
        self.env = dict(GITHUB_REPOSITORY=REPO, GITHUB_SERVER_URL="https://github.com",
                        GITHUB_EVENT_NAME="workflow_dispatch", GITHUB_RUN_ATTEMPT="1",
                        GITHUB_ACTOR="0xniri", TRIGGER="0xniri", GITHUB_REF="refs/heads/main",
                        GITHUB_WORKFLOW_REF=f"{REPO}/{PRODUCER}@refs/heads/main",
                        GITHUB_SHA=COMMIT, GITHUB_WORKFLOW_SHA=COMMIT, GITHUB_RUN_ID="7",
                        REPO_ID="1505778230", ACTOR_ID="283932871", PROTECTED="false", PRODUCER=sha(PRODUCER_BYTES),
                        MODE="transfer-test", PROBE="", TOKEN="", PATH="/nonexistent",
                        HOME="/nonexistent")
        self.record = dict(mode="transfer-test", repository=REPO, repository_id="1505778230", owner_id="283932871",
                           commit=COMMIT, producer_id=6, producer_path=PRODUCER,
                           producer_sha256=self.env["PRODUCER"], until=NOW+600)
        self.blobs = {}
        self.bind()

    def bind(self):
        raw = json.dumps(self.record, sort_keys=True, separators=(",", ":"))
        self.env.update(RECORD=raw, EXPECTED=sha(raw.encode()))
        self.api[RUN]["display_title"] = f"Kurumi {self.env['MODE']} {self.env['EXPECTED']}"

    def qualification(self):
        self.api[""].update(private=False, visibility="public")
        rec = self.consumer.record
        self.env.update(PROTECTED="true", MODE="qualify", PROBE=rec["probe_evidence_sha256"])
        self.record = dict(self.consumer.tr)
        self.blobs["/git/blobs/"+rec["blob"]] = self.consumer.cipher
        self.bind()

    def route(self, cmd):
        self.assertEqual(cmd[:2], ["gh", "api"])
        self.assertTrue(cmd[2].startswith("repos/"+REPO))
        return cmd[2].removeprefix("repos/"+REPO)

    def response(self, cmd, **kwargs):
        route = self.route(cmd)
        if route == f"/contents/{PRODUCER}?ref={COMMIT}":
            return PRODUCER_BYTES
        if "sealed.py" in route:
            return consumer.OPENER
        return json.dumps(self.api[route]).encode()

    def download(self, cmd, stdout, **kwargs):
        route = self.route(cmd)
        expected = "application/vnd.github+json" if route == ART+"/zip" else "application/vnd.github.raw+json"
        self.assertEqual(cmd[3:], ["-H", "Accept: "+expected])
        stdout.write(self.data if route == ART+"/zip" else self.blobs[route])

    def execute(self, step="stage", **extra):
        # Each simulated dispatch gets a fresh runner. Readback keeps the staged files.
        if step == "stage":
            self.tmp = tempfile.TemporaryDirectory()
            self.addCleanup(self.tmp.cleanup)
            self.root = Path(self.tmp.name)
            self.env.update(RUNNER_TEMP=str(self.root), GITHUB_OUTPUT=str(self.root/"output"))
        else:
            (self.root/"received.zip").unlink(missing_ok=True)
        with patch.dict(os.environ, {**self.env, "STEP":step, **extra}, clear=True), \
                patch.object(subprocess, "check_output", self.response), \
                patch.object(subprocess, "run", self.download), patch.object(resource, "setrlimit"), \
                patch("time.time", return_value=NOW):
            if step == "readback":
                with patch("builtins.print") as receipt:
                    exec(CODE, {})
                    return json.loads(receipt.call_args.args[0])
            exec(CODE, {})

    def upload(self, changes=None):
        files = {p.name:p.read_bytes() for p in (self.root/"payload").iterdir()}
        self.data = transport({**files, **(changes or {})})
        self.env.update(ARTIFACT_ID="8", ARCHIVE_SHA=sha(self.data))
        outputs = dict(line.split("=", 1) for line in (self.root/"output").read_text().splitlines())
        self.assertEqual(outputs["path"], "payload" if self.env["MODE"] == "transfer-test" else "payload/sealed.gpg")
        name = outputs["name"]
        self.api[ART].update(name=name, digest="sha256:"+sha(self.data), size_in_bytes=len(self.data))

    def test_private_and_rejection_by_consumer(self):
        self.execute()
        self.upload()
        receipt = self.execute("readback")
        self.assertEqual(receipt["artifact_name"], "kurumi-transfer-test-7")
        self.assertEqual([x[1] for x in receipt["assets"]], ["probe.txt", "manifest.sha256"])
        self.api[""].update(visibility="public", private=False)
        self.api[RUN].update(status="completed", conclusion="success")
        with self.assertRaisesRegex(SystemExit, "unqualified run"):
            self.consumer.verify("preflight", dict(self.consumer.record, phase="check",
                                                    transfer_sha256=self.env["EXPECTED"]))

    def test_public_to_consumer(self):
        self.qualification()
        self.execute()
        self.upload()
        receipt = self.execute("readback")
        self.assertEqual([x[1] for x in receipt["assets"]], ["sealed.gpg"])
        self.assertEqual((self.root/"payload/sealed.gpg").read_bytes(), self.consumer.cipher)
        self.api[RUN].update(status="completed", conclusion="success")
        self.consumer.data = self.data
        record = dict(self.consumer.record, phase="check", transfer_sha256=receipt["transfer_sha256"],
                      transport_sha256=receipt["transport_sha256"])
        self.assertEqual(self.consumer.verify("preflight", record), {})

    def test_encrypted_pair_through_both_workflows(self):
        s = consumer.sealed
        cipher, key, meta = s.seal(self.consumer.files, {k:self.consumer.record[k] for k in ("commit","assets","expires")})
        self.qualification()
        self.record.update(meta, blob=s.blob_id(cipher))
        self.blobs["/git/blobs/"+self.record["blob"]] = cipher
        self.bind()
        self.execute()
        self.upload()
        receipt = self.execute("readback")
        self.api[RUN].update(status="completed", conclusion="success")
        self.consumer.data = self.data
        record = dict(self.consumer.record, **meta, blob=s.blob_id(cipher),
                      transfer_sha256=receipt["transfer_sha256"], transport_sha256=receipt["transport_sha256"])
        self.assertEqual(self.consumer.verify("preflight", record), {})
        staged = self.consumer.verify("sign", record)
        self.assertEqual(set(staged), {"sealed.py", "sealed.gpg"})
        self.assertEqual(s.unseal(staged["sealed.gpg"], key, record, s.LOCAL), self.consumer.files)
        exposed = self.data + s.canonical(receipt) + s.canonical(record)
        self.assertNotIn(key, exposed)
        self.assertNotIn(self.consumer.files["SHA256SUMS"], exposed)

    def test_sealed_test(self):
        cipher, key, record = consumer.sealed.seal(consumer.sealed.PROBE, {}, True)
        self.record.update(record, mode="sealed-test", blob=consumer.sealed.blob_id(cipher))
        self.env["MODE"] = "sealed-test"
        self.blobs["/git/blobs/"+self.record["blob"]] = cipher
        self.bind()
        self.execute()
        self.upload()
        receipt = self.execute("readback")
        self.assertEqual(receipt["artifact_name"], "kurumi-sealed-test-7")
        self.assertNotIn(key, self.data)
        self.assertNotIn(consumer.sealed.PROBE["probe.txt"], self.data)
        self.assertEqual(consumer.sealed.unseal(cipher, key, record, consumer.sealed.LOCAL, True),
                         consumer.sealed.PROBE)
        self.record.update(purpose="qualify")
        self.bind()
        with self.assertRaisesRegex(SystemExit,"sealed inputs"):
            self.execute()

    def test_dispatch_identity(self):
        self.execute(GITHUB_ACTOR="renamed", TRIGGER="renamed")
        for key in ("actor", "triggering_actor"):
            with patch.dict(self.api[RUN][key], id=5), self.assertRaisesRegex(SystemExit, "run"):
                self.execute()
        self.record["owner_id"] = "5"
        self.bind()
        with self.assertRaisesRegex(SystemExit, "dispatch"):
            self.execute(ACTOR_ID="5")

    def test_authority(self):
        for k, value in dict(GITHUB_ACTOR="other", TRIGGER="other", ACTOR_ID="5", EXPECTED="",
                             GITHUB_EVENT_NAME="push", GITHUB_RUN_ATTEMPT="2", GITHUB_REF="refs/heads/dev",
                             PRODUCER="", GITHUB_WORKFLOW_SHA="0"*40, MODE="qualify", REPO_ID="8").items():
            with self.subTest(k=k), self.assertRaisesRegex(SystemExit, "Rejected"):
                self.execute(**{k:value})
        for route, change in [("", dict(private=False, fork=True)), ("/actions/workflows/6", dict(id=5, state="disabled")),
                              (RUN, dict(head_branch="dev", head_sha="0"*40, workflow_id=9, run_attempt=2,
                                         display_title="other", head_repository=dict(id=5), actor=dict(id=5)))]:
            for k, v in change.items():
                with self.subTest(k=k), patch.dict(self.api[route], {k:v}), self.assertRaises(SystemExit):
                    self.execute()
        for fields in [dict(until=NOW), dict(until=NOW+3601), dict(producer_id=0), dict(draft_id=9)]:
            with patch.dict(self.record, fields), self.assertRaises(SystemExit):
                self.bind()
                self.execute()

    def test_http_diagnostic(self):
        self.execute()
        self.upload()
        error = subprocess.CalledProcessError(1, ["gh"], stderr=b"gh: private detail (HTTP 415) extra")
        with patch.object(self, "download", side_effect=error), self.assertRaises(SystemExit) as caught:
            self.execute("readback")
        self.assertEqual(str(caught.exception), "Rejected: artifact ZIP download (HTTP 415)")

    def test_readback(self):
        self.execute()
        self.upload()
        for k, v in dict(expired=True, expires_at="2020-01-01T00:00:00Z", name="other", id=4,
                         digest="changed", size_in_bytes=0).items():
            with self.subTest(k=k), patch.dict(self.api[ART], {k:v}), self.assertRaises(SystemExit):
                self.execute("readback")
        with patch.dict(self.api[ART]["workflow_run"], id=4), self.assertRaises(SystemExit):
            self.execute("readback")
        self.data = bytes(len(self.data))
        with self.assertRaisesRegex(SystemExit, "download"):
            self.execute("readback")
        for change in [{"../x":b"extra"}, {"manifest.sha256":b"0"*76}, {"probe.txt":b"changed"}]:
            self.upload(change)
            with self.assertRaisesRegex(SystemExit, "ZIP"):
                self.execute("readback")

    def test_cipher_constraints(self):
        self.qualification()
        for change in [dict(PROTECTED="false"), dict(PROBE=""), dict(MODE="transfer-test")]:
            with self.assertRaises(SystemExit):
                self.execute(**change)
        with patch.dict(self.api["/git/ref/"+consumer.REF[5:]]["object"], sha="b"*40), self.assertRaises(SystemExit):
            self.execute()
        self.blobs["/git/blobs/"+self.record["blob"]] = b"changed"
        with self.assertRaisesRegex(SystemExit, "download"):
            self.execute()

    def test_missing_and_ambiguous(self):
        self.execute()
        (self.root/"payload"/"probe.txt").unlink()
        self.upload()
        with self.assertRaisesRegex(SystemExit, "ZIP inventory"):
            self.execute("readback")
        with patch.dict(self.api[RUN+"/artifacts"], total_count=2), self.assertRaisesRegex(SystemExit, "ambiguous"):
            self.execute("readback")
        with self.assertRaisesRegex(SystemExit, "outputs"):
            self.execute("readback", ARCHIVE_SHA="")

    def test_permissions(self):
        self.assertEqual([x.strip() for x in YML.splitlines() if "uses:" in x],
                         ["uses: actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9 # v7.0.2"])
        for forbidden in ("secrets.", "id-token", ": write", "cosign", "sigstore", "checkout@", "pull_request"):
            self.assertNotIn(forbidden, YML.lower())
        self.assertIn("permissions: {}", YML)
        self.assertIn("      actions: read\n      contents: read", YML)
        self.assertNotIn("${{", YML.split("python3 -I -", 1)[1].split("\n          PY\n")[0])


if __name__ == "__main__":
    unittest.main()
