"""Linux microbenchmarks. Run from a trusted development checkout."""
import contextlib
import http.client
import json
import os
from pathlib import Path
import platform
import shutil
import signal
import subprocess
import tempfile
from time import perf_counter_ns as clock

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
K = ROOT / "target/release/kurumi"
BRIDGE = ROOT / "target/release/libkurumi_http_bridge.so"
SQL = ROOT / "target/release/libkurumi_sqlite_bridge.so"


def run(*cmd):
    return subprocess.check_output(cmd, timeout=90, text=True).strip()


def ms(start):
    return (clock() - start) / 1e6


def timed(*cmd):
    start = clock()
    run(*cmd)
    return ms(start)


def startup(cmd):
    samples = []
    for _ in range(10):
        with tempfile.TemporaryFile() as out:
            start = clock()
            with subprocess.Popen(cmd, stdout=out) as child:
                _, status, stats = os.wait4(child.pid, 0)
                elapsed = ms(start)
                child.returncode = os.waitstatus_to_exitcode(status)
            out.seek(0)
            if child.returncode or out.read() != b"Hello, Kurumi!\n":
                raise ValueError("startup output")
            samples.append([elapsed, stats.ru_maxrss])
    return samples


def editors():
    with subprocess.Popen([K, "lsp"], stdin=subprocess.PIPE, stdout=subprocess.PIPE) as proc:
        def send(method, params, number=None):
            msg = dict(jsonrpc="2.0", method=method, params=params)
            if number is not None:
                msg["id"] = number
            body = json.dumps(msg).encode()
            proc.stdin.write(f"Content-Length: {len(body)}\r\n\r\n".encode() + body)
            proc.stdin.flush()
            while number is not None:
                length = int(proc.stdout.readline().split(b":")[1])
                if proc.stdout.readline() != b"\r\n":
                    raise ValueError("LSP header")
                reply = json.loads(proc.stdout.read(length))
                if reply.get("id") == number:
                    return reply["result"]
        send("initialize", {}, 1)
        send("initialized", {})
        uri = Path("hello.krm").resolve().as_uri()
        send("textDocument/didOpen", {"textDocument": dict(uri=uri, version=1,
             languageId="kurumi", text=Path("hello.krm").read_text())})
        samples = []
        for n in range(2, 52):
            start = clock()
            symbols = send("textDocument/documentSymbol", {"textDocument": {"uri": uri}}, n)
            samples.append(ms(start))
            if symbols[0]["name"] != "main":
                raise ValueError("LSP symbol")
        send("shutdown", {}, 52)
        send("exit", {})
        proc.stdin.close()
        if proc.wait(timeout=3):
            raise ValueError("LSP shutdown")
        return samples


@contextlib.contextmanager
def server(*cmd):
    with subprocess.Popen(cmd, stdout=subprocess.PIPE) as proc:
        try:
            yield int(proc.stdout.readline())
            if proc.wait(timeout=15):
                raise ValueError("server exit")
        finally:
            if proc.poll() is None:
                proc.kill()


def bench():
    result = dict(system=platform.platform(), compiler=run(K, "version"),
                  revision=run("git", "-C", ROOT, "rev-parse", "HEAD"))
    examples = ROOT / "examples/essentials"
    shutil.copy(examples / "01_hello.krm", "hello.krm")
    builds = []
    for _ in range(5):
        builds.append(timed(K, "build", "--release", "hello.krm"))
        Path("hello").rename("hello-bin")
    result.update(first_build_ms=builds[0], repeat_build_ms=builds[1:],
                  hello_bytes=Path("hello-bin").stat().st_size)
    commands = {"kurumi": ["./hello-bin"]}
    for lang, filename, program, build, command in [
        ("python", "hello.py", 'print("Hello, Kurumi!")', [], ["python3","hello.py"]),
        ("node", "hello.js", 'console.log("Hello, Kurumi!")', [], ["node","hello.js"]),
        ("rust", "hello.rs", 'fn main(){println!("Hello, Kurumi!");}',
         ["rustc","-O","hello.rs","-o","rs-hello"], ["./rs-hello"]),
        ("go", "hello.go", 'package main\nimport "fmt"\nfunc main(){fmt.Println("Hello, Kurumi!")}',
         ["go","build","-o","go-hello","hello.go"], ["./go-hello"])
    ]:
        Path(filename).write_text(program)
        if build:
            run(*build)
        commands[lang] = command
    result["versions"] = [run(*cmd) for cmd in (["python3","-V"],["node","-v"],["rustc","-V"],["go","version"])]
    result["startup_ms_peak_kib"] = {lang: startup(cmd) for lang,cmd in commands.items()}
    result["document_symbol_ms"] = editors()
    run("rustc", "--edition=2024", "-O", HERE / "heap.rs", "-o", "heap")
    result["allocate_keep_sweep_us"] = [list(map(int,row.split())) for row in run("./heap").splitlines()]
    shutil.copy(HERE / "async.krm", "jobs.krm")
    run(K, "build", "--release", "jobs.krm")
    total, elapsed = map(int, run("./jobs").split())
    if total != 99990000:
        raise ValueError("async checksum")
    result["yield_20000_jobs_ms"] = elapsed
    source = (examples / "30_benchmarks.krm").read_text()
    Path("collections.krm").write_text(source.replace("/tmp/kurumi_bench_16k.txt","bench.txt"))
    run(K, "build", "--release", "collections.krm")
    result["essentials"] = run("./collections").splitlines()
    result["offline_tree_ms"] = []
    with contextlib.chdir(ROOT / "examples/package_app"):
        for _ in range(10):
            result["offline_tree_ms"].append(timed(K, "tree", "--offline"))
    Path("src").mkdir()
    for name in ["server","store"]:
        shutil.copy(ROOT / f"examples/tasks/src/{name}.krm", "src")
    shutil.copy(HERE / "ws.krm", "src")
    Path("kurumi.toml").write_text('[package]\nname = "bench"\nentry = "src/server.krm"\n')
    for pkg in ["http","sqlite"]:
        run(K, "add", pkg, "--path", ROOT / "packages" / pkg)
    for name in ["server","ws"]:
        run(K,"build","--release",f"src/{name}.krm")
    times = []
    with server("src/server", BRIDGE, SQL, "benchmark.db", "50") as port:
        for _ in range(100):
            start = clock()
            conn = http.client.HTTPConnection("127.0.0.1", port, timeout=5)
            conn.request("GET","/tasks")
            reply = conn.getresponse()
            if reply.status != 200 or json.loads(reply.read()) != []:
                raise ValueError("GET /tasks")
            conn.close()
            times.append(ms(start))
    result["http_get_ms"] = times
    with server("src/ws", BRIDGE) as port:
        result["ws_echo_ms"] = json.loads(run("node", HERE / "echo.mjs", str(port)))
    for label in ("http_get","ws_echo"):
        values = result[label+"_ms"]
        if len(values) != 100:
            raise ValueError("incomplete measurements")
        result[label+"_per_second"] = len(values)*1000/sum(values)
    return result


if __name__ == "__main__":
    signal.alarm(240)
    with tempfile.TemporaryDirectory() as tmp, contextlib.chdir(tmp):
        print(json.dumps(bench()))
