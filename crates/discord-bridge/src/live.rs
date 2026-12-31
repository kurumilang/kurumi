//! Real Tokio + Twilight 0.18 Discord Gateway & HTTP transport.
//!
//! Safety & security invariants:
//! - Strictly separated from mock transport; never runs during mock tests.
//! - Bot tokens are validated for basic format and never logged, echoed, or included in errors.
//! - Default intents are minimal (`GUILDS | GUILD_MESSAGES`); privileged intents such as
//!   `MESSAGE_CONTENT` require explicit opt-in via bitflag.
//! - Default `AllowedMentions` is empty (disables `@everyone`/`@here`/role pings by default).
//! - All Discord snowflake IDs are serialized as lossless decimal strings (never `f64`).
//! - Graceful shutdown cancels the Tokio Gateway task via `tokio::sync::watch` and closes
//!   the shard cleanly before joining the runtime.

use std::{sync::Arc, time::Duration};

use tokio::{runtime::Runtime, sync::watch};
use twilight_gateway::{
    CloseFrame, Event, EventTypeFlags, Intents, Shard, ShardId, StreamExt,
    error::ReceiveMessageErrorType,
};
use twilight_http::{Client as HttpClient, request::AuditLogReason};
use twilight_model::guild::Permissions;
use twilight_model::{
    application::{
        command::{
            Command, CommandOption, CommandOptionChoice, CommandOptionChoiceValue,
            CommandOptionType, CommandType,
        },
        interaction::{
            InteractionData,
            application_command::{CommandDataOption, CommandOptionValue},
        },
    },
    channel::message::{
        AllowedMentions, Component, Embed, MessageFlags,
        component::{ActionRow, Button, ButtonStyle},
        embed::EmbedFooter,
    },
    http::interaction::{InteractionResponse, InteractionResponseData, InteractionResponseType},
    id::{
        Id,
        marker::{
            ApplicationMarker, ChannelMarker, GuildMarker, InteractionMarker, MessageMarker,
            UserMarker,
        },
    },
};

use crate::queue::{
    BoundedEventQueue, ConnectionState, EventPriority, encode_option_part, encode_wire_field,
};

/// Default safe minimum intents: GUILDS | GUILD_MESSAGES.
pub const INTENT_FLAG_MESSAGE_CONTENT: i64 = 1 << 0;
pub const INTENT_FLAG_GUILD_MEMBERS: i64 = 1 << 1;
pub const INTENT_FLAG_GUILD_VOICE_STATES: i64 = 1 << 2;

pub fn build_intents(flags: i64) -> Intents {
    let mut intents = Intents::GUILDS | Intents::GUILD_MESSAGES;
    if (flags & INTENT_FLAG_MESSAGE_CONTENT) != 0 {
        intents |= Intents::MESSAGE_CONTENT;
    }
    if (flags & INTENT_FLAG_GUILD_MEMBERS) != 0 {
        intents |= Intents::GUILD_MEMBERS;
    }
    if (flags & INTENT_FLAG_GUILD_VOICE_STATES) != 0 {
        intents |= Intents::GUILD_VOICE_STATES;
    }
    intents
}

/// Validates a bot token format without ever echoing the token in error messages.
pub fn validate_bot_token(raw: &str) -> Result<String, String> {
    let token = raw.trim();
    if token.is_empty() {
        return Err("missing Discord bot token (set DISCORD_TOKEN)".to_string());
    }
    if token.starts_with("Bearer ") {
        return Err("OAuth bearer or user tokens are not supported; use a Bot token".to_string());
    }
    // Strip optional "Bot " prefix before whitespace validation (twilight-http adds "Bot ").
    let cleaned = token.strip_prefix("Bot ").map(str::trim).unwrap_or(token);
    if cleaned.is_empty() {
        return Err("missing Discord bot token (set DISCORD_TOKEN)".to_string());
    }
    if cleaned == "MOCK_TRANSPORT" {
        return Err("MOCK_TRANSPORT cannot be used with live Discord transport".to_string());
    }
    if cleaned.chars().any(char::is_whitespace) {
        return Err("Discord bot token contains invalid whitespace".to_string());
    }
    if cleaned.len() < 20 || cleaned.split('.').count() < 3 {
        return Err("Discord bot token format appears invalid".to_string());
    }
    Ok(cleaned.to_string())
}

/// Build a client with an empty default `AllowedMentions` so every message,
/// followup, interaction edit and message edit disables ping parsing unless
/// a request explicitly overrides it.
fn build_http_client(token: String, proxy_host: Option<String>) -> HttpClient {
    let mut builder = HttpClient::builder()
        .token(token)
        .default_allowed_mentions(AllowedMentions::default());
    if let Some(proxy_host) = proxy_host {
        builder = builder.proxy(proxy_host, true);
    }
    builder.build()
}

pub struct LiveTransport {
    pub runtime: Runtime,
    pub http: Arc<HttpClient>,
    pub token: String,
    pub intents: Intents,
    pub shutdown_tx: std::sync::Mutex<Option<watch::Sender<bool>>>,
    pub gateway_task: std::sync::Mutex<Option<tokio::task::JoinHandle<()>>>,
}

