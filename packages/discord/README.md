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

Read `ctx.options.subcommand()` to select the action. The getters `ctx.options.integer("count")`, `ctx.options.number("amount")` and `ctx.options.boolean("quiet")` return `None` for missing or malformed input. Integer parsing accepts values from −9007199254740991 through 9007199254740991. The number getter returns an optional finite f64 in the [Discord NUMBER range](https://docs.discord.com/developers/interactions/application-commands#application-command-object-application-command-option-type) −2⁵³ to 2⁵³. Use `ctx.options.string("target")` for lossless IDs, raw decimal text and strings. The existing `ctx.option(key)` method still returns the decoded string.

For a path such as `/audit cases search`, call `cases.subcommand(search)` and then `audit.group(cases)`. Read the two levels with `ctx.options.group()` and `ctx.options.subcommand()`. A group must contain at least one subcommand. Only the root can contain groups.

### Autocomplete

Add the option before registering the command. Attach the autocomplete handler to the root command name. The SDK dispatches typing and submission separately.

```kurumi
let search = CommandSpec.new("search", "Find a case")
search.autocomplete("query", "Case name", "string", true)
client.command_with_spec(search, fn(ctx) {
    print(unwrap_or(ctx.option("query"), ""))
})
client.on_autocomplete("search", fn(ctx) {
    if ctx.focused == "query" && "billing".starts_with(ctx.value) {
        ctx.string("Billing", "billing")
    }
    let sent = expect(ctx.respond(), "send suggestions")
})
```

`ctx.value` holds the partial text, including incomplete numbers. Match `ctx.option_type` with `ctx.string(name, value)`, `ctx.integer(name, value)` or `ctx.number(name, value)`. Call `ctx.respond()` once with up to 25 choices. An empty list clears suggestions. Validate the submitted value in the command handler because users can enter their own text.

## Interaction and Message Contexts
- `CommandContext`: `option(key)`, `reply(text)`, `reply_ephemeral(text)`, `defer(ephemeral)`, `edit_reply(text)`, `delete_reply()`, `followup(text)`, `followup_ephemeral(text)`.
- `ComponentContext`: `reply(text)`, `reply_ephemeral(text)`, `defer(ephemeral)`, `edit_reply(text)`, `delete_reply()`, `followup(text)`, `followup_ephemeral(text)`.
- `MessageContext`: `reply(text)`, `edit(text)`, `delete()`.

## Menus and forms

Import `ComponentsV2`, `SelectMenuBuilder` and `ModalBuilder` from `discord.builders`. Use `client.send_v2(channel_id, panel)` to post a panel or `ctx.reply_v2(panel, true)` for a private interaction response. Panels support text displays, buttons and string select menus. Keep text inside the panel. The bridge sets the V2 flag and disables mention parsing.

```kurumi
let menu = SelectMenuBuilder.new("topic", 1)
menu.option("Billing", "billing")
menu.option("Account", "account")
let panel = ComponentsV2.new()
panel.text("What do you need help with?")
panel.select(menu)
client.on_component("topic", fn(ctx) {
    let form = ModalBuilder.new("support", "Support request")
    form.input("details", "Describe the issue", true, true)
    let opened = expect(ctx.show_modal(form), "open form")
})
client.on_modal("support", fn(ctx) {
    let details = unwrap_or(ctx.field("details"), "")
    let sent = expect(ctx.reply_ephemeral("Received"), "acknowledge")
})
let message_id = expect(client.send_v2(channel_id, panel), "send panel")
```

The second menu argument limits how many values the user can select. Read `ctx.values` in the component handler. Buttons supply an empty list. The last two arguments of `form.input` control multiline input and whether a value is required. Open a form as the initial response to a command or component. Check the submitting user's identity and permissions again before acting on a submission.

## Per-key command limits

Share a `discord.limits.CommandLimiter` across handlers on the SDK dispatch thread. This example allows one active request per user, waits five seconds between accepted starts and tracks up to 1,000 keys.

```kurumi
let limits = CommandLimiter.new(1, 5000, 1000)
client.command("report", "Request a report", fn(ctx) {
    let key = ctx.user.id
    if limits.try_acquire(key) {
        let result = ctx.reply_ephemeral("Report requested")
        let released = limits.release(key)
    } else {
        let denied = ctx.reply_ephemeral("Please try again later")
    }
})
```

Release each successful acquisition once, including on errors. For work that continues after the handler returns, release the key when the work ends. A full limiter reclaims idle keys whose cooldown has expired. If all keys are busy or cooling down, it rejects new keys. Use `try_acquire_at(key, now_ms)` with a monotonic clock for deterministic tests. Limits stay local to the process.

## Persistent tasks

Add the SQLite package and import `sqlite.tasks.TaskQueue` for reminders or delayed moderation checks. Use SQLite 3.35 or later for `RETURNING`. Pass an open, file-backed `sqlite.db.Database` and use Unix timestamps in the same unit across workers.

```kurumi
let jobs = expect(TaskQueue.open(db), "queue")
let added = expect(jobs.schedule("reminder:42", "review ticket", due), "schedule")
if let Some(task) = expect(jobs.claim(now, now + 60), "claim") {
    if deliver(task.key, task.payload) {
        let done = expect(jobs.complete(task), "complete")
    } else {
        let deferred = expect(jobs.retry(task, now + 300), "retry")
    }
}
```

The application supplies `deliver` and polls for work. The queue rejects duplicate pending keys. An expired lease can be claimed again after a crash. Completion and retry return false for a superseded attempt. Delivery is at least once, so make side effects idempotent and check permissions again when executing moderation tasks.

## Offline simulator

Import `discord.simulator.Simulator` and open it with the path to the bridge.
Register handlers on `sim.client`. Inject commands without building wire strings.
Use distinct interaction IDs unless testing duplicate suppression.

```kurumi
let sim = expect(Simulator.open(bridge_path), "mock")
sim.client.command("inspect", "Inspect text", fn(ctx) {
    print(unwrap_or(ctx.options.string("text"), ""))
})
var options: Map<str, str> = Map()
options.insert("text", "one | two")
let accepted = expect(sim.command(11, "inspect", 9, 3, options), "enqueue")
let processed = expect(sim.drain(10), "dispatch")
print(expect(sim.diagnostics(), "diagnostics"))
let closed = expect(sim.client.shutdown(), "shutdown")
```

`sim.message(channel, message_id, author, content)` queues a normal message.
`drain` polls without waiting and stops at the event limit or an empty queue.
Diagnostics report queue depth, drops, duplicate interactions and recorded
actions without printing message bodies or interaction tokens.

## Gateway and response lifecycle

Use `client.on_gateway(fn(tag, detail) { print(tag) })` to observe `DISCONNECT`, `RECONNECT` and `ERROR` events. A reconnect request and a resumed session have distinct details, `gateway_requested` and `resumed`. Twilight manages the in-process session. This SDK does not persist gateway credentials across restarts. When `dispatch_once` returns `Ok(false)`, check `client.connection_state()` before polling again. Exit the loop on `SHUTDOWN` and call `client.shutdown()` to release the bridge. See [guild_bot](examples/guild_bot/main.krm).

The simulator prioritizes interaction and gateway events over ordinary messages. FIFO order applies within each priority. It remembers the last 512 dispatched interaction contexts. Reply once or defer and then edit the original. A second initial response, premature follow-up, mismatched token or edit after deletion fails. Autocomplete uses its own response. The simulator does not model network latency, token expiration or HTTP rate limits. Guild synchronization replaces the command count for that guild, including when the new list is empty.

## Mock and Live Boundaries
- `Client.connect_mock(...)` + `start_mock_session(bot_name)` drive the deterministic offline event stream used by automated tests. `start_for(n)` stops on timeout or shutdown and counts only events understood by the callback dispatcher.
- `Client.connect_live(...)` requires a valid `DISCORD_TOKEN` and uses the real Twilight Gateway/HTTP transport. The live transport implements slash commands, interaction responses, rich messages and message edits and deletes. The automated tests run offline.
- `Client.moderate(...)` records mock actions. With a live client, `kick`, `ban` and `unban` send HTTP requests. Check the caller’s authority before invoking them. The command context exposes `can_kick`, `can_ban`, `can_timeout` and `can_bulk_delete` when both the member and bot have the relevant permission. Discord applies role hierarchy checks.
- `client.timeout(guild_id, target_id, seconds, reason)` accepts up to 28 days (2,419,200 seconds). Pass zero to clear the timeout.
- `client.bulk_delete(channel_id, message_ids, reason)` takes 2 to 100 distinct message IDs as strings. Check permissions in the target channel. Discord rejects messages at least two weeks old. Both methods validate mock requests and send HTTP requests on live clients.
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

## Guards, resources and uploads

Register `bot.before_command(fn(ctx) { return ctx.can_manage_roles })` to limit every command on that client to members and bots with Manage Roles. Guards run in registration order. A false result stops dispatch. In a live handler, send an ephemeral denial before returning false. Capture your guild configuration and database in a closure. Autocomplete and component callbacks have separate authorization needs.

`bot.on_message_change(fn(tag, channel, id, text) { print(tag) })` receives MESSAGE_UPDATE and MESSAGE_DELETE. Deleted messages carry empty text. Message content availability depends on the configured intents. Pass zero to `Client.connect_live` for guilds and guild messages. The SDK adds message content, members and voice states for flags 1, 2 and 4 respectively. These SDK flags are not raw Discord bitfields. Enable privileged intents in the developer portal only when needed. Twilight manages heartbeat acknowledgements and resumable sessions while the process runs.

Use `guild_json(guild)`, `channel_json(channel)`, `member_json(guild, user)`, `roles_json(guild)` and `message_json(channel, message)` on a live client. IDs are strings. These synchronous calls return JSON in a Result and refuse responses over 4 MiB. The simulator returns an error for REST reads. Defer before slow work. Check the actor, target and guild before `set_member_role(guild, user, role, add, reason)`. Discord enforces role hierarchy. Use a nonempty audit reason.

`bot.send_file(channel, "notes.txt", "hello".to_bytes())` uploads one file and returns a message ID. Use 1 byte to 1 MiB and a simple ASCII filename containing letters, digits, dots, underscores or hyphens. A leading dot is rejected. Uploads disable implicit mentions. See the [Discord role API](https://docs.discord.com/developers/resources/guild#add-guild-member-role) and [interaction lifecycle](https://docs.discord.com/developers/interactions/receiving-and-responding).

## Dynamic component IDs

Use `client.on_component_prefix("confirm-", handler)` once when a button ID includes an interaction or record ID. The method returns false for an empty prefix. Registering the same prefix again replaces the handler. Exact `on_component` matches take priority, then the longest matching prefix wins. The handler receives the complete decoded ID.

A route does not grant access. Check the user ID and expiry with `StatefulComponentStore.authorize_and_get` before performing an action. Sweep expired sessions before registration. The [stateful bot](https://github.com/kurumilang/kurumi/tree/main/examples/discord/stateful) uses one shared handler for all confirmations, so expired sessions do not leave behind individual closures.
