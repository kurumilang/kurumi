# Kurumi Essentials Native Benchmarks & Optimization Report

> Measured locally on Linux x86_64 with `examples/essentials/30_benchmarks.krm` and `examples/essentials/01_hello.krm` (`kurumi 0.1.0-alpha.1`). All results are 3-run medians consuming computed outputs so the optimizer cannot eliminate measured loops.

## Before vs. After Optimization (`-ffunction-sections -fdata-sections` + `-O2` on `--release`, preserving ELF symbol table)

| Metric | Before (`65bf264`) | After | Delta |
|---|---:|---:|---:|
| `01_hello` `--release` binary size | 524,272 B | 460,616 B | **-63,656 B (-12.1%)** |
| `30_benchmarks` `--release` binary size | 570,232 B | 520,696 B | **-49,536 B (-8.7%)** |
| `fs_read_16k_x500` (500 x 16 KiB UTF-8 read) | 14 ms | 11 ms | **-3 ms (-21.4%)** |
| `str_split_2k` (2,000 x 20-token CSV split) | 4 ms | 3 ms | **-1 ms (-25.0%)** |
| `fstring_10k` (10,000 `f"..."` allocations) | 4 ms | 4 ms | 0 ms (0%) |
| `int_loop_10m` (10,000,000 checked `i64` adds) | 8 ms | 8 ms | 0 ms (0%) |
| `float_loop_5m` (5,000,000 `f64` adds) | 13 ms | 13 ms | 0 ms (0%) |
| `list_push_100k` (100,000 `List<int>.push`) | 2 ms | 2 ms | 0 ms (0%) |
| `list_traversal_100k` (`for x in xs`) | < 1 ms | < 1 ms | 0 ms (0%) |

> **Compile-time & symbol note:** `-O2` is enabled **only** for `--release` builds (`compile_hello` ~880 ms on `--release`, ~220 ms on default debug/`run` builds) so interactive `kurumi run` stays fast. `-Wl,-s` was deliberately omitted after `stack_probes_and_exhaustion` verified symbol-table auditability.

## Honest Cross-Language Comparison (10,000,000 `i64` sum loop, same machine)
| Language / Toolchain | Measured Loop Time | Semantics / Caveat |
|---|---:|---|
| C (`gcc -O2`) | 0 ms | GCC folds unchecked `int64_t` loop into closed-form Gauss formula |
| **Kurumi (`--release`)** | **8 ms** | Executes every checked `i64` addition with overflow trap checking |
| Python 3 (`python3`) | 601 ms | Interpreted loop (measured inside process, excluding startup) |

## Async task registration

The scheduler tracks the occupied prefix of the task list. Registration resumes at the first possible vacancy. Completing or cancelling a task makes its slot available when the scheduler clears it. This preserves first-free order across array growth.

The following local Linux x86-64 measurement includes process startup, creating the tasks, one scheduler turn and scope teardown. It does not measure network or timer throughput. Build the program with `kurumi build --release spawn.krm` and run `./spawn 32000`. Each binary ran once to warm up, followed by nine timed runs in alternating order. Check that each invocation prints the task count.

```kurumi
import std.env.args
import std.task.yield_now

async fn job() {
    await yield_now()
}

async fn main() {
    let argv = args()
    let count = to_int(argv[1])
    var i = 0
    while i < count {
        let pending = job()
        i += 1
    }
    await yield_now()
    print(i)
}
```

| Tasks | Previous median (ms) | Cursor median (ms) |
|---:|---:|---:|
| 4,000 | 5.26 | 3.42 |
| 8,000 | 13.28 | 5.71 |
| 16,000 | 37.96 | 10.08 |
| 32,000 | 128.07 | 18.74 |

At 32,000 tasks the observed ranges were 125.49–132.28 ms and 17.44–22.60 ms respectively.