impl LiveTransport {
    pub fn new(token: String, intent_flags: i64) -> Result<Self, String> {
        static TLS_INIT: std::sync::OnceLock<()> = std::sync::OnceLock::new();
        TLS_INIT.get_or_init(|| {
            #[allow(deprecated)]
            let _ = rustls::crypto::ring::default_provider().install_default();
        });
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("kurumi-discord-rt")
            .enable_all()
            .build()
            .map_err(|e| format!("failed to build Tokio runtime: {e}"))?;
        let http = {
            let _guard = runtime.enter();
            Arc::new(build_http_client(token.clone(), None))
        };
        Ok(Self {
            runtime,
            http,
            token,
            intents: build_intents(intent_flags),
            shutdown_tx: std::sync::Mutex::new(None),
            gateway_task: std::sync::Mutex::new(None),
        })
    }

    pub fn start_gateway(&self, queue: Arc<BoundedEventQueue>) -> Result<(), String> {
        if self
            .gateway_task
            .lock()
            .map_err(|_| "gateway task lock poisoned".to_string())?
            .is_some()
        {
            return Err("live Discord gateway is already running".to_string());
        }
        let (tx, mut rx) = watch::channel(false);
        let token = self.token.clone();
        let intents = self.intents;
        queue.set_state(ConnectionState::Connecting);

        let handle = self.runtime.spawn(async move {
            let mut shard = Shard::new(ShardId::ONE, token, intents);
            let mut backoff_secs: u64 = 1;

            loop {
                tokio::select! {
                    changed = rx.changed() => {
                        if changed.is_err() || *rx.borrow() {
                            shard.close(CloseFrame::NORMAL);
                            break;
                        }
                    }
                    item = shard.next_event(EventTypeFlags::all()) => {
                        let Some(result) = item else {
                            queue.set_state(ConnectionState::Disconnected);
                            queue.push(EventPriority::High, "DISCONNECT|stream_ended".to_string());
                            break;
                        };
                        match result {
                            Ok(event) => {
                                backoff_secs = 1;
                                let is_fatal_close = matches!(
                                    &event,
                                    Event::GatewayClose(Some(frame))
                                        if matches!(frame.code, 4004 | 4010..=4014)
                                );
                                forward_twilight_event(&queue, event);
                                if is_fatal_close {
                                    break;
                                }
                            }
                            Err(err) => {
                                let msg = encode_wire_field(&err.to_string());
                                queue.push(EventPriority::High, format!("ERROR|gateway|{msg}"));
                                if matches!(err.kind(), ReceiveMessageErrorType::Reconnect) {
                                    queue.set_state(ConnectionState::Reconnecting);
                                    tokio::select! {
                                        _ = tokio::time::sleep(Duration::from_secs(backoff_secs)) => {}
                                        _ = rx.changed() => {
                                            if *rx.borrow() {
                                                shard.close(CloseFrame::NORMAL);
                                                break;
                                            }
                                        }
                                    }
                                    backoff_secs = (backoff_secs * 2).min(60);
                                }
                            }
                        }
                    }
                }
            }
            queue.mark_shutdown();
        });

        if let Ok(mut slot) = self.shutdown_tx.lock() {
            *slot = Some(tx);
        }
        if let Ok(mut slot) = self.gateway_task.lock() {
            *slot = Some(handle);
        }
        Ok(())
    }

    pub fn shutdown(&self, queue: &BoundedEventQueue) {
        queue.mark_shutdown();
        if let Ok(mut slot) = self.shutdown_tx.lock()
            && let Some(tx) = slot.take()
        {
            let _ = tx.send(true);
        }
        let task = self
            .gateway_task
            .lock()
            .ok()
            .and_then(|mut slot| slot.take());
        if let Some(task) = task {
            self.runtime.block_on(async {
                let _ = tokio::time::timeout(Duration::from_secs(3), task).await;
            });
        }
    }

    pub fn resolve_application_id(
        &self,
        queue: &BoundedEventQueue,
    ) -> Result<Id<ApplicationMarker>, String> {
        if let Some(id) = queue.application_id() {
            return Ok(Id::new(id));
        }
        let http = Arc::clone(&self.http);
        let app_id = self.runtime.block_on(async move {
            let resp = http
                .current_user_application()
                .await
                .map_err(|e| format!("failed to fetch bot application: {e}"))?;
            let app = resp
                .model()
                .await
                .map_err(|e| format!("failed to decode bot application: {e}"))?;
            Ok::<u64, String>(app.id.get())
        })?;
        queue.set_application_id(app_id);
        Ok(Id::new(app_id))
    }

    pub fn sync_guild_commands(
        &self,
        queue: &BoundedEventQueue,
        guild_id_str: &str,
        commands_json: &str,
    ) -> Result<i64, String> {
        let guild_id = parse_snowflake::<GuildMarker>(guild_id_str, "guild_id")?;
        let app_id = self.resolve_application_id(queue)?;
        let commands = parse_command_specs(commands_json)?;
        let count = commands.len() as i64;
        let http = Arc::clone(&self.http);
        self.runtime.block_on(async move {
            let api = http.interaction(app_id);
            let current = api
                .guild_commands(guild_id)
                .await
                .map_err(|_| "failed to read guild commands")?
                .models()
                .await
                .map_err(|_| "invalid guild command response")?;
            if same_commands(&current, &commands) {
                return Ok(());
            }
            api.set_guild_commands(guild_id, &commands)
                .await
                .map_err(|e| format!("failed to sync guild slash commands: {e}"))?;
            Ok::<(), String>(())
        })?;
        Ok(count)
    }

