"""Only fixtures. No network, signing, real trust record or release build."""
import json
from pathlib import Path
import shutil
import subprocess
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

    def test_first_use_launcher(self):
        # A local ELF and a digest-checking stub exercise the shell, not Sigstore.
        script = f"kurumiup-{M}.sh"
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            verifier = root / "cosign"
            trusted = root / "trusted_root.json"
            trusted.write_bytes(b"local fixture")
            incoming = root / "incoming"
            incoming.mkdir()
            elf = incoming / "kurumi-launch"
            bundle = incoming / "kurumi-launch.sigstore.json"
            elf.write_bytes(Path("/usr/bin/echo").read_bytes())
            data = elf.read_bytes()
            verifier.write_text(f"""#!/bin/sh
set -eu
test "$(/usr/bin/cat trusted_root.json)" = 'local fixture'
case "$9" in
    SHA256SUMS.sigstore.json) file=SHA256SUMS ;;
    launcher.sigstore.json) file=/proc/self/fd/0 ;;
    *) exit 1 ;;
esac
test "$*" = "verify-blob --offline --new-bundle-format --timeout 20s --trusted-root trusted_root.json --bundle $9 --certificate-identity {SIGNER} --certificate-oidc-issuer {ISSUER} $file"
hash=$(/usr/bin/sha256sum < "$file")
test "${{hash%% *}}" = "$(/usr/bin/cat "$9")"
if test "$file" = /proc/self/fd/0; then
    # Replace the original just before execution.
    printf changed > '{elf}'
fi
""")
            verifier.chmod(0o700)
            src = Path(__file__).resolve().parents[1] / "kurumiup"
            (root / "src").mkdir()
            for name in ("bootstrap.sh", "src/policy.rs"):
                shutil.copyfile(src / name, root / name)
            render(root, C, 1, 4102444800)
            shell = (root / "bootstrap.sh").read_text()
            for old, new in [(COSIGN, sha(verifier.read_bytes())), (ROOT, sha(trusted.read_bytes())),
                             ("/usr/bin/cosign", str(verifier)), ("/etc/kurumiup/trusted_root.json", str(trusted))]:
                shell = shell.replace(old, new)
            payload = package(C, 1, 4102444800, {"kurumiup": b"unused", "kurumi-manual": b"other",
                              "kurumi-launch": data}, shell.encode(),
                              {"source": {"Cargo.lock": b"lock"}, "binary": {"bin/kurumi": b"elf"}})
            for name, body in list(payload.items())[:6]:
                (root / name).write_bytes(body)
            (root / "SHA256SUMS.sigstore.json").write_text(sha(payload["SHA256SUMS"]))

            def run():
                return subprocess.run(["/bin/sh", script, "--launch", str(incoming), str(root), "current"],
                                      env={"HOME": tmp, "PATH": "/usr/bin:/bin"}, cwd=root,
                                      capture_output=True, timeout=10)

            for wrong in (None, "invalid", sha(b"other"), sha(payload["SHA256SUMS"])):
                if wrong is not None:
                    bundle.write_text(wrong)
                result = run()
                self.assertEqual(result.returncode, 4)
                self.assertFalse(result.stdout)
            bundle.write_text(sha(data))
            elf.write_bytes(data[:-1] + bytes([data[-1] ^ 1]))
            self.assertEqual(run().returncode, 4)
            elf.write_bytes(data)
            result = run()
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stdout, f"{root} current\n".encode())
            self.assertEqual(elf.read_bytes(), b"changed")

    def test_offline_bundle_gate(self):
        import prepare
        from unittest.mock import patch
        import contextlib
        import io
        import test_workflow as w
        import sealed

        fixture = w.Workflow()
        fixture.setUp()
        probe = b"fixture only"
        tool, root = b"stub", b"test root"
        record = dict(fixture.record, probe_evidence_sha256=sha(probe))
        selection = dict(commit=C, workflow_sha256=sha(w.WORKFLOW), signer=SIGNER, issuer=ISSUER,
                         compiler=V, manager=M, target=TARGET, probe_sha256=sha(probe), not_before=1,
                         expires=record["expires"], cosign_sha256=sha(tool), root_sha256=sha(root))
        raw = sealed.canonical(selection)
        sign = sealed.canonical(record)

        def verify(cmd, cwd, **kwargs):
            name = cmd[-1]
            self.assertEqual(cmd, ["./cosign", "verify-blob", "--offline", "--new-bundle-format",
                                  "--trusted-root", "trusted_root.json", "--bundle", name+".sigstore.json",
                                  "--certificate-identity", SIGNER, "--certificate-oidc-issuer", ISSUER, name])
            self.assertTrue(kwargs["check"])
            if (cwd / cmd[7]).read_text() != sha((cwd / name).read_bytes()):
                raise subprocess.CalledProcessError(1, cmd)

        with tempfile.TemporaryDirectory() as tmp, patch.object(prepare, "check_source"), \
                patch.object(prepare, "source", side_effect=lambda _, n: w.WORKFLOW if n == prepare.WORKFLOW else w.OPENER), \
                patch.object(prepare, "COSIGN", sha(tool)), patch.object(prepare, "ROOT", sha(root)), \
                patch("time.time", return_value=1900000000), patch("subprocess.run", verify):
            evidence = Path(tmp)
            files, bundles = evidence / "payload", evidence / "bundles"
            files.mkdir()
            bundles.mkdir()
            for name, data in fixture.files.items():
                (files / name).write_bytes(data)
            for name in sealed.SIGNED:
                (bundles / (name+".sigstore.json")).write_text(sha(fixture.files[name]))
            for name, data in [("selection.json", raw), ("sign.json", sign), ("probe.sigstore.json", probe),
                               ("trusted_root.json", root), ("cosign", tool)]:
                (evidence / name).write_bytes(data)

            def gate():
                prepare.verify_bundles(C, sha(raw), sha(sign), evidence, files, bundles)

            log = io.StringIO()
            with contextlib.redirect_stdout(log):
                for name in sealed.SIGNED:
                    bundle = bundles / (name+".sigstore.json")
                    original = bundle.read_bytes()
                    bundle.unlink()
                    with self.assertRaises(ValueError):
                        gate()
                    for wrong in ("invalid", sha(fixture.files["release.v1"])):
                        bundle.write_text(wrong)
                        with self.assertRaises(subprocess.CalledProcessError):
                            gate()
                    bundle.write_bytes(original)
                (evidence / "trusted_root.json").write_bytes(b"other")
                with self.assertRaises(ValueError):
                    gate()
                (evidence / "trusted_root.json").write_bytes(root)
                self.assertFalse(log.getvalue())
                gate()
            self.assertEqual([row.split()[0] for row in log.getvalue().splitlines()], list(sealed.SIGNED))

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
            return package(C, epoch, 100, files, b"script\nlauncher_size=0\nlauncher_sha=''\n",
                           {"source": {"Cargo.lock": b"lock"}, "binary": {"bin/kurumi": b"elf"}})
        a, b = run(1), run(1)
        compare(a, b)
        self.assertEqual(len(a), 9)
        launcher = files["kurumi-launch"]
        self.assertIn(f"launcher_size={len(launcher)}\nlauncher_sha='{sha(launcher)}'".encode(),
                      a[f"kurumiup-{M}.sh"])
        files["kurumi-launch"] = b"replacement"
        changed = run(1)
        self.assertNotEqual(a["SHA256SUMS"], changed["SHA256SUMS"])
        self.assertEqual(a[H + ".release.v1"], changed[H + ".release.v1"])
        files["kurumi-launch"] = launcher
        self.assertIn(sha(files["kurumi-manual"]).encode(), a[H + ".release.v1"])
        self.assertEqual(len(a["SHA256SUMS"].splitlines()), 5)
        for bad in (run(2), dict(b, extra=b"x"), dict(b, **{H: b"other"})):
            with self.assertRaises(ValueError):
                compare(a, bad)


if __name__ == "__main__":
    unittest.main()
