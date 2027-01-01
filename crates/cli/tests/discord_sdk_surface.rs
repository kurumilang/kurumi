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
        if let Err(e) = ctx.followup("too early") {{ print("early-rejected") }}
        let b = expect(ctx.defer(true), "defer")
        if let Err(e) = ctx.reply("duplicate") {{ print("duplicate-rejected") }}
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
    assert!(
        stdout.contains("early-rejected") && stdout.contains("duplicate-rejected"),
        "{stdout}"
    );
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
    spec.number("amount", "Amount", false)
    spec.user("target", "User", false)
    spec.string("note", "Note", false)
    parent.subcommand(spec)
    client.command_with_spec(parent, fn(ctx) {
        print(unwrap_or(ctx.options.subcommand(), "none"))
        print(unwrap_or(ctx.options.integer("count"), 99))
        print(unwrap_or(ctx.options.boolean("quiet"), false))
        print(unwrap_or(ctx.options.string("note"), "missing"))
        print(unwrap_or(ctx.option("target"), "none"))
        print(unwrap_or(ctx.options.number("amount"), 0.5))
    })
    let n = expect(client.sync_guild_commands("111"), "sync")
    let a = expect(client.inject_mock("INTERACTION_CMD|701|t1|audit|111|5001|Example|$subcommand=open;count=-12;quiet=true;note=a%3Bb%3Dc;target=123;amount=-12.75"), "first")
    let b = expect(client.inject_mock("INTERACTION_CMD|702|t2|audit|111|5001|Example|$subcommand=open;count=9007199254740992;quiet=yes;amount=1e999"), "second")
    let c = expect(client.inject_mock("INTERACTION_CMD|703|t3|audit|111|5001|Example|$subcommand=open;count=12x;amount=12x"), "third")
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
        "open\n-12\ntrue\na;b=c\n123\n-12.75\nopen\n99\nfalse\nmissing\nnone\n0.5\nopen\n99\nfalse\nmissing\nnone\n0.5\n"
    );
}

fn add_sqlite(app: &std::path::Path) {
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
        .current_dir(app)
        .args(["add", "sqlite", "--path"])
        .arg(ws.join("packages/sqlite"))
        .output()
        .unwrap();
    assert!(add.status.success(), "{add:?}");
}