    pub fn moderate(
        &self,
        action: &str,
        guild: &str,
        target: &str,
        reason: &str,
    ) -> Result<i64, String> {
        let guild = parse_snowflake::<GuildMarker>(guild, "guild_id")?;
        let user = parse_snowflake::<UserMarker>(target, "target_id")?;
        self.runtime.block_on(async {
            match action {
                "kick" => {
                    self.http
                        .remove_guild_member(guild, user)
                        .reason(reason)
                        .await
                }
                "ban" => self.http.create_ban(guild, user).reason(reason).await,
                "unban" => self.http.delete_ban(guild, user).reason(reason).await,
                _ => return Err("unsupported live moderation action".to_string()),
            }
            .map_err(|_| format!("Discord rejected {action} or the request failed"))?;
            Ok(1)
        })
    }

    pub fn reply_interaction(
        &self,
        queue: &BoundedEventQueue,
        payload_json: &str,
    ) -> Result<i64, String> {
        let v: serde_json::Value = serde_json::from_str(payload_json)
            .map_err(|e| format!("invalid interaction JSON: {e}"))?;
        let interaction_id = parse_snowflake::<InteractionMarker>(
            v.get("interaction_id")
                .and_then(|s| s.as_str())
                .unwrap_or(""),
            "interaction_id",
        )?;
        let interaction_token = v
            .get("token")
            .and_then(|s| s.as_str())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "missing interaction token".to_string())?
            .to_string();
        let kind_str = v.get("kind").and_then(|s| s.as_str()).unwrap_or("reply");
        let content = v
            .get("content")
            .and_then(|s| s.as_str())
            .map(ToString::to_string);
        let ephemeral = v
            .get("ephemeral")
            .and_then(|b| b.as_bool())
            .unwrap_or(false);
        let embeds = parse_embeds(&v);
        let components = parse_button_components(&v);
        let app_id = self.resolve_application_id(queue)?;

