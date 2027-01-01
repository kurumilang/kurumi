# Discord examples

These projects share a small session helper. Build from the repository root on Linux after fetching the locked Cargo dependencies.

```sh
CARGO_BUILD_JOBS=2 cargo build --locked -p kurumi -p kurumi-discord-bridge -p kurumi-sqlite-bridge
BIN="$PWD/target/debug"
cd examples/discord/minimal
"$BIN/kurumi" build --offline
src/main "$BIN/libkurumi_discord_bridge.so"
```

Change the directory name for another example. For SQLite projects append `"$BIN/libkurumi_sqlite_bridge.so" "$PWD/demo.sqlite"` to the invocation. Use a separate database per project. The compiler refuses to overwrite an existing executable.

| Project | Offline scenario |
| --- | --- |
| minimal | Dispatch /ping and answer Pong! |
| moderation | Reject a caller without permission, then simulate a one-minute timeout |
| tickets | Open a request and prevent another member from closing it |
| stateful | Display a Components V2 button and check owner and expiry |
| database | Count visits per member across restarts with SQLite |
| scheduled | Deduplicate reminders, lease one due reminder on /inbox and complete it after responding |

The scheduled example uses immediate delivery in simulation and a 30-second delay in live mode. It is a pull-based inbox for one test operator. A crash after a response can cause redelivery.

## Optional live smoke test

Use a **new test application and empty private test guild**. Install only the bot and applications.commands scopes, with permission to view the test channel and send messages. Leave privileged intents disabled. Never reuse production credentials. Guild synchronization replaces the dedicated application's guild commands.

From the repository root run `bash examples/discord/test-guild.sh TEST_GUILD_ID OPERATOR_USER_ID APPLICATION_ID` with three numeric IDs. The read-only preflight requires a matching application, exactly one guild, a human operator in that guild and no existing guild commands. Clear the test commands before another run. Enter the dedicated token only at the hidden local prompt. Invoke /ping as the specified user. Expect Pong! and a local pong line. The bot exits after approximately two minutes. Remove the test installation afterwards. The script runs only the minimal example. Do not authorize the moderation example on a production guild.

The simulator checks local behavior. It cannot validate the actual gateway heartbeat, reconnect, Discord rate limits, privileged intents or live role hierarchy.
