# Discord SDK Live Smoke-Test Guide (Test Bot Only)

> **Security & Policy Notice:**
> - **Never** use a production bot token or production server for smoke testing.
> - Use a dedicated test bot application and a dedicated test guild (`DISCORD_GUILD_ID`).
> - **Never** commit tokens, pass them as CLI arguments, or paste them into logs/docs.
> - All automated workspace tests run offline against **Mock Transport** (`Client.connect_mock`); live Tokio + Twilight connectivity is strictly opt-in via `DISCORD_LIVE=1`.

## 1. Prerequisites

1. Create a dedicated test bot in the Discord Developer Portal and copy its Bot Token.
2. Invite the test bot to your test server with scopes `bot` and `applications.commands`.
3. Enable Developer Mode in Discord and copy your test server's Guild ID (`DISCORD_GUILD_ID`).

## 2. Export Secrets Safely (Arch Linux `fish` shell)

```fish
set -gx DISCORD_LIVE 1
set -gx DISCORD_TOKEN "your-dedicated-test-bot-token"
set -gx DISCORD_GUILD_ID "your-test-guild-snowflake-id"
```

*(If using `bash`/`zsh`:)*
```bash
export DISCORD_LIVE=1
export DISCORD_TOKEN="your-dedicated-test-bot-token"
export DISCORD_GUILD_ID="your-test-guild-snowflake-id"
```

## 3. Build & Run (Repeatable 3-Step Flow)

```fish
# Run from the repository root

# 1. Build the Tokio + Twilight 0.18 Native Bridge shared library
cargo build --release -p kurumi-discord-bridge

# 2. Build the Kurumi compiler and compile the modular Discord bot natively
cargo run --release -p kurumi -- build --release examples/essentials/36_discord_live_bot.krm

# 3. Run the native Kurumi executable with the release bridge
./examples/essentials/36_discord_live_bot ./target/release/libkurumi_discord_bridge.so
```

## 4. Expected Verification Checklist

1. Startup logs (token is never printed):
   - `[live] synced 6 slash commands to guild <DISCORD_GUILD_ID>`
   - `[live] state=CONNECTING`
   - `[live ready] <BotName> (id=<bot_id>, app=<app_id>)`
2. In your test Discord server, invoke `/ping` → bot replies `Pong!`.
3. Test `/help` (ephemeral), `/echo text:"Hello Kurumi" ephemeral:true`, `/userinfo`, `/serverinfo`, and `/avatar` (deferred + edited interaction response).
4. Press `Ctrl+C` for graceful shutdown. Unset secrets when done (`set -e DISCORD_TOKEN DISCORD_LIVE DISCORD_GUILD_ID` in `fish`).