        let http = Arc::clone(&self.http);
        self.runtime.block_on(async move {
            let client = http.interaction(app_id);
            match kind_str {
                "defer" => {
                    let flags = if ephemeral {
                        Some(MessageFlags::EPHEMERAL)
                    } else {
                        None
                    };
                    let resp = InteractionResponse {
                        kind: InteractionResponseType::DeferredChannelMessageWithSource,
                        data: flags.map(|f| InteractionResponseData {
                            flags: Some(f),
                            ..Default::default()
                        }),
                    };
                    client
                        .create_response(interaction_id, &interaction_token, &resp)
                        .await
                        .map_err(|e| format!("failed to defer interaction: {e}"))?;
                }
                "edit" => {
                    let mut req = client.update_response(&interaction_token);
                    if let Some(ref c) = content {
                        req = req.content(Some(c));
                    }
                    if !embeds.is_empty() {
                        req = req.embeds(Some(&embeds));
                    }
                    if !components.is_empty() {
                        req = req.components(Some(&components));
                    }
                    req.await
                        .map_err(|e| format!("failed to edit interaction response: {e}"))?;
                }
                "delete" => {
                    client
                        .delete_response(&interaction_token)
                        .await
                        .map_err(|e| format!("failed to delete interaction response: {e}"))?;
                }
                "followup" => {
                    let mut req = client.create_followup(&interaction_token);
                    if let Some(ref c) = content {
                        req = req.content(c);
                    }
                    if ephemeral {
                        req = req.flags(MessageFlags::EPHEMERAL);
                    }
                    if !embeds.is_empty() {
                        req = req.embeds(&embeds);
                    }
                    if !components.is_empty() {
                        req = req.components(&components);
                    }
                    req.await
                        .map_err(|e| format!("failed to send interaction followup: {e}"))?;
                }
                _ => {
                    let flags = if ephemeral {
                        Some(MessageFlags::EPHEMERAL)
                    } else {
                        None
                    };
                    let data = InteractionResponseData {
                        allowed_mentions: Some(AllowedMentions::default()),
                        components: (!components.is_empty()).then_some(components),
                        content,
                        embeds: (!embeds.is_empty()).then_some(embeds),
                        flags,
                        ..Default::default()
                    };
                    let resp = InteractionResponse {
                        kind: InteractionResponseType::ChannelMessageWithSource,
                        data: Some(data),
                    };
                    client
                        .create_response(interaction_id, &interaction_token, &resp)
                        .await
                        .map_err(|e| format!("failed to reply to interaction: {e}"))?;
                }
            }
            Ok::<(), String>(())
        })?;
        Ok(1)
    }

    pub fn send_message_rich(&self, payload_json: &str) -> Result<String, String> {
        let v: serde_json::Value =
            serde_json::from_str(payload_json).map_err(|e| format!("invalid message JSON: {e}"))?;
        let channel_id = parse_snowflake::<ChannelMarker>(
            v.get("channel_id").and_then(|s| s.as_str()).unwrap_or(""),
            "channel_id",
        )?;
        let content = v
            .get("content")
            .and_then(|s| s.as_str())
            .map(ToString::to_string);
        let embeds = parse_embeds(&v);
        let components = parse_button_components(&v);
        // Safe default: empty AllowedMentions prevents accidental @everyone/@here/role pings.
        let allowed_mentions = AllowedMentions::default();

        let http = Arc::clone(&self.http);
        let msg_id = self.runtime.block_on(async move {
            let mut req = http
                .create_message(channel_id)
                .allowed_mentions(Some(&allowed_mentions));
            if let Some(ref c) = content {
                req = req.content(c);
            }
            if !embeds.is_empty() {
                req = req.embeds(&embeds);
            }
            if !components.is_empty() {
                req = req.components(&components);
            }
            let resp = req
                .await
                .map_err(|e| format!("failed to send Discord message: {e}"))?;
            let msg = resp
                .model()
                .await
                .map_err(|e| format!("failed to decode sent message: {e}"))?;
            Ok::<String, String>(msg.id.get().to_string())
        })?;
        Ok(msg_id)
    }

    pub fn edit_message(&self, payload_json: &str) -> Result<i64, String> {
        let v: serde_json::Value =
            serde_json::from_str(payload_json).map_err(|e| format!("invalid edit JSON: {e}"))?;
        let channel_id = parse_snowflake::<ChannelMarker>(
            v.get("channel_id").and_then(|s| s.as_str()).unwrap_or(""),
            "channel_id",
        )?;
        let message_id = parse_snowflake::<MessageMarker>(
            v.get("message_id").and_then(|s| s.as_str()).unwrap_or(""),
            "message_id",
        )?;
        let content = v
            .get("content")
            .and_then(|s| s.as_str())
            .map(ToString::to_string);
        let http = Arc::clone(&self.http);
        self.runtime.block_on(async move {
            let mut req = http.update_message(channel_id, message_id);
            if let Some(ref c) = content {
                req = req.content(Some(c));
            }
            req.await
                .map_err(|e| format!("failed to edit Discord message: {e}"))?;
            Ok::<(), String>(())
        })?;
        Ok(1)
    }

    pub fn delete_message(&self, payload_json: &str) -> Result<i64, String> {
        let v: serde_json::Value =
            serde_json::from_str(payload_json).map_err(|e| format!("invalid delete JSON: {e}"))?;
        let channel_id = parse_snowflake::<ChannelMarker>(
            v.get("channel_id").and_then(|s| s.as_str()).unwrap_or(""),
            "channel_id",
        )?;
        let message_id = parse_snowflake::<MessageMarker>(
            v.get("message_id").and_then(|s| s.as_str()).unwrap_or(""),
            "message_id",
        )?;
        let http = Arc::clone(&self.http);
        self.runtime.block_on(async move {
            http.delete_message(channel_id, message_id)
                .await
                .map_err(|e| format!("failed to delete Discord message: {e}"))?;
            Ok::<(), String>(())
        })?;
        Ok(1)
    }
}

fn parse_snowflake<T>(raw: &str, field: &str) -> Result<Id<T>, String> {
    let parsed: u64 = raw
        .trim()
        .parse()
        .map_err(|_| format!("invalid Discord snowflake for {field}"))?;
    Id::new_checked(parsed).ok_or_else(|| format!("Discord snowflake {field} must be non-zero"))
}