#[test]
fn guild_bot_checks_permissions_and_ticket_ownership_offline() {
    let (app, bridge) = sdk_project("guild");
    add_sqlite(&app);
    let ws = workspace_root();
    let cli = env!("CARGO_BIN_EXE_kurumi");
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

#[test]
fn autocomplete_dispatches_separately_for_grouped_commands() {
    let (app, bridge) = sdk_project("autocomplete");
    let source = r#"import discord.client.Client
import discord.builders.CommandSpec

fn main() {
    let client = expect(Client.connect_mock("BRIDGE"), "connect")
    let parent = CommandSpec.new("audit", "Inspect")
    let cases = CommandSpec.new("cases", "Cases")
    let search = CommandSpec.new("search", "Search")
    search.autocomplete("query", "Query", "string", true)
    cases.subcommand(search)
    parent.group(cases)
    client.command_with_spec(parent, fn(ctx) {
        print("executed")
    })
    client.on_autocomplete("audit", fn(ctx) {
        print(unwrap_or(ctx.options.group(), "missing"))
        print(unwrap_or(ctx.options.subcommand(), "missing"))
        print(ctx.focused)
        print(ctx.value)
        ctx.string("Result", "a;b=c")
        let sent = expect(ctx.respond(), "autocomplete")
        print(sent)
    })
    let n = expect(client.sync_guild_commands("111"), "sync")
    let raw = "INTERACTION_AUTOCOMPLETE|701|tok|audit|111|5001|User|$group=cases;$subcommand=search;$focused=query;$type=string;query=a%3Bb%3Dc"
    let a = expect(client.inject_mock(raw), "first")
    print(expect(client.inject_mock(raw), "duplicate"))
    let b = expect(client.inject_mock("INTERACTION_CMD|702|tok|audit|111|5001|User|$group=cases;$subcommand=search;query=result"), "submit")
    let handled = expect(client.start_for(2), "start")
    expect(client.shutdown(), "shutdown")
}
"#.replace("BRIDGE", bridge.to_str().unwrap());
    fs::write(app.join("src/main.krm"), source).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_kurumi"))
        .current_dir(&app)
        .args(["run", "src/main.krm"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "0\ncases\nsearch\nquery\na;b=c\n1\nexecuted\n"
    );
}

#[test]
fn moderation_checks_permissions_and_validates_mock_requests() {
    let (app, bridge) = sdk_project("moderation");
    let source = r#"import discord.client.Client

fn main() {
    let client = expect(Client.connect_mock("BRIDGE"), "connect")
    client.command("moderate", "Check", fn(ctx) {
        print(ctx.can_timeout)
        print(ctx.can_bulk_delete)
    })
    let a = expect(client.inject_mock("INTERACTION_CMD|701|tok|moderate|111|5001|User||false|false|true|true"), "permitted")
    let b = expect(client.inject_mock("INTERACTION_CMD|702|tok|moderate|111|5001|User|"), "legacy")
    let handled = expect(client.start_for(2), "start")
    let legacy_timeout = expect(client.moderate("timeout", "111", "222", "mock"), "legacy timeout")
    let legacy_bulk = expect(client.moderate("bulk_delete", "111", "222", "mock"), "legacy bulk")
    var ids: List<str> = ["18446744073709551614", "456"]
    print(expect(client.timeout("111", "222", 60, "spam"), "timeout"))
    print(expect(client.timeout("111", "222", 0, "clear"), "clear"))
    print(expect(client.bulk_delete("333", ids, "spam"), "delete"))
    if let Err(e) = client.timeout("111", "222", -1, "bad") { print("invalid duration") }
    ids.push("456")
    if let Err(e) = client.bulk_delete("333", ids, "bad") { print("duplicate") }
    expect(client.shutdown(), "shutdown")
}
"#.replace("BRIDGE", bridge.to_str().unwrap());
    fs::write(app.join("src/main.krm"), source).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_kurumi"))
        .current_dir(&app)
        .args(["run", "src/main.krm"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "true\ntrue\nfalse\nfalse\n1\n1\n1\ninvalid duration\nduplicate\n"
    );
}

#[test]
fn v2_menus_and_modals_round_trip_escaped_values() {
    let (app, bridge) = sdk_project("components-v2");
    let source = r#"import discord.client.Client
import discord.builders.ComponentsV2
import discord.builders.SelectMenuBuilder
import discord.builders.ModalBuilder
import discord.builders.ButtonBuilder

fn main() {
    let client = expect(Client.connect_mock("BRIDGE"), "connect")
    let menu = SelectMenuBuilder.new("topic", 2)
    menu.option("First", "a;b=c")
    menu.option("Second", "d|e")
    let panel = ComponentsV2.new()
    panel.text("Choose a topic")
    panel.select(menu)
    panel.button(ButtonBuilder.primary("help", "Help"))
    print(expect(client.send_v2("333", panel), "send"))
    client.command("panel", "Show", fn(ctx) {
        let msg = ComponentsV2.new()
        msg.text("Ready")
        print(expect(ctx.reply_v2(msg, true), "reply"))
    })
    client.on_component("topic", fn(ctx) {
        print(ctx.values.join(","))
        let modal = ModalBuilder.new("review", "Review")
        modal.input("notes", "Notes", true, true)
        print(expect(ctx.show_modal(modal), "modal"))
    })
    client.on_modal("review", fn(ctx) {
        print(unwrap_or(ctx.field("notes"), "missing"))
        print(unwrap_or(ctx.field("a;b"), "missing"))
        print(expect(ctx.reply_ephemeral("Saved"), "ack"))
    })
    let a = expect(client.inject_mock("INTERACTION_CMD|701|tok|panel|111|5001|User|"), "cmd")
    let b = expect(client.inject_mock("INTERACTION_COMP|702|tok|topic|111|5001|User|a%3Bb%3Dc;d%7Ce"), "menu")
    let c = expect(client.inject_mock("INTERACTION_MODAL|703|tok|review|111|5001|User|notes=x%3Dy%0Az;a%3Bb=ok"), "modal")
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
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "mock-msg-1\n1\na;b=c,d|e\n2\nx=y\nz\nok\n3\n"
    );
}

#[test]
fn limiter_separates_keys_and_preserves_active_or_cooling_entries() {
    let (app, _) = sdk_project("limiter");
    let source = r#"import discord.limits.CommandLimiter

fn main() {
    let gate = CommandLimiter.new(2, 10, 2)
    print(gate.try_acquire_at("a", 0))
    print(gate.try_acquire_at("a", 9))
    print(gate.try_acquire_at("b", 9))
    print(gate.try_acquire_at("a", 10))
    print(gate.try_acquire_at("a", 20))
    print(gate.release("a"))
    print(gate.try_acquire_at("a", 20))
    print(gate.release("b"))
    print(gate.try_acquire_at("c", 20))
    print(gate.try_acquire_at("d", 100))
    print(gate.release("c"))
    print(gate.release("c"))
    print(gate.try_acquire_at("e", 100))
    let cooldown = CommandLimiter.new(1, 10, 1)
    let first = cooldown.try_acquire_at("a", 0)
    let released = cooldown.release("a")
    print(cooldown.try_acquire_at("b", 9))
    print(cooldown.try_acquire_at("b", 10))
    let once = CommandLimiter.new(1, 0, 1)
    print(once.try_acquire("a"))
    print(once.try_acquire("a"))
    print(once.release("a"))
    print(once.try_acquire("b"))
}
"#;
    fs::write(app.join("src/main.krm"), source).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_kurumi"))
        .current_dir(&app)
        .args(["run", "src/main.krm"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "true\nfalse\ntrue\ntrue\nfalse\ntrue\ntrue\ntrue\ntrue\nfalse\ntrue\nfalse\ntrue\nfalse\ntrue\ntrue\nfalse\ntrue\ntrue\n"
    );
}

#[test]
fn simulator_round_trips_options_and_reports_queue_pressure() {
    let (app, bridge) = sdk_project("simulator");
    let source = r#"import discord.simulator.Simulator

fn main() {
    let sim = expect(Simulator.open("BRIDGE"), "open")
    sim.client.command("inspect", "Inspect", fn(ctx) {
        print(unwrap_or(ctx.options.string("te;xt=1"), "missing"))
        print(ctx.can_ban)
        let _ = expect(ctx.reply("ok"), "reply")
    })
    sim.client.on_message(fn(ctx) { print(ctx.content) })
    var opts: Map<str, str> = Map()
    opts.insert("te;xt=1", "x%7C|a=b;c\ntrue")
    let _ = expect(sim.message(1, 2, 3, "a|b"), "message")
    print(expect(sim.command(11, "inspect", 9, 3, opts), "command"))
    print(expect(sim.command(11, "inspect", 9, 3, opts), "duplicate"))
    print(expect(sim.drain(1), "first"))
    let stats = expect(sim.diagnostics(), "stats")
    print(stats.contains("queued=1"))
    print(stats.contains("dup_interactions=1"))
    print(stats.contains("replies=1"))
    print(expect(sim.drain(10), "rest"))
    sim.client.on_gateway(fn(tag, detail) { print(tag + " " + detail) })
    let disconnected = expect(sim.client.inject_mock("DISCONNECT|1001%7Cclosed"), "disconnect")
    let reconnecting = expect(sim.client.inject_mock("RECONNECT|gateway_requested"), "reconnect")
    let resumed = expect(sim.client.inject_mock("RECONNECT|resumed"), "resume")
    for i in 0..3 {
        let gateway_count = expect(sim.drain(1), "gateway")
        print(expect(sim.client.connection_state(), "state"))
    }
    let closed = expect(sim.client.shutdown(), "close")
}
"#
    .replace("BRIDGE", bridge.to_str().unwrap());
    fs::write(app.join("src/main.krm"), source).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_kurumi"))
        .current_dir(&app)
        .args(["run", "src/main.krm"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "true\nfalse\nx%7C|a=b;c\ntrue\nfalse\n1\ntrue\ntrue\ntrue\na|b\n1\nDISCONNECT 1001|closed\nDISCONNECTED\nRECONNECT gateway_requested\nRECONNECTING\nRECONNECT resumed\nMOCK_CONNECTED\n"
    );
}

#[test]
fn persistent_tasks_survive_reopen_and_fence_stale_workers() {
    let (app, _) = sdk_project("persistent");
    add_sqlite(&app);
    let source = r#"import sqlite.db.Database
import sqlite.tasks.TaskQueue

fn main() {
    let db = expect(Database.open("BRIDGE", "work.db"), "open")
    let queue = expect(TaskQueue.open(db), "queue")
    print(expect(queue.schedule("guild:42", "a\"b\nx", 10), "schedule"))
    print(expect(queue.schedule("guild:42", "changed", 0), "duplicate"))
    if let Some(early) = expect(queue.claim(9, 11), "early") { print("early") }
    let Some(first) = expect(queue.claim(10, 20), "claim") else { return }
    print(first.payload)
    expect(db.close(), "close")
    let other = expect(Database.open("BRIDGE", "work.db"), "reopen")
    let jobs = expect(TaskQueue.open(other), "queue")
    if let Some(busy) = expect(jobs.claim(19, 25), "busy") { print("busy") }
    let Some(next) = expect(jobs.claim(20, 25), "reclaim") else { return }
    print(next.attempt)
    print(expect(jobs.complete(first), "stale"))
    print(expect(jobs.retry(next, 30), "retry"))
    print(expect(jobs.complete(next), "released"))
    let Some(last) = expect(jobs.claim(30, 40), "again") else { return }
    print(expect(jobs.complete(last), "done"))
    print(expect(jobs.schedule("guild:42", "new", 30), "repeat"))
    let Some(fresh) = expect(jobs.claim(30, 40), "fresh") else { return }
    print(expect(jobs.complete(first), "stale id"))
    print(expect(jobs.complete(fresh), "done"))
    expect(other.close(), "close")
}
"#
    .replace(
        "BRIDGE",
        workspace_root()
            .join("target/debug/libkurumi_sqlite_bridge.so")
            .to_str()
            .unwrap(),
    );
    fs::write(app.join("src/main.krm"), source).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_kurumi"))
        .current_dir(&app)
        .args(["run", "src/main.krm"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "true\nfalse\na\"b\nx\n2\nfalse\ntrue\nfalse\ntrue\ntrue\nfalse\ntrue\n"
    );
}

#[test]
fn concurrent_workers_claim_once_and_recover_after_process_loss() {
    use std::io::{BufRead, BufReader, Write};
    use std::process::Stdio;

    let (app, _) = sdk_project("concurrent-lease");
    add_sqlite(&app);
    let source = r#"import sqlite.db.Database
import sqlite.tasks.TaskQueue
import std.env.args

fn main() {
    let db = expect(Database.open("BRIDGE", "race.db"), "open")
    let jobs = expect(TaskQueue.open(db), "queue")
    let mode = args()[1]
    if mode == "init" {
        print(expect(jobs.schedule("key", "body", 1), "schedule"))
    } else if mode == "recover" {
        if let Some(early) = expect(jobs.claim(9, 11), "early") { print("early") }
        let Some(task) = expect(jobs.claim(10, 20), "recover") else { return }
        print(task.attempt)
        print(expect(jobs.complete(task), "done"))
    } else {
        print("ready")
        expect(flush(), "ready")
        let go = expect(read_line(), "start")
        if let Some(task) = expect(jobs.claim(1, 10), "race") {
            print(task.attempt)
            expect(flush(), "claimed")
            let hold = expect(read_line(), "hold")
        } else {
            print("busy")
        }
    }
    expect(db.close(), "close")
}
"#
    .replace(
        "BRIDGE",
        workspace_root()
            .join("target/debug/libkurumi_sqlite_bridge.so")
            .to_str()
            .unwrap(),
    );
    fs::write(app.join("src/main.krm"), source).unwrap();
    let build = Command::new(env!("CARGO_BIN_EXE_kurumi"))
        .current_dir(&app)
        .args(["build", "src/main.krm"])
        .output()
        .unwrap();
    assert!(build.status.success(), "{build:?}");
    let run = |mode: &str| {
        let mut cmd = Command::new(app.join("src/main"));
        cmd.current_dir(&app).arg(mode);
        cmd
    };
    assert_eq!(run("init").output().unwrap().stdout, b"true\n");
    let mut workers = [0, 1].map(|_| {
        let mut child = run("worker")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        assert_eq!(lines.next().unwrap().unwrap(), "ready");
        (child, lines)
    });
    for (worker, _) in &mut workers {
        writeln!(worker.stdin.as_mut().unwrap(), "go").unwrap();
    }
    let mut results = workers.map(|(mut worker, mut lines)| {
        let result = lines.next().unwrap().unwrap();
        if result == "1" {
            worker.kill().unwrap();
        }
        let status = worker.wait().unwrap();
        assert_eq!(status.success(), result == "busy");
        result
    });
    results.sort();
    assert_eq!(results, ["1", "busy"]);
    let recovered = run("recover").output().unwrap();
    assert!(recovered.status.success(), "{recovered:?}");
    assert_eq!(recovered.stdout, b"2\ntrue\n");
}

#[test]
fn guards_role_changes_and_message_callbacks() {
    let (app, bridge) = sdk_project("resources");
    let code=r#"import discord.client.Client
fn main() {
    let bot = expect(Client.connect_mock("BRIDGE"), "open")
    bot.before_command(fn(ctx) { return ctx.can_manage_roles })
    bot.command("role", "Grant role", fn(ctx) {
        print(expect(bot.set_member_role("11", "12", "13", true, "granted"), "role"))
    })
    bot.on_message_change(fn(tag, channel, id, text) { print(f"{tag}:{channel}:{id}:{text}") })
    let a = expect(bot.inject_mock("INTERACTION_CMD|1|tok|role|11|12|user|"), "deny")
    let b = expect(bot.inject_mock("INTERACTION_CMD|2|tok|role|11|12|user||false|false|false|false|true"), "allow")
    let c = expect(bot.inject_mock("MESSAGE_UPDATE|22|33|test%7Cvalue"), "edit")
    let d = expect(bot.inject_mock("MESSAGE_DELETE|22|33"), "delete")
    print(expect(bot.start_for(4), "dispatch"))
    if let Err(e) = bot.set_member_role("11", "12", "11", true, "invalid") { print("everyone rejected") }
    if let Err(e) = bot.send_file("22", "../data", "x".to_bytes()) { print("invalid filename") }
    print(expect(bot.send_file("22", "file.txt", "hello".to_bytes()), "file"))
    expect(bot.shutdown(), "shutdown")
}
"#.replace("BRIDGE",bridge.to_str().unwrap());
    fs::write(app.join("src/main.krm"), code).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_kurumi"))
        .current_dir(&app)
        .args(["run", "src/main.krm"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "1\nMESSAGE_UPDATE:22:33:test|value\nMESSAGE_DELETE:22:33:\n4\neveryone rejected\ninvalid filename\nmock-msg-2\n"
    );
}

#[test]
fn standalone_discord_bots_run_offline() {
    let ws = workspace_root();
    let cli = env!("CARGO_BIN_EXE_kurumi");
    let (app, bridge) = sdk_project("standalone");
    add_sqlite(&app);
    let lib = ws.join("target/debug/libkurumi_sqlite_bridge.so");
    let kit = ws.join("examples/discord/botkit");
    let add = Command::new(cli)
        .current_dir(&app)
        .args(["add", "botkit", "--path"])
        .arg(kit)
        .output()
        .unwrap();
    assert!(add.status.success(), "{add:?}");
    for (name, expected, sqlite) in [
        ("minimal", "pong\n1\n", false),
        ("moderation", "denied\nmuted\n2\n", false),
        ("stateful", "denied\nconfirmed\n3\n", false),
        ("tickets", "opened\nnot found\nclosed\n3\n", true),
        ("database", "[{\"visits\":1}]\n1\n", true),
        ("scheduled", "queued\nalready queued\ntrue\n3\n", true),
    ] {
        let example = ws.join("examples/discord").join(name);
        let check = Command::new(cli)
            .current_dir(&example)
            .args(["check", "--offline"])
            .output()
            .unwrap();
        assert!(check.status.success(), "{name} {check:?}");
        let entry = format!("src/{name}.krm");
        fs::copy(example.join("src/main.krm"), app.join(&entry)).unwrap();
        let build = Command::new(cli)
            .current_dir(&app)
            .args(["build", &entry])
            .output()
            .unwrap();
        assert!(build.status.success(), "{name} {build:?}");
        let mut run = Command::new(app.join("src").join(name));
        run.env_remove("DISCORD_TOKEN").arg(&bridge);
        if sqlite {
            run.arg(&lib).arg(app.join(format!("{name}.sqlite")));
        }
        let out = run.output().unwrap();
        assert!(out.status.success(), "{name} {out:?}");
        assert_eq!(String::from_utf8_lossy(&out.stdout), expected, "{name}");
        if name == "database" {
            let again = run.output().unwrap();
            assert!(again.status.success(), "{again:?}");
            assert_eq!(again.stdout, b"[{\"visits\":2}]\n1\n");
        }
    }
}

#[test]
fn dynamic_components_share_handlers_and_exact_matches_win() {
    let (app, bridge) = sdk_project("component-routes");
    let code = r#"import discord.client.Client
import discord.builders.StatefulComponentStore

fn main() {
    let bot = expect(Client.connect_mock("BRIDGE"), "open")
    let store = StatefulComponentStore.new(4)
    print(bot.on_component_prefix("", fn(click) { print("unexpected") }))
    print(bot.on_component_prefix("item-", fn(click) { print("fallback") }))
    print(bot.on_component_prefix("item-edit-", fn(click) {
        print(unwrap_or(store.authorize_and_get(click.custom_id, click.user.id, 10), "denied"))
    }))
    bot.on_component("item-edit-fixed", fn(click) { print("exact") })
    let added = store.register("item-edit-5", "44", "owner", 11)
    let a = expect(bot.inject_mock("INTERACTION_COMP|1|a|item-edit-fixed|11|44|User"), "exact")
    let b = expect(bot.inject_mock("INTERACTION_COMP|2|b|item-edit-5|11|55|Other"), "other")
    let c = expect(bot.inject_mock("INTERACTION_COMP|3|c|item-edit-5|11|44|User"), "owner")
    let d = expect(bot.inject_mock("INTERACTION_COMP|4|d|item-read-6|11|44|User"), "fallback")
    print(expect(bot.start_for(4), "dispatch"))
    print(store.sweep_expired(12))
    for i in 0..16 {
        let key = f"item-edit-{i}"
        let ok = store.register(key, "44", "edit", 20)
        let removed = store.sweep_expired(21)
    }
    print(store.sessions.len())
    print(bot.component_handlers.len())
    print(bot.component_prefixes.len())
    expect(bot.shutdown(), "shutdown")
}
"#
    .replace("BRIDGE", bridge.to_str().unwrap());
    fs::write(app.join("src/main.krm"), code).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_kurumi"))
        .current_dir(&app)
        .args(["run", "src/main.krm"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        out.stdout,
        b"false\ntrue\ntrue\nexact\ndenied\nowner\nfallback\n4\n1\n0\n1\n2\n"
    );
}
