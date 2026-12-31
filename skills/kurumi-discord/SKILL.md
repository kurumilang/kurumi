---
name: kurumi-discord
description: Build and test Kurumi Discord SDK handlers, command options, moderation and interaction flows with the offline simulator.
---

Add the local discord package with `kurumi add discord --path PATH_TO_PACKAGE`. Build the matching bridge with `cargo build --locked -p kurumi-discord-bridge` in the Kurumi checkout. Pass an absolute library path to `Simulator.open` from `discord.simulator`.

Register commands on `sim.client`. Inject a command with a unique integer interaction ID and a Map<str, str> of options, then call `sim.drain(limit)`. Check duplicate IDs and authorization failures. Verify both member and bot permission flags before moderation. Bind stateful components to their owner and check expiration.

Choose one initial response. For a slow handler defer first and edit the original later. Autocomplete has its own response type. Avoid mixing Components V2 with legacy message content. Close the client after dispatch. See packages/discord/examples/guild_bot for a working simulated workflow. Keep live credentials outside prompts and logs. Obtain explicit authorization before live synchronization or moderation.
