# Performance Wave 1

The [raw runs](results/wave1) record the baseline, earlier GC alone, earlier GC with split reservation, and the final candidate with scalar collection access. Each timing cell is the median / nearest-rank p95 of 21 interleaved samples. All checksums passed. RSS is the highest wait4 sample for each workload. Allocation counts come from separate profiler runs. The benchmark uses the existing nanosecond monotonic clock. Startup is process wall time. The other rows report program-internal time.

| Profile and workload | Before ms | After ms | Peak RSS before MiB | Peak RSS after MiB | GC allocations before | GC allocations after |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| debug/startup | 0.941 / 1.368 | 0.820 / 1.326 | 2.48 | 2.50 | 9 | 9 |
| debug/fib | 5.928 / 7.013 | 5.970 / 7.070 | 2.43 | 2.41 | 14 | 14 |
| debug/prime | 1.110 / 2.017 | 1.290 / 1.881 | 2.41 | 2.45 | 15 | 15 |
| debug/sort | 38.789 / 41.547 | 31.185 / 33.294 | 2.54 | 2.54 | 29 | 29 |
| debug/matrix | 5.733 / 7.359 | 5.543 / 6.568 | 2.56 | 2.50 | 31 | 31 |
| debug/string | 196.147 / 211.218 | 157.727 / 159.940 | 144.39 | 24.93 | 2,700,019 | 2,400,019 |
| debug/file | 6.262 / 7.078 | 6.165 / 7.160 | 10.40 | 10.45 | 1,021 | 1,021 |
| debug/list_index | 15.357 / 16.935 | 12.860 / 14.219 | 2.40 | 2.39 | 22 | 22 |
| debug/array_index | 16.327 / 17.258 | 12.612 / 13.555 | 2.42 | 2.40 | 23 | 23 |
| release/startup | 0.866 / 1.339 | 1.093 / 1.399 | 2.49 | 2.45 | 9 | 9 |
| release/fib | 5.898 / 6.674 | 5.975 / 6.834 | 2.40 | 2.41 | 14 | 14 |
| release/prime | 1.010 / 1.647 | 1.093 / 1.856 | 2.44 | 2.41 | 15 | 15 |
| release/sort | 20.098 / 20.478 | 8.191 / 9.238 | 2.48 | 2.57 | 29 | 29 |
| release/matrix | 3.800 / 4.836 | 1.985 / 3.090 | 2.52 | 2.50 | 31 | 31 |
| release/string | 171.851 / 180.417 | 139.909 / 144.248 | 144.49 | 22.88 | 2,700,019 | 2,400,019 |
| release/file | 6.711 / 7.552 | 6.478 / 7.660 | 10.39 | 10.38 | 1,021 | 1,021 |
| release/list_index | 8.980 / 9.382 | 3.670 / 4.534 | 2.41 | 2.41 | 22 | 22 |
| release/array_index | 8.694 / 9.773 | 3.904 / 5.497 | 2.35 | 2.38 | 23 | 23 |

## Release string GC profile

| Metric | Baseline | GC only | Final |
| --- | ---: | ---: | ---: |
| Peak charged heap (MiB) | 64.00 | 8.00 | 8.00 |
| Record vector capacity (MiB) | 80 | 10 | 20 |
| Collections | 1 | 13 | 8 |
| Objects reclaimed by GC | 1,617,799 | 2,628,922 | 2,141,749 |
| Retained objects at last sweep | 9 | 1 | 22 |
| Retained bytes at last sweep | 296 | 56 | 736 |
| Total time in GC (ms, profiled run) | 59.62 | 81.67 | 65.55 |

## Profiles

The release split loop made 2,700,019 allocations, reached the 64 MiB charged heap limit and held about 1.62 million object records. The record vector capacity alone was 80 MiB. The collector swept about 1.62 million objects and retained nine objects totaling 296 bytes at the first sweep. This explains the transient RSS in this workload. RSS also includes allocator and process overhead. No persistent retention appeared at that sweep. Other allocation patterns were outside this check.

With earlier GC alone, median RSS fell from 143.5 MiB to 20.9 MiB. Total collection work increased in the sampled run. The hard 64 MiB limit remains. The final split reserves traced reference storage once and reuses the immutable input when there is no match. It preserves empty fields, non-overlapping delimiter matches and UTF-8 behavior. Release split used 300,000 fewer allocations and ran about 19% faster by median.

List and Array index probes perform one read and one write through a runtime-computed index per iteration. Both lower to checked list operations. The scalar path checks the index and copies one word. Composite and reference values continue through the generic path. The probes measure the whole access operation including loop work. Bounds check time was not isolated.

The file syscall summary counts 2,002 reads and 503 opens for 500 file reads including process initialization. The runtime grows a temporary native buffer and copies the result into a managed Bytes object. The profile tracks managed allocations only. File timings varied across samples, and this wave leaves the implementation unchanged.

CPU frequency and temperature varied. The JSON records the host at both ends of each run.

## Reproduce

Build the profiled baseline at 91d10e3, the GC-only stage at b576b76 and the GC plus split stage at f6ef991. The final stage adds the scalar collection path. Build each CLI with Cargo using release mode, locked dependencies and two build jobs. Run the benchmark from the final checkout against those binaries.

    python3 -B tools/bench/wave1.py --repeats 21 --output comparison.json BEFORE_CLI AFTER_CLI

Set KURUMI_GC_PROFILE=1 on a generated executable for one summary on stderr after the entry point returns. The counters record charged object bytes, object count and record capacity. Swept values are totals over successful collections, retained values describe the last successful collection, and exit values describe the heap just before teardown. The summary does not force an extra collection.
