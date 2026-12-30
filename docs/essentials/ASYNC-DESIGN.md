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
   - `ref[0]`: `meta` raw buffer (`state`, `poll_fn`, `due_ms`, `res_s`, `res_m`, `kind`, `last_poll_turn`, `last_wakeup_scan`).
   - `ref[1]`: `frame_scalars` raw buffer (scalar words of all suspended locals).
   - `ref[2]`: `frame_managed` ref array (**GC-traced** managed words of all suspended locals).
   - `ref[3]`: `res_scalars` raw buffer (completed scalar result words).
   - `ref[4]`: `res_managed` ref array (**GC-traced** completed managed result words).
   - `ref[5]`: `awaited_child` (`Task<U>` pointer or `NULL`, **GC-traced**).

3. **Stackless State-Machine Lowering (`crates/compiler/src/mir.rs`):**
   - Each `async fn` lowers to two MIR functions:
     - **Constructor** `f(args...) -> Task<R>`: allocates the `Task<R>`, stores initial arguments in `frame_scalars`/`frame_managed`, registers in the active single-threaded scheduler, and returns immediately without running the body.
     - **Poll State Machine** `f$poll(task: Task<R>) -> int`: dispatches on `Op::TaskState(task)` (`0 = start`, `1..K = resume after await k`), saves all locals to `frame_scalars`/`frame_managed` on suspension (`Op::TaskSave`), restores them on resume (`Op::TaskLoadLocal`), and on `return` / `?` propagation stores the result via `Op::TaskComplete` and clears `ref[1]`, `ref[2]`, and `ref[5]` so the collector can reclaim unreachable locals.

4. **Single-Threaded Non-Blocking Executor (`kr_task_block_on_v1`):**
   - Executes strictly on Kurumi's GC main thread (Rust worker threads in `discord-bridge`/`http-bridge` NEVER touch Kurumi's GC).
   - Roots both `root_task` and the bounded active task list (cap 65,536) in a local `struct Frame`.
   - Each turn starts with the root and continues through the active list. A pending task runs at most once per turn, even if several callers await it. Every waiter can read a completed result immediately.
   - The executor follows awaited children iteratively and marks each task it visits. This handles shared children and cycles without a depth cutoff. It sleeps until the nearest monotonic deadline when no task is runnable. A cycle with no possible wakeup reports a deadlock.
   - Cancellation follows the current chain of awaited children, including shared children. Other waiters observe cancellation. A second cancellation returns `false`. Cancellation clears the suspended frame, result buffers and child reference.
   - The root owns all registered tasks. When it returns or the executor reports a recoverable error, the executor cancels unfinished tasks before releasing its roots. Await any task whose side effects must finish before exit.
   - The C helpers check initial argument sizes, frame ranges and result widths before copying scalar or managed words. Invalid ranges produce a controlled runtime error. The caller remains responsible for valid pointers and the size of its own stack buffers.

5. **Generic functions**

   The compiler specializes each `async fn later<T>(value: T) -> T` call for its concrete arguments. The caller receives `Task<T>`. The function body returns `T`. Each specialization uses its own poll function and frame layout. Synchronous helpers can return a task, but cannot use `await` themselves.

6. **Remaining work**
   - `async fn` lambdas (`async fn(ctx) { ... }`) and native Rust I/O wakeup fd integration into `kr_task_block_on_v1` are planned follow-ups.
