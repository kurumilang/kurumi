"""Exercise only the inline read-only verifier, with synthetic API and ZIP data."""
import io
import json
import os
from pathlib import Path
import resource
import subprocess
import tempfile
import textwrap
import unittest
from unittest.mock import patch
import zipfile

from package import package, H
from prepare import CHALLENGE, ISSUER, SIGNER, TARGET, V, M, sha

WORKFLOW = (Path(__file__).resolve().parents[2] / ".github/workflows/release.yml").read_bytes()
CODE = compile(textwrap.dedent(WORKFLOW.decode().split("python3 -I - <<'PY'\n")[1]
                               .split("\n          PY\n")[0]), "release preflight", "exec")
REPO = "kurumilang/kurumi"
COMMIT = "a" * 40
REF = "refs/tags/v" + V
PRODUCER = ".github/workflows/qualify.yml"
PRODUCER_BYTES = (Path(__file__).resolve().parents[2] / PRODUCER).read_bytes()
ROLES = "descriptor bootstrap manager source binary checksums helper helper-metadata launcher".split()


def transport(files):
    stream = io.BytesIO()
    with zipfile.ZipFile(stream, "w") as z:
        for name, data in files.items():
            z.writestr(name, data)
    return stream.getvalue()


class Workflow(unittest.TestCase):
    def setUp(self):
        self.source = dict(phase="probe", repository=REPO, repository_id="1505778230", owner_id="283932871",
                           commit=COMMIT, tree="b"*40, ref=REF, tag_oid=COMMIT,
                           workflow_sha256=sha(WORKFLOW), signer=SIGNER, issuer=ISSUER,
                           expires=2_000_000_000)
        self.files = package(COMMIT, 1, self.source["expires"],
                             {"kurumiup": b"manager", "kurumi-manual": b"helper",
                              "kurumi-launch": b"launcher"}, b"script",
                             {"source": {"Cargo.lock": b"lock"}, "binary": {"bin/kurumi": b"elf"}})
        self.record = dict(self.source, phase="sign", run_id=7, artifact_id=8, attempt=1,
                           producer_id=6, producer_path=PRODUCER, producer_sha256=sha(PRODUCER_BYTES),
                           artifact_name=f"kurumi-{V}-{TARGET}-receipt",
                           draft_id=9, asset_ids=list(range(10,19)), until=1_900_000_600, recipe_sha256="c"*64,
                           evidence_sha256="d"*64, probe_evidence_sha256="e"*64,
                           compiler=V, manager=M, target=TARGET,
                           assets=[[role, k, len(v), sha(v)]
                                   for role, (k, v) in zip(ROLES, self.files.items(), strict=True)])
        tr = {k:self.record[k] for k in ("repository", "repository_id", "owner_id", "commit",
              "producer_id", "producer_path", "producer_sha256", "until", "assets", "asset_ids",
              "draft_id", "expires", "recipe_sha256", "evidence_sha256", "probe_evidence_sha256", "tag_oid")}
        digest = sha(json.dumps(dict(tr, mode="qualify"), sort_keys=True, separators=(",", ":")).encode())
        self.data = transport({"receipt.txt": f"kurumi-draft-v1 7 {digest}\n".encode()})
        self.record.update(transfer_sha256=digest, transport_sha256=sha(self.data))
        assets = [dict(id=i, name=n, digest="sha256:"+sha(b), size=len(b),
                       state="uploaded", uploader=dict(id=283932871))
                  for i, (n,b) in enumerate(self.files.items(), 10)]
        self.api = {
            "/releases/9": dict(id=9, draft=True, published_at=None, author=dict(id=283932871),
                                 tag_name="v"+V, assets=assets),
            "": dict(visibility="public", private=False, fork=False, full_name=REPO, id=1505778230, owner=dict(id=371901110)),
            "/git/ref/"+REF[5:]: dict(object=dict(sha=COMMIT, type="commit")),
            "/branches/main": dict(protected=True, commit=dict(sha=COMMIT)),
            "/git/commits/"+COMMIT: dict(tree=dict(sha=self.source["tree"])),
            "/actions/runs/3": dict(id=3, run_attempt=1, actor=dict(id=283932871),
                                    triggering_actor=dict(id=283932871)),
            "/actions/workflows/6": dict(id=6, state="active", path=PRODUCER),
            "/actions/runs/7": dict(id=7, display_title="Kurumi qualify "+digest, workflow_id=6, path=PRODUCER,
                                     actor=dict(id=283932871), triggering_actor=dict(id=283932871),
                                     repository=dict(id=1505778230), head_repository=dict(id=1505778230),
                                     head_sha=COMMIT, head_branch="main", event="workflow_dispatch",
                                     run_attempt=1, status="completed", conclusion="success"),
            "/actions/runs/7/artifacts": dict(total_count=1, artifacts=[dict(id=8)]),
            "/actions/artifacts/8": dict(id=8, expires_at="2033-01-01T00:00:00Z", name=self.record["artifact_name"], expired=False,
                workflow_run=dict(id=7, repository_id=1505778230, head_repository_id=1505778230,
                                  head_branch="main", head_sha=COMMIT),
                digest="sha256:"+sha(self.data), size_in_bytes=len(self.data))
        }

    def response(self, cmd, **kwargs):
        route = cmd[2].removeprefix("repos/"+REPO)
        if route.startswith("/actions/") and route != "/actions/runs/3":
            self.assertNotEqual(os.environ["PHASE"], "probe")
        if route.startswith("/contents/"):
            return PRODUCER_BYTES if PRODUCER in route else WORKFLOW
        return json.dumps(self.api[route]).encode()

    def download(self, cmd, stdout, **kwargs):
        if "/releases/assets/" in cmd[2]:
            self.assertEqual(cmd[3:], ["-H", "Accept: application/octet-stream"])
            key = int(cmd[2].split("/")[-1])
            self.assertIn(key, self.record["asset_ids"])
            stdout.write(list(self.files.values())[key-10])
            return
        self.assertEqual(cmd[2], "repos/"+REPO+"/actions/artifacts/8/zip")
        self.assertEqual(cmd[3:], ["-H", "Accept: application/vnd.github+json"])
        stdout.write(self.data)

    def verify(self, job, record, **extra):
        raw = json.dumps(record, sort_keys=True, separators=(",", ":"))
        approval = "" if job == "preflight" else f"{job}:3:{sha(raw.encode())}"
        env = dict(GITHUB_REPOSITORY=REPO, GITHUB_SERVER_URL="https://github.com",
                   GITHUB_EVENT_NAME="workflow_dispatch", VISIBILITY="public", GITHUB_ACTOR="0xniri",
                   TRIGGER="0xniri", GITHUB_RUN_ATTEMPT="1", GITHUB_REF=REF, PROTECTED="true",
                   GITHUB_WORKFLOW_REF=SIGNER.removeprefix("https://github.com/"),
                   GITHUB_WORKFLOW_SHA=COMMIT, GITHUB_SHA=COMMIT, REPO_ID="1505778230", ACTOR_ID="283932871",
                   GITHUB_RUN_ID="3", TOKEN="", HOME="/nonexistent", PATH="/nonexistent",
                   GITHUB_JOB=job, RECORD=raw, PHASE=record["phase"], EXPECTED=sha(raw.encode()),
                   APPROVAL=approval, PRODUCER_DIGEST=sha(PRODUCER_BYTES), PROBE_DIGEST="e"*64)
        env.update(extra)
        with tempfile.TemporaryDirectory() as t, patch.dict(os.environ, dict(env, RUNNER_TEMP=t), clear=True), \
                patch.object(subprocess, "check_output", self.response), patch.object(subprocess, "run", self.download), \
                patch.object(resource, "setrlimit"), patch("time.time", return_value=1_900_000_000), patch("builtins.print"):
            try:
                exec(CODE, {})
            except SystemExit as exc:
                if exc.code != 0:
                    self.assertFalse(list(Path(t).iterdir()))
                    raise
            return {f.name: f.read_bytes() for f in Path(t).iterdir()}

    def test_staged_bytes(self):
        for record in (self.source, self.record, dict(self.record, phase="check")):
            self.assertEqual(self.verify("preflight", record), {})
        self.assertEqual(self.verify("probe", self.source), {"challenge": CHALLENGE})
        result = self.verify("sign", self.record)
        names = ("SHA256SUMS", H, H+".release.v1")
        self.assertEqual(result.pop("checked.sha256"),
                         "".join(f"{sha(self.files[n])}  {n}\n" for n in names).encode())
        self.assertEqual(result, {n:self.files[n] for n in names})

    def test_dispatch_identity(self):
        self.verify("preflight", self.source, GITHUB_ACTOR="renamed", TRIGGER="renamed")
        with self.assertRaisesRegex(SystemExit, "owner"):
            self.verify("preflight", dict(self.source, owner_id="5"), ACTOR_ID="5")
        for key in ("actor", "triggering_actor"):
            with patch.dict(self.api["/actions/runs/3"][key], id=5), self.assertRaisesRegex(SystemExit, "identity"):
                self.verify("preflight", self.source)

    def test_authorization(self):
        for key, value in dict(VISIBILITY="private", PROTECTED="false", GITHUB_RUN_ATTEMPT="2",
                               GITHUB_ACTOR="other", TRIGGER="other", APPROVAL="", EXPECTED="",
                               GITHUB_REF="refs/heads/main", GITHUB_WORKFLOW_SHA="0"*40).items():
            with self.subTest(key=key), self.assertRaisesRegex(SystemExit, "Rejected"):
                self.verify("probe", self.source, **{key:value})
        for key in ("issuer", "signer", "tree", "workflow_sha256", "commit"):
            with self.subTest(key=key), self.assertRaisesRegex(SystemExit, "Rejected"):
                self.verify("probe", dict(self.source, **{key:"wrong"}))
        with self.assertRaisesRegex(SystemExit, "environment-only"):
            self.verify("preflight", self.source, APPROVAL="wrong scope")
        for key in ("PROBE_DIGEST", "PRODUCER_DIGEST", "APPROVAL"):
            with self.subTest(key=key), self.assertRaisesRegex(SystemExit, "Rejected"):
                self.verify("sign", self.record, **{key:""})

    def test_wrong_producer_or_artifact(self):
        for route, changes in [
            ("", dict(private=True, fork=True)),
            ("/actions/workflows/6", dict(id=5, path="other", state="disabled")),
            ("/actions/runs/7", dict(display_title="Kurumi transfer-test "+"f"*64, workflow_id=5, path="other", head_sha="0"*40, event="pull_request",
                                     triggering_actor=dict(id=1), head_repository=dict(id=9),
                                     run_attempt=2, conclusion="failure")),
            ("/actions/runs/7/artifacts", dict(total_count=2, artifacts=[dict(id=9)])),
            ("/actions/artifacts/8", dict(expires_at="2020-01-01T00:00:00Z", name="kurumi-transfer-test-7", expired=True, digest="wrong", id=2)),
        ]:
            for key,value in changes.items():
                with self.subTest(route=route, key=key), patch.dict(self.api[route], {key:value}), \
                        self.assertRaisesRegex(SystemExit, "Rejected"):
                    self.verify("sign", self.record)

    def test_draft_binding(self):
        for fields in [dict(draft_id=10), dict(asset_ids=[10]*9), dict(until=1_900_000_000),
                       dict(evidence_sha256="a"*64), dict(asset_ids=list(range(11,20)))]:
            with self.subTest(fields=fields), self.assertRaisesRegex(SystemExit, "Rejected"):
                self.verify("sign", dict(self.record, **fields))
        draft = self.api["/releases/9"]
        for obj, changes in [(draft, dict(draft=False)), (draft, dict(author=dict(id=1))),
                             (draft["assets"][0], dict(state="new")), (draft["assets"][0], dict(id=99))]:
            with patch.dict(obj, changes), self.assertRaisesRegex(SystemExit, "Rejected"):
                self.verify("sign", self.record)
        with patch.dict(self.files, {H:b"replacement"}), self.assertRaisesRegex(SystemExit, "draft content"):
            self.verify("sign", self.record)

    def test_substitution(self):
        self.data = bytes(len(self.data))
        with self.assertRaisesRegex(SystemExit, "transport changed"):
            self.verify("sign", self.record)
        for changes in ({H:b"swapped"}, {"../other":b"extra"}):
            self.data = transport({**self.files, **changes})
            digest = sha(self.data)
            self.api["/actions/artifacts/8"].update(digest="sha256:"+digest, size_in_bytes=len(self.data))
            with self.assertRaisesRegex(SystemExit, "Rejected"):
                self.verify("sign", dict(self.record, transport_sha256=digest))


if __name__ == "__main__":
    unittest.main()
