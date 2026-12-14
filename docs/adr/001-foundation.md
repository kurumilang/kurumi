# 001 · Native toolchain and Alpha foundation

**Status: Approved by Niri (@notniri) following Neon 4’s Phase 0 re-audit. Future verification gates remain open.**

Kurumi needs standalone executables and independent tooling. An interpreter or source translation cannot validate this path. The following foundation decisions are approved for the stated phases.

1. **Compiler toolchain:** Rust and Cranelift, initially targeting Linux x86-64. Keep language semantics independent of backend IR.
2. **Compilation model:** Native AOT object emission, PIE linking via system `cc` and a defined runtime contract (conditional on `E-01` and `KRM-015`).
3. **Default integer type:** `int` as an alias of signed `i64` on every target.
4. **Strings:** Immutable UTF-8 strings.
5. **Optional syntax:** `T?` as `Option<T>` (scheduled in Phase 5.5 before Phase 6 async networking).
6. **Arithmetic safety:** Checked integer overflow in both debug and release profiles, including `MIN / -1` and `MIN % -1` guards (`KRM-016`).
7. **Memory management:** Precise non-moving mark-and-sweep GC with explicit shadow stack, conditional on executable verification ([ADR 002](002-roots.md), `E-02`, `E-03`).
8. **Alpha runtime threading:** Single-heap-owner runtime for Alpha only, using explicit `RuntimeContext*` parameters to preserve a multicore migration path ([ADR 003](003-multicore-heaps.md), `KRM-009`).
9. **Workspace structure:** Separate compiler library and thin CLI crate; introduce additional crates or HIR only on concrete engineering need (`KRM-018`).
10. **Alpha scope:** Existing minimal Alpha scope (single-file core, basic stdout, `version`, `check`, `build`, `build --release`, `run`, `fmt`, MIT OR Apache-2.0).

Keep Discord in a separately versioned Twilight-based SDK (Phase 8). Schedule `Option`, `Result`, `?` error propagation, basic structs and multi-file modules (Phase 5.5) before Tokio-backed async networking (Phase 6). See the [roadmap](../ROADMAP.md).
