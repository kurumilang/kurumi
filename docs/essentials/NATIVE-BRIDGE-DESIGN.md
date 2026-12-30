# Kurumi Native Bridge — Architectural Preparation Note

> Design preparation document for future Rust Native Bridge integration. No FFI or unsafe user-facing pointer surface has been added in this sprint.

## Core Principles
1. **Versioned C-ABI Boundary (No Rust ABI Exposure):** Native extensions communicate exclusively through a versioned `extern "C"` ABI (`kr_bridge_v1`), never exposing unstable Rust `repr(Rust)` layouts.
2. **Opaque Managed Handles & Explicit GC Rooting:** Native code never receives raw unrooted GC heap pointers across safepoints. Managed objects cross the boundary via `KrHandle` entries registered in a local `Frame` (`kr_enter_v1` / `kr_leave_v1`).
3. **Zero-Copy Read Views & Copy-On-Allocate Writes:** Read-only `str` slices pass `(const uint8_t *ptr, uint64_t len)` strictly within leaf calls that cannot trigger GC. Allocating returns use `kr_alloc_v1` / `kr_alloc_refs_v1` into caller-provided root slots.
4. **Panic & Error Isolation:** Rust bridge crates MUST compile with `catch_unwind` or `panic=abort` at every `extern "C"` boundary; panics never unwind across C/Cranelift frames. Recoverable errors map cleanly to `Result<T, IoError>` or a versioned `KrBridgeError` status code.
5. **Selective Linking & Thread Safety:** Only imported bridge libraries are linked (`-Wl,--gc-sections` + `-ffunction-sections`). The current Kurumi GC runtime is single-threaded per `Context`; future async/multithreaded bridges must marshal results back onto the owning `Context` thread before touching managed roots.
