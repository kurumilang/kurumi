# Kurumi Async/Await Architecture Design

> Status: **Phase 2 (Compiler-Level `async fn` / `await` Stackless State-Machine Lowering)** is now implemented and verified natively!
> Phase 1 (`packages/async/src/task.krm` closure-based cooperative scheduler) remains available for closure-driven scheduling.

## Architecture Overview

1. **Syntax & Type System:**
   - `async fn foo(args...) -> R` has external callable return type `Task<R>` (`Type::Task(usize)`, `LayoutKind::Task`, width `[0, 1]`), while its body returns `R` and permits `await` expressions.
   - `await expr` requires `expr: Task<T>` inside an `async fn` and evaluates to `T`. Using `await` outside `async fn` is rejected at compile time (`K1001`).
   - `async fn main()` is supported natively: `crates/native` emits a `kr_main_v1` entry wrapper that allocates the root `Task<()>` inside a GC-rooted `Frame` and drives it with `kr_task_block_on_v1`.
   - `std.task.sleep(ms: int) -> Task<()>` and `std.task.yield_now() -> Task<()>` provide non-blocking monotonic timer and cooperative yield tasks.
   - `task.cancel() -> bool` and `task.is_done() -> bool` provide explicit task lifecycle control.

2. **GC-Traced `Task<T>` Heap Representation (Zero `crates/runtime` ABI Changes):**
   Each `Task<T>` is a 6-slot `kr_alloc_refs_v1(6)` GC object:
   - `ref[0]`: `meta` raw buffer (`state`, `poll_fn`, `due_ms`, `res_s`, `res_m`, `kind`).
   - `ref[1]`: `frame_scalars` raw buffer (scalar words of all suspended locals).
   - `ref[2]`: `frame_managed` ref array (**GC-traced** managed words of all suspended locals).
   - `ref[3]`: `res_scalars` raw buffer (completed scalar result words).
   - `ref[4]`: `res_managed` ref array (**GC-traced** completed managed result words).
   - `ref[5]`: `awaited_child` (`Task<U>` pointer or `NULL`, **GC-traced**).

3. **Stackless State-Machine Lowering (`crates/compiler/src/mir.rs`):**
   - Each `async fn` lowers to two MIR functions:
     - **Constructor** `f(args...) -> Task<R>`: allocates the `Task<R>`, stores initial arguments in `frame_scalars`/`frame_managed`, registers in the active single-threaded scheduler, and returns immediately without running the body.
     - **Poll State Machine** `f$poll(task: Task<R>) -> int`: dispatches on `Op::TaskState(task)` (`0 = start`, `1..K = resume after await k`), saves all locals to `frame_scalars`/`frame_managed` on suspension (`Op::TaskSave`), restores them on resume (`Op::TaskLoadLocal`), and on `return` / `?` propagation stores the result via `Op::TaskComplete` and clears `ref[1]`, `ref[2]`, and `ref[5]` so GC immediately reclaims suspended frame references.

4. **Single-Threaded Non-Blocking Executor (`kr_task_block_on_v1`):**
   - Executes strictly on Kurumi's GC main thread (Rust worker threads in `discord-bridge`/`http-bridge` NEVER touch Kurumi's GC).
   - Roots both `root_task` and the bounded active task list (cap 65,536) in a local `struct Frame`.
   - Walks pending timer deadlines across `root_task` and active tasks and sleeps with `nanosleep` until the nearest monotonic deadline (zero busy-spin idle CPU).

5. **Honest Scope Notes (Remaining Future Work):**
   - `async fn` lambdas (`async fn(ctx) { ... }`) and native Rust I/O wakeup fd integration into `kr_task_block_on_v1` are planned follow-ups.
   - Generic `async fn<T>` is not yet monomorphized; concrete `async fn` and `impl` `async fn` methods are supported.
