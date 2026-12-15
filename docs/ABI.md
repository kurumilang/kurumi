# Native interface proposal

The compiler and runtime share a private versioned contract. Public foreign bindings arrive later. Neither interface is frozen.

## Phase 4C managed values on Linux x86-64

The compiler links a matching private runtime. Rebuild the entire executable after an ABI change. A string argument or result is one header pointer. At offset 8 is the UTF-8 byte length (u64), at 16 the bytes. Literals copy from static data. Concatenation checks unsigned 64-bit byte-length addition before reserving a fresh leaf. Carry reports heap exhaustion at the operator with status 70 before any copy or result allocation. Reload both operands after allocation. The non-collecting `kr_copy_v1` copies disjoint output bytes without a callback between reservation and initialization. The two inputs may alias. Zero-length ranges need no access. Only print, copy and equality use temporary byte pointers.

The caller clears the result slot before a potentially collecting operation. A string output occupies a distinct registered slot. The callee loads its return value while rooted, leaves its frame and publishes on success without an intervening safepoint. Controlled failures pop the active frame once and leave caller output null. Entry failure never pops. Scalar results use untraced words.

`kr_alloc_refs_v1(context, frame, index, count)` reserves a zeroed reference array with the same publication rules as byte allocation. Each live edge must be null or a valid same-heap header pointer. `kr_collect_v1(context)` runs a synchronous collection. These internal entries support graph and stress fixtures. No source-level collections or public native bindings are exposed.

## Historical Phase 3B private ABI on Linux x86-64

The fixed C entry wrapper calls kr_main_v1 using System V AMD64. Private functions receive the context pointer first, flattened arguments and finally a result address. int is i64, bool is canonical 0/1 i8, unit has no payload, and str is an immutable pointer and u64 UTF-8 byte length. Literal data lasts for the life of the executable. A string result occupies two consecutive eight-byte words. All payloads are copied. The caller zeros 16 bytes for each call, checks the i32 status and reads only successful results. The C entry passes null for the unit result of main.

kr_print_v1 accepts the context, pointer, length and source byte offset. It writes exactly the specified bytes, LF and a flush. kr_equal_v1 compares equal-length byte sequences. kr_fail_v1 reports a failure once. No managed references, safepoints or public foreign bindings are present. These temporary symbols are internal.

## Phase 4B private runtime additions

The C wrapper now passes an opaque, thread-bound context through generated calls. System V AMD64 uses 64-bit counts, sizes and pointers, and signed 32-bit status. These symbols are private to the linked executable.

| Symbol and arguments | Contract |
|---|---|
| kr_runtime_v1(limit, entry) | Call a valid non-unwinding entry(context, null) synchronously. Return its status unless frames remain registered. Context and object addresses expire on exit. |
| kr_enter_v1(context, frame, count) | Supply distinct, writable, 8-byte aligned storage of 16 + 8 × count bytes, stable until leave. The runtime writes previous pointer and count, clears all slots, then links the frame. Maximum 16,384 slots. |
| kr_alloc_v1(context, frame, index, bytes, alignment) | Require a null slot in the top frame. Publish a header pointer there only after successful allocation. Exhaustion returns 70 with the slot still null. |
| kr_leave_v1(context, frame) | Pop exactly the current frame, restore its predecessor and clear the slots and link before releasing storage. |

Successful frame and allocation operations return 0. Detected invalid inputs return 71. A rejected occupied output is unchanged. Callers must stop on failure and unwind registered frames explicitly. Native callers guarantee valid storage capacity, provenance, lifetime, header integrity and non-aliasing during mutation. Address and count checks cannot establish those properties. The entry callback must never transfer context ownership or retain pointers. No public FFI or managed source calls are enabled.

Rust callers derive the frame pointer with `&raw mut` from the entire aligned allocation containing the header and all slots. Keep that allocation live and stationary through successful leave. While registered, including after a rejected leave, never access fields through the original storage, capture them by reference or create references to them for assertions. Even a read between calls through a separate access path can invalidate later raw writes.

