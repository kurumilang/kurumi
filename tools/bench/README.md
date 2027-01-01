# Local measurements

Use a trusted, clean Linux x86-64 checkout with Python 3.11+, Go, rustc, a C compiler and Node with global WebSocket support. Build the release CLI and bridges together.

```sh
cargo fetch --locked
CARGO_BUILD_JOBS=2 cargo build --locked --offline --release -p kurumi -p kurumi-http-bridge -p kurumi-sqlite-bridge
python3 tools/bench/run.py > measurements.json
```

Run on an otherwise idle machine. Record the CPU, power mode, memory, system load and tool versions. Compare raw samples across multiple runs. First build means an empty project output directory. The filesystem and compiler pages may already be cached. Repeat builds remove only the prior executable. No system cache is flushed.

The cross-language workload prints exactly one identical line, with output checked. Samples include process creation through exit in milliseconds and child peak RSS in KiB. Python and Node use their normal runtimes. Rust uses -O, Go uses its build defaults and Kurumi uses --release. This comparison measures startup including interpreter overhead. It does not measure equivalent code generation or long-running application throughput.

- Heap samples time allocation of 100,000 64-byte payloads, synchronous collection retaining every tenth object and collection of the remainder in microseconds. This uses the runtime heap source directly. It excludes native root enumeration.
- Async work launches 10,000 pairs of jobs with one yield each and validates their sum. The Essentials program reports its own collection and string timings in milliseconds.
- Offline package timing includes CLI startup, graph verification and tree rendering. LSP timing covers 50 document symbol requests on a single open document over stdio.
- HTTP samples use 100 serial loopback GETs against an empty SQLite task list, each on a new connection. WebSocket samples reuse one connection for 100 sequential 256-byte text echoes. Rates are calculated from the sum of measured round trips. Neither workload uses TLS. These rates exclude client setup between requests and do not predict concurrent production traffic.