fn parse_embeds(v: &serde_json::Value) -> Vec<Embed> {
    let Some(arr) = v.get("embeds").and_then(|e| e.as_array()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in arr.iter().take(10) {
        let title = item
            .get("title")
            .and_then(|s| s.as_str())
            .map(ToString::to_string);
        let description = item
            .get("description")
            .and_then(|s| s.as_str())
            .map(ToString::to_string);
        let color = item.get("color").and_then(|c| c.as_u64()).map(|c| c as u32);
        let footer = item
            .get("footer")
            .and_then(|s| s.as_str())
            .map(|text| EmbedFooter {
                icon_url: None,
                proxy_icon_url: None,
                text: text.to_string(),
            });
        out.push(Embed {
            author: None,
            color,
            description,
            fields: Vec::new(),
            flags: None,
            footer,
            image: None,
            kind: "rich".to_string(),
            provider: None,
            thumbnail: None,
            timestamp: None,
            title,
            url: None,
            video: None,
        });
    }
    out
}

fn parse_button_components(v: &serde_json::Value) -> Vec<Component> {
    let Some(arr) = v.get("buttons").and_then(|b| b.as_array()) else {
        return Vec::new();
    };
    let mut buttons = Vec::new();
    for item in arr.iter().take(5) {
        let custom_id = item
            .get("custom_id")
            .and_then(|s| s.as_str())
            .unwrap_or("btn")
            .to_string();
        let label = item
            .get("label")
            .and_then(|s| s.as_str())
            .unwrap_or("Button")
            .to_string();
        let style = match item
            .get("style")
            .and_then(|s| s.as_str())
            .unwrap_or("primary")
        {
            "secondary" => ButtonStyle::Secondary,
            "success" => ButtonStyle::Success,
            "danger" => ButtonStyle::Danger,
            _ => ButtonStyle::Primary,
        };
        buttons.push(Component::Button(Button {
            custom_id: Some(custom_id),
            disabled: false,
            emoji: None,
            id: None,
            label: Some(label),
            sku_id: None,
            style,
            url: None,
        }));
    }
    if buttons.is_empty() {
        return Vec::new();
    }
    vec![Component::ActionRow(ActionRow {
        components: buttons,
        id: None,
    })]
}

// Guild command IDs, versions and ordering are assigned by Discord.
// Option order is visible to users, so keep it significant.
fn same_commands(current: &[Command], desired: &[Command]) -> bool {
    current.len() == desired.len()
        && desired.iter().all(|cmd| {
            current.iter().any(|old| {
                old.kind == cmd.kind
                    && old.name == cmd.name
                    && old.description == cmd.description
                    && old.default_member_permissions == cmd.default_member_permissions
                    && old.nsfw.unwrap_or(false) == cmd.nsfw.unwrap_or(false)
                    && same_options(&old.options, &cmd.options)
            })
        })
}

fn same_options(a: &[CommandOption], b: &[CommandOption]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(a, b)| {
            let mut a = a.clone();
            let mut b = b.clone();
            let children_a = a.options.take().unwrap_or_default();
            let children_b = b.options.take().unwrap_or_default();
            for opt in [&mut a, &mut b] {
                opt.required = opt.required.filter(|v| *v);
                opt.autocomplete = opt.autocomplete.filter(|v| *v);
                if opt.choices.as_ref().is_some_and(Vec::is_empty) {
                    opt.choices = None;
                }
            }
            a == b && same_options(&children_a, &children_b)
        })
}

fn parse_options(spec: &serde_json::Value, nested: bool) -> Result<Vec<CommandOption>, String> {
    let mut options = Vec::new();
    if let Some(raw) = spec.get("options") {
        let opt_arr = raw.as_array().ok_or("expected an options array")?;
        if opt_arr.len() > 25 {
            return Err("too many command options".into());
        }
        for opt in opt_arr {
            let opt_name = opt
                .get("name")
                .and_then(|s| s.as_str())
                .filter(|s| !s.is_empty())
                .ok_or("missing option name")?
                .to_string();
            let opt_desc = opt
                .get("description")
                .and_then(|s| s.as_str())
                .unwrap_or("Option")
                .to_string();
            let required = opt
                .get("required")
                .and_then(|b| b.as_bool())
                .unwrap_or(false);
            let kind = match opt.get("type").and_then(|s| s.as_str()).unwrap_or("string") {
                "integer" => CommandOptionType::Integer,
                "boolean" => CommandOptionType::Boolean,
                "user" => CommandOptionType::User,
                "channel" => CommandOptionType::Channel,
                "role" => CommandOptionType::Role,
                "mentionable" => CommandOptionType::Mentionable,
                "attachment" => CommandOptionType::Attachment,
                "number" => CommandOptionType::Number,
                "string" => CommandOptionType::String,
                "subcommand" if !nested => CommandOptionType::SubCommand,
                _ => return Err(format!("unsupported option type for {opt_name}")),
            };
            let choices = opt.get("choices").and_then(|c| c.as_array()).map(|list| {
                list.iter()
                    .filter_map(|entry| {
                        let cname = entry.get("name")?.as_str()?.to_string();
                        let value = if let Some(s) = entry.get("value").and_then(|v| v.as_str()) {
                            CommandOptionChoiceValue::String(s.to_string())
                        } else {
                            let i = entry.get("value").and_then(|v| v.as_i64())?;
                            CommandOptionChoiceValue::Integer(i)
                        };
                        Some(CommandOptionChoice {
                            name: cname,
                            name_localizations: None,
                            value,
                        })
                    })
                    .collect::<Vec<_>>()
            });
            options.push(CommandOption {
                autocomplete: None,
                channel_types: None,
                choices,
                description: opt_desc,
                description_localizations: None,
                file_types: None,
                kind,
                max_length: None,
                max_value: None,
                min_length: None,
                min_value: None,
                name: opt_name,
                name_localizations: None,
                options: if kind == CommandOptionType::SubCommand {
                    Some(parse_options(opt, true)?)
                } else {
                    if opt.get("options").is_some() {
                        return Err("only subcommands can contain options".into());
                    }
                    None
                },
                required: (kind != CommandOptionType::SubCommand).then_some(required),
            });
        }
    }

    let subcommands = options
        .iter()
        .filter(|o| o.kind == CommandOptionType::SubCommand)
        .count();
    if subcommands != 0 && subcommands != options.len() {
        return Err("cannot mix subcommands and value options".into());
    }
    Ok(options)
}

