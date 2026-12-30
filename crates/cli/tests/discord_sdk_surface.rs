//! Integration tests for the documented Discord SDK surface (README + context methods).
use std::{fs, path::PathBuf, process::Command};

fn workspace_root() -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

fn sdk_project(name: &str) -> (PathBuf, PathBuf) {
    let ws = workspace_root();
    let status = Command::new("cargo")
        .current_dir(&ws)
        .args(["build", "-p", "kurumi-discord-bridge"])
        .status()
        .unwrap();
    assert!(status.success(), "failed to build kurumi-discord-bridge");
    let bridge = ws
        .join("target/debug/libkurumi_discord_bridge.so")
        .to_string_lossy()
        .replace('\\', "/");

    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("discord-sdk-surface-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let app = root.join("app");
    let init = Command::new(env!("CARGO_BIN_EXE_kurumi"))
        .args(["init", app.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(init.status.success(), "{init:?}");
    let pkg = ws.join("packages/discord");
    let add = Command::new(env!("CARGO_BIN_EXE_kurumi"))
        .current_dir(&app)
        .args(["add", "discord", "--path", pkg.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(add.status.success(), "{add:?}");
    (app, PathBuf::from(bridge))
}

#[test]
fn readme_quick_example_compiles_and_dispatches_mock_events() {
    let (app, bridge) = sdk_project("readme");
    let readme = fs::read_to_string(workspace_root().join("packages/discord/README.md")).unwrap();
    let code = readme
        .split("## Quick Example")
        .nth(1)
        .unwrap()
        .split("```kurumi")
        .nth(1)
        .unwrap()
        .split("```")
        .next()
        .unwrap()
        .trim()
        .replace(
            "./target/debug/libkurumi_discord_bridge.so",
            bridge.to_str().unwrap(),
        );
    fs::write(app.join("src/main.krm"), code).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_kurumi"))
        .current_dir(&app)
        .args(["run", "src/main.krm"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("Bot is online as KurumiBot!"), "{stdout}");
}

#[test]
fn interaction_and_message_contexts_expose_followup_edit_and_delete() {
    let (app, bridge) = sdk_project("contexts");
    let bridge = bridge.to_string_lossy();
    let source = format!(
        r#"import discord.client.Client

fn main() {{
    var client = expect(Client.connect_mock("{bridge}"), "connect")
    client.on_message(fn(ctx) {{
        let a = expect(ctx.edit("edited"), "edit")
        let b = expect(ctx.delete(), "delete")
        print("msg-context-ok")
    }})
    client.command("ping", "Check latency", fn(ctx) {{
        let a = expect(ctx.reply("pong"), "reply")
        let b = expect(ctx.followup("follow"), "followup")
        let c = expect(ctx.followup_ephemeral("follow-eph"), "followup_eph")
        let d = expect(ctx.delete_reply(), "delete_reply")
        print("cmd-context-ok")
    }})
    client.on_component("btn", fn(ctx) {{
        let a = expect(ctx.reply("plain"), "reply")
        let b = expect(ctx.defer(true), "defer")
        let c = expect(ctx.edit_reply("edited"), "edit_reply")
        let d = expect(ctx.delete_reply(), "delete_reply")
        let e = expect(ctx.followup("follow"), "followup")
        let f = expect(ctx.followup_ephemeral("follow-eph"), "followup_eph")
        print("comp-context-ok")
    }})
    let e1 = expect(client.inject_mock("INTERACTION_CMD|701|t1|ping|111|5001|Niri|"), "e1")
    let e2 = expect(client.inject_mock("INTERACTION_COMP|702|t2|btn|111|5001|Niri"), "e2")
    let e3 = expect(client.inject_mock("MESSAGE_CREATE|222|333|5001|hello"), "e3")
    let handled = expect(client.start_for(3), "start")
    print(f"handled={{handled}}")
    expect(client.shutdown(), "shutdown")
}}
"#
    );
    fs::write(app.join("src/main.krm"), source).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_kurumi"))
        .current_dir(&app)
        .args(["run", "src/main.krm"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("cmd-context-ok"), "{stdout}");
    assert!(stdout.contains("comp-context-ok"), "{stdout}");
    assert!(stdout.contains("msg-context-ok"), "{stdout}");
    assert!(stdout.contains("handled=3"), "{stdout}");
}

#[test]
fn typed_options_preserve_escaped_values_and_reject_invalid_input() {
    let (app, bridge) = sdk_project("options");
    let source = r#"import discord.client.Client
import discord.builders.CommandSpec

fn main() {
    let client = expect(Client.connect_mock("BRIDGE"), "connect")
    let parent = CommandSpec.new("audit", "Inspect options")
    let spec = CommandSpec.new("open", "Open case")
    spec.integer("count", "Count", true)
    spec.boolean("quiet", "Mute", false)
    spec.user("target", "User", false)
    spec.string("note", "Note", false)
    parent.subcommand(spec)
    client.command_with_spec(parent, fn(ctx) {
        print(unwrap_or(ctx.options.subcommand(), "none"))
        print(unwrap_or(ctx.options.integer("count"), 99))
        print(unwrap_or(ctx.options.boolean("quiet"), false))
        print(unwrap_or(ctx.options.string("note"), "missing"))
        print(unwrap_or(ctx.option("target"), "none"))
    })
    let n = expect(client.sync_guild_commands("111"), "sync")
    let a = expect(client.inject_mock("INTERACTION_CMD|701|t1|audit|111|5001|Example|$subcommand=open;count=-12;quiet=true;note=a%3Bb%3Dc;target=123"), "first")
    let b = expect(client.inject_mock("INTERACTION_CMD|702|t2|audit|111|5001|Example|$subcommand=open;count=9007199254740992;quiet=yes"), "second")
    let c = expect(client.inject_mock("INTERACTION_CMD|703|t3|audit|111|5001|Example|$subcommand=open;count=12x"), "third")
    let handled = expect(client.start_for(3), "start")
    expect(client.shutdown(), "shutdown")
}
"#.replace("BRIDGE", bridge.to_str().unwrap());
    fs::write(app.join("src/main.krm"), source).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_kurumi"))
        .current_dir(&app)
        .args(["run", "src/main.krm"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "open\n-12\ntrue\na;b=c\n123\nopen\n99\nfalse\nmissing\nnone\nopen\n99\nfalse\nmissing\nnone\n"
    );
}

#[test]
fn guild_bot_checks_permissions_and_ticket_ownership_offline() {
    let (app, bridge) = sdk_project("guild");
    let ws = workspace_root();
    assert!(
        Command::new("cargo")
            .current_dir(&ws)
            .args(["build", "-p", "kurumi-sqlite-bridge"])
            .status()
            .unwrap()
            .success()
    );
    let cli = env!("CARGO_BIN_EXE_kurumi");
    let add = Command::new(cli)
        .current_dir(&app)
        .args(["add", "sqlite", "--path"])
        .arg(ws.join("packages/sqlite"))
        .output()
        .unwrap();
    assert!(add.status.success(), "{add:?}");
    for file in ["main.krm", "moderation.krm", "tickets.krm"] {
        fs::copy(
            ws.join("packages/discord/examples/guild_bot").join(file),
            app.join("src").join(file),
        )
        .unwrap();
    }
    let build = Command::new(cli)
        .current_dir(&app)
        .args(["build", "src/main.krm"])
        .output()
        .unwrap();
    assert!(build.status.success(), "{build:?}");
    let out = Command::new(app.join("src/main"))
        .current_dir(&app)
        .arg(bridge)
        .arg(ws.join("target/debug/libkurumi_sqlite_bridge.so"))
        .env_remove("DISCORD_TOKEN")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "kick denied\nkick accepted\nTicket opened.\nTicket already open.\nNo open ticket.\nqueue denied\nqueue read\nTicket closed.\n"
    );
}
