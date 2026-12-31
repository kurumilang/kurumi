# Kurumi with coding assistants

These instructions target a development checkout with `kurumi mcp`. Older binaries may only provide the compiler. Check `kurumi help mcp`. Use [the index](../llms.txt) for links or [the expanded guide](../llms-full.txt) for offline reading.

## Local tools

Start `kurumi mcp` over stdio. The server supports MCP 2025-06-18. It accepts one JSON-RPC message per line. No authentication, network transport, shell, project file access or execution tools are provided. Send source text, never secrets. Frames are limited to 256 KiB and source buffers to 64 KiB. Overlong lines close the connection. Results are bounded.

- `check` takes `source` and returns a success flag and error count.
- `diagnostics` takes `source` and returns up to 64 reports with zero-based byte offsets.
- `symbols` takes `source` and returns up to 128 declarations with UTF-16 positions.
- `documentation` takes a literal `query` and returns up to 32 matching declarations from [api.json](api.json). Search by module, type or method.

Checks accept one entry buffer and embedded standard imports. Use `kurumi check --format=json src/main.krm` locally for projects with other files or packages. The index includes public declarations from shipped Kurumi sources. Consult [standard modules](STANDARD-MODULES.md) for compiler built-ins.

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