pub fn parse_command_specs(commands_json: &str) -> Result<Vec<Command>, String> {
    let arr: Vec<serde_json::Value> =
        serde_json::from_str(commands_json).map_err(|e| format!("invalid commands JSON: {e}"))?;
    let mut commands = Vec::with_capacity(arr.len());
    for spec in arr {
        let name = spec
            .get("name")
            .and_then(|s| s.as_str())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "slash command missing name".to_string())?
            .to_string();
        if commands.iter().any(|c: &Command| c.name == name) {
            return Err(format!("duplicate command {name}"));
        }
        let description = spec
            .get("description")
            .and_then(|s| s.as_str())
            .unwrap_or("Kurumi slash command")
            .to_string();
        let options = parse_options(&spec, false)?;
        #[allow(deprecated)]
        commands.push(Command {
            application_id: None,
            contexts: None,
            default_member_permissions: None,
            description,
            description_localizations: None,
            dm_permission: None,
            guild_id: None,
            id: None,
            integration_types: None,
            kind: CommandType::ChatInput,
            name,
            name_localizations: None,
            nsfw: None,
            options,
            version: Id::new(1),
        });
    }
    Ok(commands)
}

fn forward_twilight_event(queue: &BoundedEventQueue, event: Event) {
    match event {
        Event::Ready(ready) => {
            queue.set_state(ConnectionState::Connected);
            queue.set_application_id(ready.application.id.get());
            let tag = format!(
                "{}|{}|{}",
                encode_wire_field(&ready.user.name),
                ready.user.id.get(),
                ready.application.id.get()
            );
            queue.push(EventPriority::High, format!("READY|{tag}"));
        }
        Event::Resumed => {
            queue.set_state(ConnectionState::Connected);
            queue.push(EventPriority::High, "RECONNECT|resumed".to_string());
        }
        Event::GatewayReconnect => {
            queue.set_state(ConnectionState::Reconnecting);
            queue.push(
                EventPriority::High,
                "RECONNECT|gateway_requested".to_string(),
            );
        }
        Event::GatewayClose(frame) => {
            queue.set_state(ConnectionState::Disconnected);
            let reason = frame
                .map(|f| format!("{}:{}", f.code, encode_wire_field(&f.reason)))
                .unwrap_or_else(|| "closed".to_string());
            queue.push(EventPriority::High, format!("DISCONNECT|{reason}"));
        }
        Event::MessageCreate(msg) => {
            // Skip bot's own messages to avoid reply loops.
            if msg.author.bot {
                return;
            }
            let rec = format!(
                "MESSAGE_CREATE|{}|{}|{}|{}",
                msg.channel_id.get(),
                msg.id.get(),
                msg.author.id.get(),
                encode_wire_field(&msg.content)
            );
            queue.push(EventPriority::Normal, rec);
        }
        Event::MessageUpdate(upd) => {
            let content = encode_wire_field(&upd.content);
            let rec = format!(
                "MESSAGE_UPDATE|{}|{}|{}",
                upd.channel_id.get(),
                upd.id.get(),
                content
            );
            queue.push(EventPriority::Normal, rec);
        }
        Event::MessageDelete(del) => {
            let rec = format!("MESSAGE_DELETE|{}|{}", del.channel_id.get(), del.id.get());
            queue.push(EventPriority::Normal, rec);
        }
        Event::InteractionCreate(inter) => {
            let id_str = inter.id.get().to_string();
            let token = encode_wire_field(&inter.token);
            let guild_id = inter
                .guild_id
                .map(|g| g.get().to_string())
                .unwrap_or_default();
            let user_id = inter
                .author_id()
                .map(|u| u.get().to_string())
                .unwrap_or_default();
            let username = inter
                .member
                .as_ref()
                .and_then(|m| m.user.as_ref())
                .or(inter.user.as_ref())
                .map(|u| encode_wire_field(&u.name))
                .unwrap_or_default();

            match inter.data.as_ref() {
                Some(InteractionData::ApplicationCommand(cmd)) => {
                    // Autocomplete requests must never execute the command.
                    if inter.kind != twilight_model::application::interaction::InteractionType::ApplicationCommand {
                        return;
                    }
                    let member = inter
                        .member
                        .as_ref()
                        .and_then(|m| m.permissions)
                        .unwrap_or_else(Permissions::empty);
                    let app = inter.app_permissions.unwrap_or_else(Permissions::empty);
                    let kick = can_moderate(member, app, Permissions::KICK_MEMBERS);
                    let ban = can_moderate(member, app, Permissions::BAN_MEMBERS);
                    let mut pairs = Vec::new();
                    encode_options(&cmd.options, &mut pairs);
                    let opts = pairs.join(";");
                    let rec = format!(
                        "INTERACTION_CMD|{id_str}|{token}|{}|{guild_id}|{user_id}|{username}|{opts}|{kick}|{ban}",
                        encode_wire_field(&cmd.name)
                    );
                    let _ = queue.push_interaction(&id_str, rec);
                }
                Some(InteractionData::MessageComponent(comp)) => {
                    let rec = format!(
                        "INTERACTION_COMP|{id_str}|{token}|{}|{guild_id}|{user_id}|{username}",
                        encode_wire_field(&comp.custom_id)
                    );
                    let _ = queue.push_interaction(&id_str, rec);
                }
                _ => {}
            }
        }
        Event::GuildCreate(guild) => {
            let rec = format!(
                "GUILD_CREATE|{}|{}",
                guild.id().get(),
                encode_wire_field(match guild.as_ref() {
                    twilight_model::gateway::payload::incoming::GuildCreate::Available(g) => {
                        g.name.as_str()
                    }
                    twilight_model::gateway::payload::incoming::GuildCreate::Unavailable(_) => {
                        "unavailable"
                    }
                })
            );
            queue.push(EventPriority::Normal, rec);
        }
        Event::GuildDelete(guild) => {
            let rec = format!("GUILD_DELETE|{}", guild.id.get());
            queue.push(EventPriority::Normal, rec);
        }
        Event::MemberAdd(m) => {
            let rec = format!(
                "GUILD_MEMBER_ADD|{}|{}|{}",
                m.guild_id.get(),
                m.user.id.get(),
                encode_wire_field(&m.user.name)
            );
            queue.push(EventPriority::Normal, rec);
        }
        Event::MemberRemove(m) => {
            let rec = format!(
                "GUILD_MEMBER_REMOVE|{}|{}|{}",
                m.guild_id.get(),
                m.user.id.get(),
                encode_wire_field(&m.user.name)
            );
            queue.push(EventPriority::Normal, rec);
        }
        Event::VoiceStateUpdate(v) => {
            let ch = v
                .channel_id
                .map(|c| c.get().to_string())
                .unwrap_or_else(|| "none".to_string());
            let gid = v.guild_id.map(|g| g.get().to_string()).unwrap_or_default();
            let rec = format!("VOICE_STATE_UPDATE|{gid}|{}|{ch}", v.user_id.get());
            queue.push(EventPriority::Normal, rec);
        }
        _ => {}
    }
}