Between synchronous ABI calls, inspect initialized fields only by copying values with raw reads derived from the registered pointer. Preserve pointer provenance, alignment and allocation bounds. The two-slot test reader requires exactly the test layout and cannot inspect a header-only frame. Resume ordinary field access only after successful removal. Copied pointers do not extend object lifetimes or register additional roots.

## Future managed contract on Linux x86-64

Use the platform C calling convention (System V AMD64). For private calls pass an explicit `RuntimeContext` pointer first and a caller-provided rooted result pointer last. Return a signed 32-bit status. Result slot lifecycle (KRM-007, Phase 3–4 gate): the caller must zero-initialize the rooted result slot to `null` before the call; status `0` writes a valid initialized result; any nonzero status leaves the result slot `null` (or explicitly cleared to `null`) and unreadable; caller cleanup clears dead slots or pops the frame. At every safepoint GC must observe only valid heap pointers or `null`. A language Result is a successful value even when its variant is Err. Root result storage as specified in the [memory model](MEMORY-MODEL.md). Require a versioned runtime symbol at link time.

For public bindings propose a versioned C function table with u32 major, minor and byte size. Reject incompatible majors or missing required entries before any call. Append optional entries guarded by size and minor. Use fixed-width scalars, u8 booleans validated as 0 or 1, opaque handles and pointers to C-layout records. Verify sizes, alignment, field offsets and calling convention against C fixtures for each target. Do not export Rust references, enums, slices, trait objects, futures or unwinding.

## Ownership and failures

- Borrowed buffers and strings pass a byte pointer plus `u64` length (UTF-8 without terminator requirements for strings) (KRM-012, Phase 4–7 gate). Handle `len == 0` **before** constructing any Rust slice (`slice::from_raw_parts`), returning an empty slice `&[]` directly even when `ptr` is null (preventing Rust UB on `(null, 0)`). For `len > 0`, reject null pointers, verify pointer alignment for the element type, check `len <= isize::MAX` and checked byte-size arithmetic without overflow, enforce configured allocation/buffer bounds and validate UTF-8 encoding before constructing a safe string. A valid address and allocation lifetime across the call remain unsafe caller obligations.
- Copy inputs before retention or suspension. Return owned buffers with an allocator-specific release function called exactly once. Never free foreign storage with a different allocator. Keep libraries loaded while any destructor, callback or buffer is outstanding.
- Foreign clients receive opaque generation-checked handles backed by registered roots. Retain before crossing a safepoint and release on the owner thread. Reject stale handles, retire exhausted generations and bound registration counts. No borrowed heap pointers in blocking calls. Initially forbid synchronous reentry.
- Callback registration owns context until unregister prevents new delivery and all in-flight invocations drain (KRM-013, Phase 6–7 gate). Unregister must transition registration state atomically and release runtime/heap locks before waiting for in-flight foreign callbacks to finish, preventing lock-order deadlocks during shutdown. Foreign threads enqueue copied events into bounded queues drained on the owner thread. Async start returns an operation ID; cancellation requests completion; late and duplicate completions for retired or unknown IDs are ignored idempotently so exactly one terminal event releases operation roots after delivery, even when cancellation races completion.
- Map documented native errors to typed results. Contain panics and foreign exceptions at every `extern "C"` export and callback trampoline (KRM-014, Phase 4–7 gate): wrap every Rust export and trampoline in `catch_unwind` when unwinding is enabled (poisoning affected state and returning a fatal status code) or build with an explicit `panic = abort` policy; never allow Rust unwinding across `extern "C"`. Foreign exceptions crossing `extern "C"` violate the ABI contract and are process-fatal. Never trust in-process native code as isolated. Only the current Linux private subset has [E-04 evidence](FEASIBILITY.md#phase-4d--verification-and-internal-e-04). Public bindings remain unverified.

Prefer explicitly linked bindings. Any future loader must verify allowed canonical locations, identity, target and ABI before dispatch. Keep raw imports unsafe. Safe Rust wrappers must prove ownership, aliasing, thread affinity and cleanup for every success and failure path. Revisit layout and dynamic loading per platform before expanding support.
