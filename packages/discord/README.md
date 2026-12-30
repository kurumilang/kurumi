# Kurumi Discord SDK (`packages/discord`)

Type-safe, callback-driven Discord SDK for Kurumi powered by Tokio 1.55 + Twilight 0.18 over the versioned `kr_bridge_v1` C-ABI Native Bridge.

## Features
- **Callback-driven `Client` API:** Register handlers via Kurumi `fn(...)` function values and anonymous functions (`client.on_ready(fn(ctx) { ... })`, `client.command("ping", "Check latency", fn(ctx) { ... })`, `client.on_component("btn_id", fn(ctx) { ... })`).
- **GC-safe main-thread dispatch:** Tokio runs Gateway/HTTP I/O on background Rust threads and forwards events over a bounded, priority-aware `Condvar` queue (capacity 1024); Kurumi callbacks always execute on Kurumi's single-threaded GC main thread.
- **Strict Mock vs Live Separation:** Offline automated tests use `Client.connect_mock(...)`; live Discord connectivity requires explicit `Client.connect_live(...)` with `DISCORD_TOKEN`.
- **Builders & Stateful Components:** `CommandSpec`, `EmbedBuilder`, `ButtonBuilder`, and `StatefulComponentStore` (bounded registry with owner-ID authorization and expiration cleanup).
- **Type-Safe Models:** Lossless string snowflakes (`User`, `Guild`, `Message`, `ReadyContext`, `CommandContext`, `ComponentContext`, `MessageContext`) with `Option<str>` for optional fields.

## Quick Example
```kurumi
import discord.client.Client

fn main() {
    var client = expect(Client.connect_mock("./target/debug/libkurumi_discord_bridge.so"), "connect")

    client.on_ready(fn(ctx) {
        print(f"Bot is online as {ctx.bot_name}!")
    })

    client.command("ping", "Check latency", fn(ctx) {
        let _ = expect(ctx.reply("Pong!"), "reply failed")
    })

    let _started = expect(client.start_mock_session("KurumiBot"), "mock session failed")
    let _processed = expect(client.start_for(4), "event loop failed")
    expect(client.shutdown(), "shutdown failed")
}
```

## Slash command options

Use `CommandSpec.integer`, `boolean`, `string`, `user`, `role`, `channel`, `mentionable`, `attachment` or `number` with a name, description and required flag. Register required options first. To group actions, pass a child spec to `parent.subcommand(child)` and register the parent with `client.command_with_spec`. A command can contain subcommands or value options.

Read `ctx.options.subcommand()` to select the action. The getters `ctx.options.integer("count")` and `ctx.options.boolean("quiet")` return `None` for missing or malformed input. Integer parsing accepts values from −9007199254740991 through 9007199254740991. Use `ctx.options.string("target")` for lossless IDs, decimal numbers and text. The existing `ctx.option(key)` method still returns the decoded string.

## Interaction and Message Contexts
- `CommandContext`: `option(key)`, `reply(text)`, `reply_ephemeral(text)`, `defer(ephemeral)`, `edit_reply(text)`, `delete_reply()`, `followup(text)`, `followup_ephemeral(text)`.
- `ComponentContext`: `reply(text)`, `reply_ephemeral(text)`, `defer(ephemeral)`, `edit_reply(text)`, `delete_reply()`, `followup(text)`, `followup_ephemeral(text)`.
- `MessageContext`: `reply(text)`, `edit(text)`, `delete()`.

## Mock and Live Boundaries
- `Client.connect_mock(...)` + `start_mock_session(bot_name)` drive the deterministic offline event stream used by automated tests. `start_for(n)` stops on timeout or shutdown and counts only events understood by the callback dispatcher.
- `Client.connect_live(...)` requires a valid `DISCORD_TOKEN` and uses the real Twilight Gateway/HTTP transport. The live transport implements slash commands, interaction responses, rich messages and message edits and deletes. The automated tests run offline.
- `Client.moderate(...)` records mock actions. With a live client, `kick`, `ban` and `unban` send HTTP requests. Check the caller’s authority before invoking them. The command context exposes `can_kick` and `can_ban` when both the member and bot have the relevant permission. Discord applies role hierarchy checks. Timeout and bulk deletion remain mock-only.
- The legacy `examples/essentials/discord.krm` `respond_interaction(id, text)` helper is mock-only (it carries no interaction token). On a live transport the bridge rejects it explicitly; use the `CommandContext`/`ComponentContext` methods in this SDK instead.

## Moderation and tickets

The [guild bot](examples/guild_bot/main.krm) combines a staff-only kick command with a SQLite support queue. The ticket owner can open and close one request per server. A configured staff member can inspect the oldest request with `/ticket next`. Closing a request deletes its row.

From the repository root, build and run the offline scenario with the Kurumi CLI on your PATH.

```sh
cargo build -p kurumi-discord-bridge -p kurumi-sqlite-bridge
root=$PWD
kurumi init /tmp/kurumi-guild-example
cd /tmp/kurumi-guild-example
kurumi add discord --path "$root/packages/discord"
kurumi add sqlite --path "$root/packages/sqlite"
cp "$root"/packages/discord/examples/guild_bot/*.krm src/
kurumi build src/main.krm
./src/main "$root/target/debug/libkurumi_discord_bridge.so" "$root/target/debug/libkurumi_sqlite_bridge.so"
```

The default simulation uses an in-memory database. The explicit `--live GUILD_ID STAFF_ID` arguments select a dedicated test bot using `DISCORD_TOKEN`, start the Gateway and store requests in `tickets.sqlite`. Use an isolated test application. Guild sync reads existing commands and replaces the application’s entire guild command set if definitions differ. Live kicks remove members.

## Wire Format
Event fields use a reversible percent-style encoding (`%25`, `%7C`, `%0D`, `%0A`, `%3B`, `%3D`) decoded by the SDK, so message content, option values, and interaction tokens survive pipes, semicolons, equals signs, and newlines without injection.
