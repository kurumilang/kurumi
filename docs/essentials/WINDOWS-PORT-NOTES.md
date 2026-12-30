# Windows Port Integration Notes

> Status: Kurumi native codegen and C support runtime currently target `x86_64-unknown-linux-gnu` only. Nothing in this file claims Windows support is tested or complete.

## Platform-Isolated Boundaries in `crates/native/src/support.c` and `crates/cli/src/build.rs`

1. **Dynamic Library Loading (`support.c`):**
   - Isolated behind 3 static helpers: `kr_dynlib_open`, `kr_dynlib_sym`, `kr_dynlib_close`.
   - Windows replacement: `LoadLibraryW` (UTF-8 → UTF-16), `GetProcAddress`, `FreeLibrary`.
2. **Bridge Table Synchronization (`support.c`):**
   - Currently uses `pthread_mutex_t kr_bridge_mu`.
   - Windows replacement: `SRWLOCK` (`AcquireSRWLockExclusive` / `ReleaseSRWLockExclusive`).
3. **Cryptographic Random (`support.c`):**
   - Currently uses Linux `getrandom(2)`.
   - Windows replacement: `BCryptGenRandom(..., BCRYPT_USE_SYSTEM_PREFERRED_RNG)` with zero weak fallback.
4. **Process Execution (`support.c`):**
   - Currently uses POSIX `fork()` + `execvp()` + `poll()` + `waitpid()`.
   - Windows replacement: `CreateProcessW` with explicit quoted command line construction (no `cmd.exe /c`), anonymous pipes, and `WaitForSingleObject`.
5. **Filesystem & Paths (`support.c`):**
   - Currently uses POSIX `realpath`, `opendir`/`readdir`, `stat`.
   - Windows replacement: `GetFinalPathNameByHandleW`, `FindFirstFileW`/`FindNextFileW`, `_wstat64`.
6. **Native Linking & Object Cache (`crates/cli/src/build.rs`):**
   - Currently invokes `/usr/bin/cc` with ELF `-fPIE -pie -Wl,--gc-sections,-z,relro,-z,now` and caches `support.o` under `$XDG_CACHE_HOME/kurumi/support-obj`.
   - Windows replacement: MSVC `cl.exe`/`link.exe` or `clang-cl` with `%LOCALAPPDATA%\kurumi\support-obj` cache.
7. **Controlled Stack Exhaustion (`kr_init_stack_limit` in `support.c`):**
   - Currently uses POSIX `getrlimit(RLIMIT_STACK, &rl)`.
   - Windows replacement: `GetCurrentThreadStackLimits(&low, &high)` (`kr_stack_limit = low + redzone`).
8. **Async Executor Timer Sleep (`kr_task_block_on_v1` in `support.c`):**
   - Currently uses `clock_gettime(CLOCK_MONOTONIC)` + `nanosleep`.
   - Windows replacement: `GetTickCount64()` + `Sleep(wait_ms)`.
9. **SQLite Bridge (`crates/sqlite-bridge`):**
   - Currently links system `libsqlite3.so` on Linux; Windows port should ship or link `sqlite3.dll` / static `sqlite3.lib`.