fn can_moderate(member: Permissions, app: Permissions, permission: Permissions) -> bool {
    [member, app]
        .iter()
        .all(|p| p.intersects(Permissions::ADMINISTRATOR | permission))
}

fn encode_options(options: &[CommandDataOption], pairs: &mut Vec<String>) {
    for option in options {
        let value = match &option.value {
            CommandOptionValue::SubCommand(children)
            | CommandOptionValue::SubCommandGroup(children) => {
                let key = if matches!(option.value, CommandOptionValue::SubCommand(_)) {
                    "$subcommand"
                } else {
                    "$group"
                };
                pairs.push(format!("{key}={}", encode_option_part(&option.name)));
                encode_options(children, pairs);
                continue;
            }
            CommandOptionValue::String(s) | CommandOptionValue::Focused(s, _) => {
                encode_option_part(s)
            }
            CommandOptionValue::Integer(i) => i.to_string(),
            CommandOptionValue::Boolean(b) => b.to_string(),
            CommandOptionValue::Number(n) => n.to_string(),
            CommandOptionValue::User(id) => id.to_string(),
            CommandOptionValue::Channel(id) => id.to_string(),
            CommandOptionValue::Role(id) => id.to_string(),
            CommandOptionValue::Mentionable(id) => id.to_string(),
            CommandOptionValue::Attachment(id) => id.to_string(),
        };
        pairs.push(format!("{}={value}", encode_option_part(&option.name)));
    }
}

