# PA-E3 · Manager dependency review

Niri (@notniri) authorized only the two direct crates and eleven transitive names below for the independent manager workspace. [Inventory](dependencies.tsv) records exact versions, SHA-256, target reachability, SPDX expressions, license filenames and build script presence. The E3 lock SHA-256 was a85a01d355e70684df542caf5f7934658cd60b1a44200d65e58d54559dd3c1f2. F1 changes only the local package version. The Alpha lock SHA-256 is aa7e314f4e2ae3c1f6e03f58d01f09d00018be278f6840cf68ffb08a404bcc5a. Use --locked --offline. The compiler lock and PA-D notices are separate.

| Direct pin | Selected features | Purpose and risk |
|---|---|---|
| flate2 =1.1.11 | defaults off, rust_backend | Single gzip member, CRC and trailer verification. Bound compressed input, expanded output and member count. No native zlib. miniz_oxide brings its SIMD support. |
| rustix =1.1.6 | defaults off, std, fs, process | Standard file descriptor interoperability, Linux descriptor-relative operations, sealing, locking, no-replace rename and UID checks. Requires low-level syscall code in dependencies. Reject unsupported operations. |

Linux x86-64 GNU activates the two direct crates plus adler2, bitflags, cfg-if, crc32fast, linux-raw-sys, miniz_oxide and simd-adler32. errno, libc, windows-link and windows-sys are locked but inactive in this target graph. No proc macros. Active crc32fast and rustix run build scripts that probe toolchain capabilities. Review compiler inputs, native/assembly paths and build scripts again on any change. Target graph reachability alone cannot prove final static object membership.

All 13 locked archive checksums matched the local crate cache. Each archive provided license files and a manifest with an MIT option. Preserve copyright and permission notices when using that option. Reconcile actual linked objects, licenses and redistributed notices before shipping. PA-004 is open. No legal clearance, fresh advisory scan or independent upstream provenance claim. PA-001 requires current RustSec and OSV review at PA-F. An offline cache match alone gives no vulnerability assurance. Recheck transitive versions, features and build scripts before accepting any update.
