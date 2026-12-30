# E5 Collections & String Operations — Architectural Design

> Status: Design proposal ready for implementation after E4 verification. No temporary type-checker workarounds.

## 1. Delivery Order & Dependencies

1. **Tuples (`(T0, T1, ...)`, `t.0`, `t.1`)** — Zero new runtime/GC primitives. Reuses existing `LayoutKind::Struct` split scalar/managed layout, projection, and aggregate ABI (`width[0] + width[1] <= 256`). Lexer already distinguishes `pair.0` from float literals (`1.5`).
2. **Fixed-Size Arrays (`Array<T, N>`, `[a, b, c]`, `get(a, i) -> Option<T>`, `len(a) -> int`)** — Inline value aggregate when `N * width(T) <= 256` words. Checked constant size `N`, homogeneous element type, bounds-checked indexing (`i < 0 || i >= N` returns `None`).
3. **Growable `List<T>` (`list_new()`, `push`, `pop`, `get`, `len`, `for x in xs`)** — Compiler-known parameterized container (just like `Option<T>` and `Result<T, E>` in `Checker::application`).
   - **GC Representation (Critical):**
     - `crates/runtime` already exposes `kr_alloc_v1` (byte/scalar buffer, `references = 0`) and `kr_alloc_refs_v1` (pointer buffer, `references = count` traced precisely by mark-and-sweep!).
     - A `List<T>` header holds `{ len: i64, cap: i64, scalars: *mut Header, refs: *mut Header }` (or a 2-word managed object referencing the backing buffers).
     - Elements are stored in split SoA backing buffers (`scalars` allocated with `kr_alloc_v1`, `refs` allocated with `kr_alloc_refs_v1`), matching Kurumi's exact split-layout aggregate model!
     - On `push` growth: allocate new backing buffer(s) into temporary root slots BEFORE copying and swapping, preserving original contents if OOM occurs. Clear removed slots on `pop` so dead roots are never retained.
   - **Alias / Mutability Boundary:** Follow value-like or explicit `var` receiver rules (`push(xs, v)` requires `var xs`); do not grant implicit shared mutable aliasing until ownership/borrowing rules are finalized.
4. **String Operations (`len`, `byte_len`, `is_empty`, `contains`, `starts_with`, `ends_with`, `trim`, `replace`, `split`, `join`)**
   - `len(s)` counts Unicode scalar values (`char` count); `byte_len(s)` returns UTF-8 byte length. Never conflate byte indices with scalar counts.
   - `split` / `join` depend on `List<str>`.
5. **`Map<K, V>` and `Set<K>`**
   - Start with `int` and `str` keys (prohibiting `f64` keys due to `NaN` equality semantics).
   - Require bounded collision resistance, deterministic iteration order, and full GC tracing of both key and value managed slots.

## 2. Generics & Iterator Compatibility
- Compiler-known parameterized containers (`Array<T, N>`, `List<T>`, `Map<K, V>`, `Set<K>`) follow the exact canonicalization pattern of `Option<T>` and `Result<T, E>` in `semantic.rs`, avoiding premature user-defined generics complexity while keeping syntax forward-compatible with L2 Generics and L3 Iterators.
- `for x in xs` lowers to indexed loop blocks over `0..len(xs)` for `Array`/`List`, keeping the backing collection rooted across every body call and safepoint.
