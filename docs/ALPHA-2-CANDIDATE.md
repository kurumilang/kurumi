# Kurumi 0.1.0-alpha.2 proposal

Unreleased. The public tag `v0.1.0-alpha.1` points to `5fa0efe`. The development snapshot at `6e961a2` still reports alpha.1. Check commit IDs before comparing results. No public installer is enabled.

## Draft release notes

This candidate targets native Linux x86-64 GNU. It includes the development package workflow, Discord simulator and component routing, local service clients, the language server and workspace-aware MCP tools. Rebuild applications and bridges together. The runtime ABI remains private.

| Component | Proposed pairing | Compatibility |
| --- | --- | --- |
| Compiler and LSP | 0.1.0-alpha.2 | Use the CLI from the same tree for editor tasks |
| Runtime and standard library | 0.1.0-alpha.2 | Rebuild native applications with that compiler |
| discord.krm and native bridge | 0.1.0-alpha.2 | Update manifests and locks together, then retest in a dedicated guild |
| kurumiup | 0.1.0-alpha.2 proposal | Requalify pins, bootstrap, launcher, manual helper and release policy together before activation |
| VS Code | kurumilang.kurumi 0.2.0 | Local VSIX candidate, requires a trusted workspace and a compatible CLI |
| Documentation and Agent Skills | Snapshot from the candidate commit | Regenerate API and LLM downloads from the same tree |
| MCP | Bundled CLI, protocol 2025-06-18 | Use an explicit workspace root only for trusted projects |

## Install from a trusted development checkout

Use Linux x86-64 GNU with the tested Rust toolchain, GCC, libc development files and the locked Cargo cache. In a fresh shell run the following from the repository root.

```sh
export CARGO_BUILD_JOBS=2
cargo build --locked --offline --release -p kurumi
export PATH="$PWD/target/release:$PATH"
kurumi version
kurumi new hello
cd hello
kurumi check --offline
kurumi build --offline
./src/main
```

If Cargo reports missing dependencies, populate the cache with `cargo fetch --locked` on an authorized connected system. For missing native libraries, inspect the bridge with `readelf -d` and rebuild against the target distribution. A GLIBC 2.39 weak-version warning on Ubuntu 22.04 calls for a Jammy-linked build. Preserve loader diagnostics. Do not replace system libc.

For VS Code, install the candidate VSIX locally and set the user-level `kurumi.executable` to the absolute path of the compiler. Reload the window. Use `kurumi mcp` for source buffers or `kurumi mcp --workspace /absolute/project` for a bounded workspace. See [AI development](AI.md).

## Known limitations and publication gates

- Only Linux x86-64 GNU was exercised. Windows, macOS, musl and ARM are outside this candidate.
- Native bridges have their own system dependencies. Use the Jammy-linked data bridge with system libssl.so.3 and libcrypto.so.3. Arch users need the OpenSSL 3 compatibility package. A default Arch source build can select OpenSSL 4 instead. SQLite requires libsqlite3.
- The [test guild harness](../examples/discord/README.md) covers live ping only. Keep live interactions, recovery, timing and cleanup open until measured.
- Offline Ed25519 fixtures exercise the manager boundary. Production Sigstore identity, transparency evidence, fresh trust metadata and sealed builds still require separate approval and verification.
- Check linked objects, embedded runtime attribution and standalone manager notice delivery before distributing any binary. See [license inventory](LICENSE-INVENTORY.md).
- Independent AI evaluation needs six fresh sessions with only the allowed documentation and tools. Harness results alone measure the checks.