#[cfg(test)]
mod command_tests {
    use super::*;
    #[test]
    fn sync_ignores_server_metadata_but_detects_option_changes() {
        let desired =
            parse_command_specs(r#"[{"name":"help"},{"name":"ping","options":[{"name":"note"}]}]"#)
                .unwrap();
        let mut remote = desired.clone();
        remote.reverse();
        remote[0].id = Some(Id::new(123));
        remote[0].version = Id::new(12);
        remote[0].options[0].required = None;
        assert!(same_commands(&remote, &desired));
        remote[0].options[0].required = Some(true);
        assert!(!same_commands(&remote, &desired));
        assert!(!same_commands(&remote[..1], &desired));
        assert!(parse_command_specs(r#"[{"name":"a"},{"name":"a"}]"#).is_err());
    }

    #[test]
    fn moderation_requires_both_member_and_bot_permissions() {
        let kick = Permissions::KICK_MEMBERS;
        assert!(can_moderate(Permissions::ADMINISTRATOR, kick, kick));
        assert!(!can_moderate(kick, Permissions::empty(), kick));
        assert!(!can_moderate(Permissions::BAN_MEMBERS, kick, kick));
    }

    #[test]
    fn nested_options_retain_types_and_escape_wire_values() {
        let commands = parse_command_specs(r#"[{"name":"case","options":[{"name":"open","type":"subcommand","options":[{"name":"team","type":"role"}]}]}]"#).unwrap();
        let sub = &commands[0].options[0];
        assert_eq!(sub.required, None);
        assert_eq!(
            sub.options.as_ref().unwrap()[0].kind,
            CommandOptionType::Role
        );
        let incoming: Vec<CommandDataOption> = serde_json::from_str(r#"[{"name":"open","type":1,"options":[{"name":"team","type":8,"value":"18446744073709551614"},{"name":"note","type":3,"value":"a;b=c"}]}]"#).unwrap();
        let mut pairs = vec![];
        encode_options(&incoming, &mut pairs);
        assert_eq!(
            pairs.join(";"),
            "$subcommand=open;team=18446744073709551614;note=a%3Bb%3Dc"
        );
        for bad in [
            r#"[{"name":"x","options":[{"name":"a","type":"typo"}]}]"#,
            r#"[{"name":"x","options":[{"name":"a","type":"subcommand"},{"name":"b"}]}]"#,
        ] {
            assert!(parse_command_specs(bad).is_err());
        }
    }

    struct CaptureServer {
        bodies: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
        stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
        thread: Option<std::thread::JoinHandle<()>>,
        port: u16,
    }

    impl CaptureServer {
        fn start(expected: usize) -> Self {
            use std::io::{Read, Write};
            use std::net::TcpListener;
            use std::sync::{
                Arc, Mutex,
                atomic::{AtomicBool, Ordering},
            };
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            listener.set_nonblocking(true).unwrap();
            let port = listener.local_addr().unwrap().port();
            let bodies = Arc::new(Mutex::new(Vec::new()));
            let stop = Arc::new(AtomicBool::new(false));
            let thread_bodies = Arc::clone(&bodies);
            let thread_stop = Arc::clone(&stop);
            let thread = std::thread::spawn(move || {
                let deadline = std::time::Instant::now() + Duration::from_secs(10);
                while thread_bodies.lock().unwrap().len() < expected
                    && !thread_stop.load(Ordering::SeqCst)
                    && std::time::Instant::now() < deadline
                {
                    let (mut stream, _) = match listener.accept() {
                        Ok(pair) => pair,
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(5));
                            continue;
                        }
                        Err(_) => break,
                    };
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                    let mut buf = Vec::new();
                    let mut tmp = [0u8; 4096];
                    let mut header_end = None;
                    let mut body = None;
                    while body.is_none() {
                        let n = match stream.read(&mut tmp) {
                            Ok(0) | Err(_) => break,
                            Ok(n) => n,
                        };
                        buf.extend_from_slice(&tmp[..n]);
                        if header_end.is_none()
                            && let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n")
                        {
                            header_end = Some(pos);
                        }
                        if let Some(pos) = header_end {
                            let headers = String::from_utf8_lossy(&buf[..pos]).to_ascii_lowercase();
                            let len = headers
                                .lines()
                                .find_map(|line| {
                                    let (k, v) = line.split_once(':')?;
                                    (k.trim() == "content-length")
                                        .then(|| v.trim().parse::<usize>().ok())
                                        .flatten()
                                })
                                .unwrap_or(0);
                            if buf.len() >= pos + 4 + len {
                                body = Some(
                                    String::from_utf8_lossy(&buf[pos + 4..pos + 4 + len])
                                        .to_string(),
                                );
                            }
                        }
                    }
                    thread_bodies.lock().unwrap().push(body.unwrap_or_default());
                    let _ = stream.write_all(
                        b"HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: 2\r\nconnection: close\r\n\r\n{}",
                    );
                    let _ = stream.flush();
                }
            });
            Self {
                bodies,
                stop,
                thread: Some(thread),
                port,
            }
        }
    }

    impl Drop for CaptureServer {
        fn drop(&mut self) {
            self.stop.store(true, std::sync::atomic::Ordering::SeqCst);
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
        }
    }

    #[test]
    fn live_message_and_interaction_paths_disable_mentions() {
        let server = CaptureServer::start(4);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let http = {
            let _guard = runtime.enter();
            Arc::new(build_http_client(
                "test-token".to_string(),
                Some(format!("127.0.0.1:{}", server.port)),
            ))
        };
        let live = LiveTransport {
            runtime,
            http,
            token: "test-token".to_string(),
            intents: build_intents(0),
            shutdown_tx: std::sync::Mutex::new(None),
            gateway_task: std::sync::Mutex::new(None),
        };
        let queue = BoundedEventQueue::new(4, ConnectionState::MockConnected);
        queue.set_application_id(123);
        live.reply_interaction(
            &queue,
            r#"{"interaction_id":"701","token":"tok","kind":"reply","content":"hi @everyone"}"#,
        )
        .unwrap();
        live.reply_interaction(
            &queue,
            r#"{"interaction_id":"701","token":"tok","kind":"followup","content":"hi @everyone"}"#,
        )
        .unwrap();
        live.reply_interaction(
            &queue,
            r#"{"interaction_id":"701","token":"tok","kind":"edit","content":"hi @everyone"}"#,
        )
        .unwrap();
        live.edit_message(r#"{"channel_id":"222","message_id":"333","content":"hi @everyone"}"#)
            .unwrap();
        let bodies = server.bodies.lock().unwrap().clone();
        assert_eq!(bodies.len(), 4, "{bodies:?}");
        for body in bodies {
            let value: serde_json::Value = serde_json::from_str(&body).unwrap();
            let mentions = value
                .get("allowed_mentions")
                .or_else(|| value.get("data").and_then(|d| d.get("allowed_mentions")))
                .and_then(|m| m.as_object())
                .expect("safe allowed_mentions must be sent");
            assert_eq!(
                mentions
                    .get("parse")
                    .and_then(|p| p.as_array())
                    .map(Vec::len),
                Some(0),
                "{value}"
            );
            assert!(mentions.get("users").is_none());
            assert!(mentions.get("roles").is_none());
        }
    }
}
