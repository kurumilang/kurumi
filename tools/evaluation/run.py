"""Evaluate reviewed Kurumi sources inside a disposable Linux namespace."""
import argparse
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
import time

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
TASKS = json.loads((HERE / "tasks.json").read_text())


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("task", choices=TASKS)
    cli.add_argument("--reviewed-source", type=Path)
    cli.add_argument("--author-seconds", type=float)
    cli.add_argument("--tokens", type=int)
    args = cli.parse_args()
    if args.reviewed_source is None:
        print(json.dumps(TASKS[args.task], indent=2))
        return
    if not (args.reviewed_source / "main.krm").is_file():
        cli.error("expected main.krm")
    started = time.monotonic()
    with tempfile.TemporaryDirectory() as tmp:
        source = Path(tmp)
        for index, path in enumerate(args.reviewed_source.glob("*.krm")):
            if (index >= 16 or path.is_symlink() or not path.is_file()
                    or not path.stem.isidentifier() or path.stat().st_size > 65536
                    or path.stat().st_nlink != 1):
                cli.error("expected up to 16 regular, unlinked source files of at most 64 KiB")
            shutil.copyfile(path, source / path.name)
        cmd = ["/usr/bin/timeout", "-k", "2", "40", "/usr/bin/prlimit", "--as=2147483648",
               "--cpu=20", "--nofile=128", "--fsize=100663296", "--", "/usr/bin/bwrap",
               "--unshare-all", "--die-with-parent", "--new-session", "--ro-bind", "/usr", "/usr",
               "--symlink", "usr/lib", "/lib", "--symlink", "usr/lib", "/lib64", "--symlink",
               "usr/bin", "/bin", "--dev", "/dev", "--proc", "/proc", "--size", "268435456",
               "--tmpfs", "/tmp", "--chdir", "/tmp"]
        mounts = {source: "/input", HERE / "accept.py": "/accept.py",
                  ROOT / "packages": "/packages",
                  ROOT / "examples/package_app/pricing": "/pricing",
                  ROOT / "examples/discord/botkit": "/examples/discord/botkit"}
        for name in ["kurumi", "libkurumi_sqlite_bridge.so", "libkurumi_http_bridge.so",
                     "libkurumi_discord_bridge.so"]:
            mounts[ROOT / "target/debug" / name] = "/" + name
        for path, dest in mounts.items():
            cmd.extend(["--ro-bind", str(path.resolve(strict=True)), dest])
        cmd.extend(["--", "/usr/bin/python3", "-I", "/accept.py", args.task])
        result = subprocess.run(cmd, env={"PATH": "/usr/bin:/bin", "HOME": "/tmp"},
                                stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, timeout=45)
        report = json.loads(result.stdout) if result.stdout else {"failure": "runner"}
        report.update(task=args.task, passed=result.returncode == 0 and report.get("runtime") is True,
                      author_seconds=args.author_seconds, tokens=args.tokens,
                      evaluation_seconds=round(time.monotonic() - started, 3))
        print(json.dumps(report))
        raise SystemExit(0 if report["passed"] else 1)


if __name__ == "__main__":
    main()
