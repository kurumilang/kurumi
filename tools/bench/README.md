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

## Cross-language comparison

Run `compare.py` with the release CLI built from the same checkout. NASM may be supplied from a verified local package. This command saves all raw samples and expected checksums:

```sh
CARGO_BUILD_JOBS=2 cargo build --locked --offline --release -p kurumi
KURUMI_NASM=/absolute/path/to/nasm python3 -B tools/bench/compare.py \
  --repeats 9 --output /absolute/path/results.json
```

The six workloads are iterative Fibonacci modulo 1000000007, trial-division prime counting, deterministic insertion sort, row-major integer matrix multiplication, 20-field ASCII splitting, and repeated reads of the same 16 KiB file. Inputs come from command-line arguments or the runner-created file. Each result is checked against an independent Python oracle. All programs use the same algorithms and checksum contracts. String splitting uses each language's idiomatic tokenization, so allocation strategies differ; the result is useful as an API-level comparison, not a primitive-only CPU comparison. File I/O uses byte reads on all languages; page cache is left intact. Assembly is intentionally limited to Fibonacci and primality; its other workloads are explicitly unsupported.

Compilation is measured twice in a fresh temporary directory; the first and repeated samples are stored separately. For NASM the compile sample includes assembly and GCC linking. Python and Node have no native AOT compile row. `startup` is a separate process-wall measurement running only argument parsing and output. Algorithm time is measured inside the process and excludes process startup and output formatting. Kurumi's public monotonic clock has millisecond resolution, so its algorithm samples are quantized to 1000 microseconds. Peak RSS and child process-wall time are measured with the small C `measure.c` helper using `fork`, `execvp` and `wait4`. This avoids Python parent RSS being counted before `exec`. Runtime and startup each have nine raw samples by default; median, nearest-rank p95 and sample standard deviation are reported. Binary size is on-disk bytes for native builds. The JSON also records compiler versions, flags, source SHA-256, CPU model, governor, frequency, temperature, power profile and load before and after. OS caches are not flushed, and frequency and load may change during the run. The first compile is not a guaranteed cold filesystem cache measurement.

`--scale` is for quick source validation only; do not compare scaled results with full measurements. Keep the raw JSON, source files and exact CLI commit together. The older `run.py` includes Kurumi-specific async and protocol probes but is not an equivalent cross-language comparison.

The qualified NASM 3.02-1 package was downloaded from the signed Arch `extra` repository and verified with the installed Arch keyring before extraction into a temporary directory. Its package SHA-256 and signer are in [RESULTS.md](RESULTS.md). The benchmark never requires root installation. See [RESULTS.md](RESULTS.md) for the full table and `results/` for both raw runs.

[Performance Wave 1](WAVE1.md) documents the before and after runtime and allocation measurements.
