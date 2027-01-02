# Kurumi with coding assistants

These instructions target a development checkout with `kurumi mcp`. Older binaries may only provide the compiler. Check `kurumi help mcp`. Use [the index](../llms.txt) for links or [the expanded guide](../llms-full.txt) for offline reading.

## Local tools

Start `kurumi mcp` over stdio. The server supports MCP 2025-06-18. It accepts one JSON-RPC message per line. By default the server has no project file access or execution tools. Keep the stdio channel private. Send source text, never secrets. Frames are limited to 256 KiB and source buffers to 64 KiB. Overlong lines close the connection. Results are bounded.

- `check` takes `source` and returns a success flag and error count.
- `diagnostics` takes `source` and returns up to 64 reports with zero-based byte offsets.
- `symbols` takes `source` and returns up to 128 declarations with UTF-16 positions.
- `documentation` takes a literal `query` and returns up to 32 matching declarations from [api.json](api.json). Search by module, type or method.

For type aliases, use `type Name = ExistingType` at module scope. The compiler treats the alias as the underlying type. `pub type` makes the alias importable, and its target must use public types. The `symbols` tool lists aliases and `documentation` can find shipped aliases such as `std.duration.Milliseconds`. See the [runnable example](../examples/essentials/40_type_aliases.krm).

Buffer checks accept one entry buffer and embedded standard imports. Use `kurumi check --format=json src/main.krm` locally for projects with other files or packages. The index includes public declarations from shipped Kurumi sources. Consult [standard modules](STANDARD-MODULES.md) for compiler built-ins.

## Optional workspace tools

Use `kurumi mcp --workspace /absolute/project` to enable local project inspection. Append the same two arguments to the client commands below. The operator selects one root. The server reads kurumi.toml and visible Kurumi sources in src and tests. Use ASCII filenames with letters, numbers, dots, underscores or hyphens. Links are rejected. Limits are 12 directory levels, 512 entries, 64 KiB per file and 2 MiB of source in total.

Call `workspace`, `modules`, `dependencies`, `workspace_symbols`, `tests` or `templates` with an empty object. `project_check` and `project_diagnostics` check the manifest entry with local and embedded imports. External packages are never fetched or opened. Use the local CLI for full package builds. `format` accepts an exact path from modules, for example `{"path":"src/main.krm"}`, and returns a preview without writing. Read results from `structuredContent.data`. Tool errors include a code such as `PATH_DENIED` or `WORKSPACE_INVALID`.

Only for a reviewed, trusted standalone test, append `--allow-test tests/math_test.krm`. This exposes `run_test` for that exact path and startup content. Imports are rejected. The test must exit successfully within ten seconds. The Linux runner requires bubblewrap, user namespaces, timeout and prlimit. It mounts the system toolchain and compiler read-only, uses private temporary storage, clears the environment and isolates the network. It reports exit status without output. There is no fallback to host execution. A failed test or sandbox setup returns `TEST_OR_SANDBOX_FAILED`.

## Client setup

Use a trusted absolute CLI path. The examples below assume /opt/kurumi/bin/kurumi. Merge the relevant entry into your existing client configuration. See the [Codex](https://developers.openai.com/codex/mcp/), [Claude Code](https://code.claude.com/docs/en/mcp) and [OpenCode](https://opencode.ai/docs/mcp-servers/) configuration guides. Restart the client and verify the four tools before sharing source.

### Codex

```toml
[mcp_servers.kurumi]
command = "/opt/kurumi/bin/kurumi"
args = ["mcp"]
```

### Claude Code

```json
{"mcpServers":{"kurumi":{"type":"stdio","command":"/opt/kurumi/bin/kurumi","args":["mcp"]}}}
```

### OpenCode

```json
{"mcp":{"kurumi":{"type":"local","command":["/opt/kurumi/bin/kurumi","mcp"],"enabled":true}}}
```

Use the [language skill](../skills/kurumi/SKILL.md) and [Discord skill](../skills/kurumi-discord/SKILL.md) as project guidance. Copy the selected skill directory into the client's project skills directory or attach its Markdown to the task.

## Start from a tested template

From the checkout root, run `kurumi check examples/file_tool.krm` for the [file CLI](../examples/file_tool.krm). Follow the [REST tutorial](../examples/tasks/README.md) for the HTTP server and client. The [guild bot](../packages/discord/examples/guild_bot/main.krm) uses a simulator unless explicitly switched to live mode. The following commands create an isolated project on Linux and run its simulator.

```sh
cargo build --locked -p kurumi -p kurumi-discord-bridge -p kurumi-sqlite-bridge
ROOT="$PWD"
K="$ROOT/target/debug/kurumi"
APP="$(mktemp -d)/bot"
"$K" new "$APP"
cp packages/discord/examples/guild_bot/*.krm "$APP/src/"
cd "$APP"
"$K" add discord --path "$ROOT/packages/discord"
"$K" add sqlite --path "$ROOT/packages/sqlite"
"$K" build src/main.krm
src/main "$ROOT/target/debug/libkurumi_discord_bridge.so" "$ROOT/target/debug/libkurumi_sqlite_bridge.so"
```
