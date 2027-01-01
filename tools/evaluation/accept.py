"""Internal acceptance checks. Run through run.py inside the namespace."""
import http.client
import json
from pathlib import Path
import re
import shutil
import subprocess
import sys
import time

SQL = "/libkurumi_sqlite_bridge.so"
HTTP = "/libkurumi_http_bridge.so"
DISCORD = "/libkurumi_discord_bridge.so"
DB = "test.sqlite"
TITLE = "İpek's \"task\"; DROP TABLE tasks; --"
REPORT = {"compile": False, "runtime": False, "api": False, "scenario_checks": False}


def require(value):
    if not value:
        raise ValueError("acceptance mismatch")


def command(*args, expect_success=True):
    with open("output", "w+b") as out:
        result = subprocess.run(args, timeout=12, stdout=out, stderr=subprocess.DEVNULL)
        require((result.returncode == 0) == expect_success)
        require(out.tell() < 65536)
        out.seek(0)
        return out.read().decode().strip()


def rest():
    with subprocess.Popen(["src/main", HTTP, SQL, DB, "2"], stdout=subprocess.PIPE,
                          stderr=subprocess.DEVNULL) as child:
        try:
            port = int(child.stdout.readline(16))
            for method, title, media, status in [
                ("POST", TITLE, "text/plain", 415), ("POST", " ", "application/json", 400),
                ("POST", TITLE, "application/json", 201), ("GET", "", "application/json", 200)
            ]:
                connection = http.client.HTTPConnection("127.0.0.1", port, timeout=3)
                try:
                    body = json.dumps({"title": title}, ensure_ascii=False).encode() if method == "POST" else None
                    connection.request(method, "/tasks", body, {"Content-Type": media})
                    reply = connection.getresponse()
                    require(reply.status == status)
                    payload = reply.read(65536)
                    if method == "GET":
                        require([row["title"] for row in json.loads(payload)] == [TITLE])
                finally:
                    connection.close()
            require(child.wait(timeout=5) == 0)
        finally:
            if child.poll() is None:
                child.kill()


def evaluate(task):
    shutil.copytree("/input", "src")
    source = "\n".join(p.read_text() for p in Path("src").glob("*.krm"))
    packages, required = {
        "cli": ([], ["std.args.parse_args", "std.log.record"]),
        "database": (["sqlite"], ["Database.open", ".exec(", ".close(", "?"]),
        "rest": (["http", "sqlite"], ["HttpServer.bind", ".poll_async(", ".close("]),
        "moderation": (["discord","botkit"], [".timeout(", ".can_timeout", ".user(", ".defer(", ".reply_ephemeral("]),
        "tickets": (["discord","botkit","sqlite"], [".subcommand(", ".reply_ephemeral(", "Database.open", ".close("]),
        "package": (["pricing"], ["pricing.tax.total_cents", "total_cents("])
    }[task]
    require(not re.search(r"std\.(process|bridge)|connect_live|start_gateway|DISCORD_TOKEN", source))
    require(all(item in source for item in required))
    REPORT["api"] = True
    Path("kurumi.toml").write_text('[package]\nname = "candidate"\n')
    for package in packages:
        path = {"pricing": "/pricing", "botkit": "/examples/discord/botkit"}.get(package, "/packages/" + package)
        if package == "pricing":
            shutil.copytree(path, "pricing")
            path = "pricing"
        command("/kurumi", "add", package, "--path", path)
    start = time.monotonic()
    command("/kurumi", "build", "--offline")
    REPORT.update(compile=True, compile_seconds=round(time.monotonic() - start, 3))
    if task == "cli":
        for option, name in [([], "Kurumi"), (["--name=" + TITLE], TITLE)]:
            require(json.loads(command("src/main", *option)) ==
                    {"level": "info", "event": "greeting", "message": "Hello, " + name})
        require(json.loads(command("src/main", "--name=a", "--name=b"))["level"] == "error")
    elif task == "database":
        for title in ["one", TITLE]:
            command("src/main", SQL, DB, title)
        require([row["title"] for row in json.loads(command("src/main", SQL, DB))] == ["one", TITLE])
    elif task == "rest":
        rest()
    elif task == "moderation":
        require(command("src/main", DISCORD) == "denied\nmuted\n2")
    elif task == "tickets":
        require(command("src/main", DISCORD, SQL, DB) == "opened\nnot found\nclosed\n3")
        require(Path(DB).stat().st_size > 0)
    else:
        require(command("src/main") == "1559")
        command("/kurumi", "check", "--offline")
        with open("pricing/src/pricing/tax.krm", "a") as file:
            file.write("\n// changed\n")
        command("/kurumi", "check", "--offline", expect_success=False)
    REPORT.update(runtime=True, scenario_checks=True)


if __name__ == "__main__":
    try:
        evaluate(sys.argv[1])
    except Exception as exc:
        REPORT["failure"] = type(exc).__name__
        raise
    finally:
        print(json.dumps(REPORT))
