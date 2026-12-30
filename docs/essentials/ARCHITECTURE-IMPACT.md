# Architecture Impact

## Compiler Pipeline (`crates/compiler`)
- **Lexer (`lexer.rs`):** Added `FString`, `SubAssign`, `MulAssign`, `DivAssign`, `DotDot`, `DotDotEq`, `While`, `Loop`, `For`, `In`, `Break`, `Continue`. Normal `"..."` string scanning is unchanged.
- **Parser (`parser.rs`):** Added `Syntax::FString(Vec<FPart>)`, `Syntax::While`, `Syntax::Loop`, `Syntax::For`, `Syntax::Break`, `Syntax::Continue`, `else if` desugaring to nested `Conditional` in a single-statement `Block`, and `Type(...)` calls for `str(...)`/`int(...)`.
- **Layout (`layout.rs`):** Added `builtin_name: Option<&'static str>` to `Layout` and `Field` so built-in structs (`IoError`, `ParseError`) share exact aggregate layout and GC width accounting.
- **Semantics (`semantic.rs`):** Added loop depth / break tracking (`K1011`, diverging `loop`), prelude function/type resolution, and compile-time `format` / `f"..."` checking.
- **Diagnostics (`diagnostic.rs`, `lib.rs`, `modules.rs`):** Added `Analysis::render_with` and `fallback_locations` for invalid UTF-8 / BOM / size limit `line:col` reporting.
- **MIR (`mir.rs`):**
  - Added `Op::Write`, `Op::Flush`, `Op::ReadLine`, `Op::Input`, `Op::ToStr`, `Op::ParseInt`, `Op::ToInt`, and `Exit::Fail(Local, Span)`.
  - Upgraded `Function::validate` and `Function::root_plan` to fixed-point CFG analyses supporting loop back-edges while rejecting jumps to entry block `0`.
  - Lazy `break` and `continue` target block creation ensures zero unreachable MIR blocks.

## Native Backend & Support Runtime (`crates/native`)
- **Cranelift (`crates/native/src/lib.rs`):**
  - Added `allocate_managed_slot` and `emit_static_str_into_slot` for constructing `Result<..., IoError | ParseError>` payloads directly inside registered root slots.
  - Lowered all new MIR ops and `Exit::Fail`.
- **C Support (`crates/native/src/support.c`):**
  - Added private `kr_*_v1` helpers: `kr_print_int_v1`, `kr_print_bool_v1`, `kr_write_bytes_v1`, `kr_write_int_v1`, `kr_write_bool_v1`, `kr_flush_v1`, `kr_int_str_len_v1`, `kr_int_to_str_v1`, `kr_parse_int_v1`, `kr_read_line_v1`, `kr_copy_free_v1`, `kr_fail_msg_v1`, plus E4 float/math helpers and E5 `kr_list_*_v1` / `kr_str_*_v1` helpers.
  - **GC-traced `List<T>` representation (zero `crates/runtime` ABI changes):** `List<T>` has width `[0, 1]` (single managed root word). Its heap header is a 3-slot `kr_alloc_refs_v1` object: `slots[0]` = 16-byte `meta` (`{len, cap}`), `slots[1]` = scalar buffer (`kr_alloc_v1`, `cap * sw * 8` bytes), `slots[2]` = managed ref buffer (`kr_alloc_refs_v1`, `cap * mw` GC-traced pointers).
  - **List reference/aliasing semantics:** `List<T>` is a GC-managed reference handle (like Python `list` / Java `ArrayList`): assigning `let b = a` aliases the same underlying list header, while mutating methods (`push`, `pop`, `insert`, `remove`, `clear`, `xs[i] = v`) require a mutable `var` binding at the call site.
  - **Tuple layout:** Structural `Tuple(Vec<Type>)` uses the exact same split scalar/managed layout (`[scalar_words, managed_words]`) and SysV/aggregate ABI as structs; zero heap allocation for value tuples.
  - No changes to `crates/runtime` GC ABI (`kr_runtime_v1`, `kr_enter_v1`, `kr_leave_v1`, `kr_alloc_v1`, `kr_alloc_refs_v1`, `kr_detach_v1`).

## Long-Term Compatibility
- **Generics & Enums:** `Option<T>`, `Result<T, E>`, `expect`, and `unwrap_or` operate purely on existing canonical tagged layouts without introducing incompatible ad-hoc representations.
- **Iterators:** `for i in start..end` can be generalized to an iterator protocol without breaking integer range syntax.
- **Stdlib & Native Bridge:** All new C symbols remain private `kr_*_v1` internal ABI; no Rust ABI is exposed.
