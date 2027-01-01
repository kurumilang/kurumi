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
use twilight_model::{
    application::{
        command::{
            Command, CommandOption, CommandOptionChoice, CommandOptionChoiceValue,
            CommandOptionType, CommandType,
        },
        interaction::{
            InteractionData, InteractionType,
            application_command::{CommandDataOption, CommandOptionValue},
            modal::ModalInteractionComponent,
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
use twilight_model::{guild::Permissions, util::Timestamp};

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

    pub fn bulk_delete(
        &self,
        channel: Id<ChannelMarker>,
        ids: &[Id<MessageMarker>],
        reason: &str,
    ) -> Result<i64, String> {
        self.runtime.block_on(async {
            self.http
                .delete_messages(channel, ids)
                .reason(reason)
                .await
                .map_err(|_| "Discord rejected bulk deletion or the request failed".to_string())?;
            Ok(1)
        })
    }

    pub fn moderate(
        &self,
        action: &str,
        guild: &str,
        target: &str,
        reason: &str,
        timeout_until: Option<Timestamp>,
    ) -> Result<i64, String> {
        let guild = parse_snowflake::<GuildMarker>(guild, "guild_id")?;
        let user = parse_snowflake::<UserMarker>(target, "target_id")?;
        self.runtime.block_on(async {
            match action {
                "timeout" => {
                    self.http
                        .update_guild_member(guild, user)
                        .communication_disabled_until(timeout_until)
                        .reason(reason)
                        .await
                        .map_err(|_| {
                            "Discord rejected timeout or the request failed".to_string()
                        })?;
                    return Ok(1);
                }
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
        let components = message_components(&v)?;
        let app_id = self.resolve_application_id(queue)?;

        let http = Arc::clone(&self.http);
        self.runtime.block_on(async {
            let client = http.interaction(app_id);
            match kind_str {
                "modal" => {
                    let resp = modal_response(&v)?;
                    client
                        .create_response(interaction_id, &interaction_token, &resp)
                        .await
                        .map_err(|_| "failed to open modal".to_string())?;
                }
                "autocomplete" => {
                    let resp = InteractionResponse {
                        kind: InteractionResponseType::ApplicationCommandAutocompleteResult,
                        data: Some(InteractionResponseData {
                            choices: Some(autocomplete_choices(&v)?),
                            ..Default::default()
                        }),
                    };
                    client
                        .create_response(interaction_id, &interaction_token, &resp)
                        .await
                        .map_err(|_| "failed to send autocomplete choices".to_string())?;
                }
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
                    let flags = if v.get("components_v2").is_some() {
                        Some(
                            flags.unwrap_or_else(MessageFlags::empty)
                                | MessageFlags::IS_COMPONENTS_V2,
                        )
                    } else {
                        flags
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

    pub fn resource(&self, request: &str) -> Result<Vec<u8>, String> {
        let mut fields = request.split('|');
        let (Some(kind), Some(first), Some(second), None) =
            (fields.next(), fields.next(), fields.next(), fields.next())
        else {
            return Err("expected resource and two identifiers".into());
        };
        self.runtime.block_on(async {
            // All paths are fixed by Twilight. Only typed snowflakes reach the request builder.
            macro_rules! read {
                ($request:expr) => {
                    $request
                        .await
                        .map_err(|_| format!("Discord {kind} request failed"))?
                        .bytes()
                        .await
                        .map_err(|_| "invalid Discord response")?
                };
            }
            let bytes = match kind {
                "guild" => read!(self.http.guild(parse_snowflake(first, "guild")?)),
                "channel" => read!(self.http.channel(parse_snowflake(first, "channel")?)),
                "roles" => read!(self.http.roles(parse_snowflake(first, "guild")?)),
                "member" => read!(self.http.guild_member(
                    parse_snowflake(first, "guild")?,
                    parse_snowflake(second, "user")?
                )),
                "message" => read!(self.http.message(
                    parse_snowflake(first, "channel")?,
                    parse_snowflake(second, "message")?
                )),
                _ => return Err("unknown Discord resource".into()),
            };
            if bytes.len() > 4 * 1024 * 1024 {
                return Err("Discord resource exceeds 4 MiB".into());
            }
            let value: serde_json::Value =
                serde_json::from_slice(&bytes).map_err(|_| "invalid Discord JSON")?;
            if (kind == "roles" && !value.is_array()) || (kind != "roles" && !value.is_object()) {
                return Err("unexpected Discord resource shape".into());
            }
            Ok(bytes.to_vec())
        })
    }

    pub fn change_role(&self, change: &RoleChange) -> Result<(), String> {
        self.runtime.block_on(async {
            let RoleChange {
                guild,
                user,
                role,
                add,
                reason,
            } = change;
            let result = if *add {
                self.http
                    .add_guild_member_role(*guild, *user, *role)
                    .reason(reason)
                    .await
            } else {
                self.http
                    .remove_guild_member_role(*guild, *user, *role)
                    .reason(reason)
                    .await
            };
            result
                .map(|_| ())
                .map_err(|_| "Discord role change failed".into())
        })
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
        let files = attachments(&v)?;
        let embeds = parse_embeds(&v);
        let components = message_components(&v)?;
        // Safe default: empty AllowedMentions prevents accidental @everyone/@here/role pings.
        let allowed_mentions = AllowedMentions::default();

        let http = Arc::clone(&self.http);
        let msg_id = self.runtime.block_on(async move {
            let mut req = http
                .create_message(channel_id)
                .allowed_mentions(Some(&allowed_mentions));
            if v.get("components_v2").is_some() {
                req = req.flags(MessageFlags::IS_COMPONENTS_V2);
            }
            if let Some(ref c) = content {
                req = req.content(c);
            }
            if !files.is_empty() {
                req = req.attachments(&files);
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

pub(crate) fn timeout_until(v: &serde_json::Value) -> Result<Option<Timestamp>, String> {
    let seconds = v["seconds"]
        .as_u64()
        .filter(|s| *s <= 28 * 86400)
        .ok_or("timeout seconds must be between 0 and 2419200")?;
    if seconds == 0 {
        return Ok(None);
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| "invalid system clock")?;
    Timestamp::from_secs((now.as_secs() + seconds) as i64)
        .map(Some)
        .map_err(|_| "invalid timeout timestamp".into())
}

pub(crate) fn bulk_messages(
    v: &serde_json::Value,
) -> Result<(Id<ChannelMarker>, Vec<Id<MessageMarker>>), String> {
    let channel = parse_snowflake(v["channel_id"].as_str().unwrap_or(""), "channel_id")?;
    let entries = v["message_ids"]
        .as_array()
        .filter(|ids| (2..=100).contains(&ids.len()))
        .ok_or("bulk deletion requires 2 to 100 message IDs")?;
    let mut ids = Vec::with_capacity(entries.len());
    for entry in entries {
        let id = parse_snowflake(entry.as_str().unwrap_or(""), "message_id")?;
        if ids.contains(&id) {
            return Err("duplicate message ID".into());
        }
        ids.push(id);
    }
    Ok((channel, ids))
}

fn parse_snowflake<T>(raw: &str, field: &str) -> Result<Id<T>, String> {
    let parsed: u64 = raw
        .trim()
        .parse()
        .map_err(|_| format!("invalid Discord snowflake for {field}"))?;
    Id::new_checked(parsed).ok_or_else(|| format!("Discord snowflake {field} must be non-zero"))
}

pub struct RoleChange {
    guild: Id<GuildMarker>,
    user: Id<UserMarker>,
    role: Id<twilight_model::id::marker::RoleMarker>,
    add: bool,
    reason: String,
}

pub fn role_change(payload: &str) -> Result<RoleChange, String> {
    let v: serde_json::Value = serde_json::from_str(payload).map_err(|_| "invalid role JSON")?;
    let field = |k: &str| v[k].as_str().unwrap_or("");
    let reason = field("reason");
    if reason.trim().is_empty() || reason.len() > 512 || reason.chars().any(char::is_control) {
        return Err("invalid audit reason".into());
    }
    let guild = parse_snowflake(field("guild"), "guild")?;
    let role = parse_snowflake(field("role"), "role")?;
    if guild.get() == role.get() {
        return Err("cannot assign the everyone role".into());
    }
    Ok(RoleChange {
        guild,
        user: parse_snowflake(field("user"), "user")?,
        role,
        add: v["add"].as_bool().ok_or("missing role action")?,
        reason: reason.into(),
    })
}

pub fn attachments(
    v: &serde_json::Value,
) -> Result<Vec<twilight_model::http::attachment::Attachment>, String> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let Some(file) = v.get("attachment") else {
        return Ok(vec![]);
    };
    let name = file["filename"].as_str().unwrap_or("");
    if name.is_empty()
        || name.len() > 128
        || name.starts_with('.')
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    {
        return Err("invalid attachment filename".into());
    }
    let encoded = file["base64"].as_str().ok_or("missing attachment data")?;
    if encoded.len() > 1_398_104 {
        return Err("attachment exceeds 1 MiB".into());
    }
    let data = STANDARD
        .decode(encoded)
        .map_err(|_| "invalid attachment data")?;
    if data.is_empty() || data.len() > 1024 * 1024 {
        return Err("expected 1 byte to 1 MiB".into());
    }
    Ok(vec![
        twilight_model::http::attachment::Attachment::from_bytes(name.to_owned(), data, 0),
    ])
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

fn valid_text(text: &str, limit: usize) -> bool {
    !text.is_empty() && text.chars().count() <= limit
}

pub(crate) fn modal_response(v: &serde_json::Value) -> Result<InteractionResponse, String> {
    let custom_id = v["custom_id"]
        .as_str()
        .filter(|s| valid_text(s, 100))
        .ok_or("invalid modal ID")?;
    let title = v["title"]
        .as_str()
        .filter(|s| valid_text(s, 45))
        .ok_or("invalid modal title")?;
    let components: Vec<Component> =
        serde_json::from_value(v["fields"].clone()).map_err(|_| "invalid modal fields")?;
    if !(1..=5).contains(&components.len()) {
        return Err("modals require 1 to 5 fields".into());
    }
    let mut ids = std::collections::HashSet::new();
    for field in &components {
        let Component::Label(label) = field else {
            return Err("expected modal label".into());
        };
        let Component::TextInput(input) = label.component.as_ref() else {
            return Err("expected text input".into());
        };
        if !valid_text(&label.label, 45)
            || !valid_text(&input.custom_id, 100)
            || !ids.insert(&input.custom_id)
        {
            return Err("invalid or duplicate modal field".into());
        }
    }
    Ok(InteractionResponse {
        kind: InteractionResponseType::Modal,
        data: Some(InteractionResponseData {
            custom_id: Some(custom_id.to_owned()),
            title: Some(title.to_owned()),
            components: Some(components),
            ..Default::default()
        }),
    })
}

pub(crate) fn message_components(v: &serde_json::Value) -> Result<Vec<Component>, String> {
    let Some(raw) = v.get("components_v2") else {
        return Ok(parse_button_components(v));
    };
    if ["content", "embeds", "buttons"]
        .iter()
        .any(|k| v.get(k).is_some())
        || v.get("kind").is_some_and(|kind| kind != "reply")
    {
        return Err("incompatible Components V2 payload".into());
    }
    let components: Vec<Component> =
        serde_json::from_value(raw.clone()).map_err(|_| "invalid Components V2 payload")?;
    let mut count = components.len();
    let mut ids = std::collections::HashSet::new();
    for component in &components {
        match component {
            Component::TextDisplay(text) if valid_text(&text.content, 4000) => (),
            Component::ActionRow(row) => {
                count += row.components.len();
                let id = match row.components.as_slice() {
                    [Component::Button(button)]
                        if button.label.as_deref().is_some_and(|s| valid_text(s, 80)) =>
                    {
                        button.custom_id.as_deref().unwrap_or("")
                    }
                    [Component::SelectMenu(menu)] => {
                        let options = menu.options.as_deref().unwrap_or_default();
                        let max = usize::from(menu.max_values.unwrap_or(1));
                        let mut values = std::collections::HashSet::new();
                        if !(1..=25).contains(&options.len())
                            || !(1..=options.len()).contains(&max)
                            || options.iter().any(|o| {
                                !valid_text(&o.label, 100)
                                    || !valid_text(&o.value, 100)
                                    || !values.insert(&o.value)
                            })
                        {
                            return Err("invalid select menu options".into());
                        }
                        &menu.custom_id
                    }
                    _ => return Err("expected a button or select menu".into()),
                };
                if !valid_text(id, 100) || !ids.insert(id) {
                    return Err("invalid or duplicate component ID".into());
                }
            }
            _ => return Err("unsupported Components V2 element".into()),
        }
    }
    if !(1..=40).contains(&count) {
        return Err("expected 1 to 40 components".into());
    }
    Ok(components)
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

pub(crate) fn autocomplete_choices(
    v: &serde_json::Value,
) -> Result<Vec<CommandOptionChoice>, String> {
    let choices = v["choices"]
        .as_array()
        .ok_or("expected autocomplete choices")?;
    if choices.len() > 25 {
        return Err("too many autocomplete choices".into());
    }
    choices
        .iter()
        .map(|choice| {
            let name = choice["name"]
                .as_str()
                .filter(|s| (1..=100).contains(&s.chars().count()))
                .ok_or("invalid choice name")?;
            let raw = &choice["value"];
            let value = match v["option_type"].as_str() {
                Some("string") => CommandOptionChoiceValue::String(
                    raw.as_str()
                        .filter(|s| s.chars().count() <= 100)
                        .ok_or("invalid string choice")?
                        .to_owned(),
                ),
                Some("integer") => CommandOptionChoiceValue::Integer(
                    raw.as_i64()
                        .filter(|i| i.unsigned_abs() <= 9_007_199_254_740_991)
                        .ok_or("invalid integer choice")?,
                ),
                Some("number") => CommandOptionChoiceValue::Number(
                    raw.as_f64()
                        .filter(|n| n.abs() <= 9_007_199_254_740_991.0)
                        .ok_or("invalid number choice")?,
                ),
                _ => return Err("invalid autocomplete option type".into()),
            };
            Ok(CommandOptionChoice {
                name: name.to_owned(),
                name_localizations: None,
                value,
            })
        })
        .collect()
}

fn parse_options(
    spec: &serde_json::Value,
    parent: Option<CommandOptionType>,
) -> Result<Vec<CommandOption>, String> {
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
                "subcommand" if parent != Some(CommandOptionType::SubCommand) => {
                    CommandOptionType::SubCommand
                }
                "group" if parent.is_none() => CommandOptionType::SubCommandGroup,
                _ => return Err(format!("unsupported option type for {opt_name}")),
            };
            let container = matches!(
                kind,
                CommandOptionType::SubCommand | CommandOptionType::SubCommandGroup
            );
            if parent == Some(CommandOptionType::SubCommandGroup)
                && kind != CommandOptionType::SubCommand
            {
                return Err("groups can only contain subcommands".into());
            }
            if options.iter().any(|o: &CommandOption| o.name == opt_name) {
                return Err(format!("duplicate option {opt_name}"));
            }
            let autocomplete = opt
                .get("autocomplete")
                .map(|v| v.as_bool().ok_or("invalid autocomplete flag"))
                .transpose()?;
            if autocomplete == Some(true)
                && (opt.get("choices").is_some()
                    || !matches!(
                        kind,
                        CommandOptionType::String
                            | CommandOptionType::Integer
                            | CommandOptionType::Number
                    ))
            {
                return Err(
                    "autocomplete requires a string, integer or number without choices".into(),
                );
            }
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
                autocomplete,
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
                options: if container {
                    let children = parse_options(opt, Some(kind))?;
                    if kind == CommandOptionType::SubCommandGroup && children.is_empty() {
                        return Err("empty subcommand group".into());
                    }
                    Some(children)
                } else {
                    if opt.get("options").is_some() {
                        return Err("only subcommands can contain options".into());
                    }
                    None
                },
                required: (!container).then_some(required),
            });
        }
    }

    let subcommands = options
        .iter()
        .filter(|o| {
            matches!(
                o.kind,
                CommandOptionType::SubCommand | CommandOptionType::SubCommandGroup
            )
        })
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
        let options = parse_options(&spec, None)?;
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
                    let tag = match inter.kind {
                        InteractionType::ApplicationCommand => "INTERACTION_CMD",
                        InteractionType::ApplicationCommandAutocomplete => {
                            "INTERACTION_AUTOCOMPLETE"
                        }
                        _ => return,
                    };
                    let member = inter
                        .member
                        .as_ref()
                        .and_then(|m| m.permissions)
                        .unwrap_or_else(Permissions::empty);
                    let app = inter.app_permissions.unwrap_or_else(Permissions::empty);
                    let kick = can_moderate(member, app, Permissions::KICK_MEMBERS);
                    let ban = can_moderate(member, app, Permissions::BAN_MEMBERS);
                    let timeout = can_moderate(member, app, Permissions::MODERATE_MEMBERS);
                    let roles = can_moderate(member, app, Permissions::MANAGE_ROLES);
                    let bulk = can_moderate(member, app, Permissions::MANAGE_MESSAGES);
                    let mut pairs = Vec::new();
                    encode_options(&cmd.options, &mut pairs);
                    let opts = pairs.join(";");
                    let rec = format!(
                        "{tag}|{id_str}|{token}|{}|{guild_id}|{user_id}|{username}|{opts}|{kick}|{ban}|{timeout}|{bulk}|{roles}",
                        encode_wire_field(&cmd.name)
                    );
                    let _ = queue.push_interaction(&id_str, rec);
                }
                Some(InteractionData::MessageComponent(comp)) => {
                    let values = comp
                        .values
                        .iter()
                        .map(|s| encode_option_part(s))
                        .collect::<Vec<_>>()
                        .join(";");
                    let rec = format!(
                        "INTERACTION_COMP|{id_str}|{token}|{}|{guild_id}|{user_id}|{username}|{values}",
                        encode_wire_field(&comp.custom_id)
                    );
                    let _ = queue.push_interaction(&id_str, rec);
                }
                Some(InteractionData::ModalSubmit(modal)) => {
                    let mut fields = Vec::new();
                    encode_modal_fields(&modal.components, &mut fields);
                    let rec = format!(
                        "INTERACTION_MODAL|{id_str}|{token}|{}|{guild_id}|{user_id}|{username}|{}",
                        encode_wire_field(&modal.custom_id),
                        fields.join(";")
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

fn encode_modal_fields(components: &[ModalInteractionComponent], pairs: &mut Vec<String>) {
    for component in components {
        match component {
            ModalInteractionComponent::ActionRow(row) => {
                encode_modal_fields(&row.components, pairs)
            }
            ModalInteractionComponent::Label(label) => {
                encode_modal_fields(std::slice::from_ref(&label.component), pairs)
            }
            ModalInteractionComponent::TextInput(input) => pairs.push(format!(
                "{}={}",
                encode_option_part(&input.custom_id),
                encode_option_part(&input.value)
            )),
            _ => {}
        }
    }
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
            CommandOptionValue::String(s) => encode_option_part(s),
            CommandOptionValue::Focused(s, kind) => {
                let ty = match kind {
                    CommandOptionType::Integer => "integer",
                    CommandOptionType::Number => "number",
                    CommandOptionType::String => "string",
                    _ => continue,
                };
                pairs.push(format!(
                    "$focused={};$type={ty}",
                    encode_option_part(&option.name)
                ));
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

    #[test]
    fn grouped_autocomplete_retains_focus_and_validates_types() {
        let commands = parse_command_specs(r#"[{"name":"audit","options":[{"type":"group","name":"cases","options":[{"name":"search","type":"subcommand","options":[{"name":"query","autocomplete":true}]}]}]}]"#).unwrap();
        let group = &commands[0].options[0];
        assert_eq!(group.kind, CommandOptionType::SubCommandGroup);
        assert_eq!(
            group.options.as_ref().unwrap()[0].options.as_ref().unwrap()[0].autocomplete,
            Some(true)
        );
        let incoming: Vec<CommandDataOption> = serde_json::from_str(r#"[{"name":"cases","type":2,"options":[{"name":"search","type":1,"options":[{"name":"query","type":3,"value":"a;b=c","focused":true}]}]}]"#).unwrap();
        let mut pairs = vec![];
        encode_options(&incoming, &mut pairs);
        assert_eq!(
            pairs.join(";"),
            "$group=cases;$subcommand=search;$focused=query;$type=string;query=a%3Bb%3Dc"
        );
        for option in [
            r#"{"name":"x","type":"group"}"#,
            r#"{"name":"x","type":"group","options":[{"name":"a"}]}"#,
            r#"{"name":"x","type":"subcommand","options":[{"name":"y","type":"group"}]}"#,
            r#"{"name":"x","type":"user","autocomplete":true}"#,
            r#"{"name":"x","choices":[],"autocomplete":true}"#,
        ] {
            assert!(
                parse_command_specs(&format!(r#"[{{"name":"audit","options":[{option}]}}]"#))
                    .is_err()
            );
        }
        let choice = serde_json::json!({"name":"A","value":1});
        for kind in ["integer", "number"] {
            assert!(
                autocomplete_choices(&serde_json::json!({"option_type":kind,"choices":[choice]}))
                    .is_ok()
            );
        }
        assert!(
            autocomplete_choices(&serde_json::json!({"option_type":"string","choices":[choice]}))
                .is_err()
        );
        assert!(
            autocomplete_choices(
                &serde_json::json!({"option_type":"integer","choices":vec![choice;26]})
            )
            .is_err()
        );
    }

    #[test]
    fn moderation_rejects_invalid_durations_and_message_batches() {
        for seconds in [-1, 2419201] {
            assert!(timeout_until(&serde_json::json!({"seconds":seconds})).is_err());
        }
        assert!(
            timeout_until(&serde_json::json!({"seconds":2419200}))
                .unwrap()
                .is_some()
        );
        for ids in [vec!["1"], vec!["1", "01"], vec!["1", "0"], vec!["1"; 101]] {
            assert!(
                bulk_messages(&serde_json::json!({"channel_id":"123","message_ids":ids})).is_err()
            );
        }
    }

    struct CaptureServer {
        routes: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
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
            let routes = Arc::new(Mutex::new(Vec::new()));
            let requests = routes.clone();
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
                    let route = String::from_utf8_lossy(&buf)
                        .lines()
                        .next()
                        .unwrap_or_default()
                        .to_owned();
                    let response = if route.contains("/roles HTTP") {
                        "[]"
                    } else if route.starts_with("POST ") && route.contains("/channels/22/messages ")
                    {
                        r#"{"id":"33","channel_id":"22","author":{"id":"44","username":"test","bot":false,"discriminator":"0001","avatar":null},"content":"","components":[],"timestamp":"2026-01-01T00:00:00.000000+00:00","tts":false,"mention_everyone":false,"mentions":[],"mention_roles":[],"attachments":[],"embeds":[],"pinned":false,"type":0}"#
                    } else {
                        "{}"
                    };
                    requests.lock().unwrap().push(route);
                    let _ = write!(
                        stream,
                        "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                        response.len(),
                        response
                    );
                    let _ = stream.flush();
                }
            });
            Self {
                routes,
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

    fn test_transport(server: &CaptureServer) -> LiveTransport {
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
        LiveTransport {
            runtime,
            http,
            token: "test-token".to_string(),
            intents: build_intents(0),
            shutdown_tx: std::sync::Mutex::new(None),
            gateway_task: std::sync::Mutex::new(None),
        }
    }

    #[test]
    fn v2_and_modal_callbacks_use_typed_components() {
        let server = CaptureServer::start(2);
        let live = test_transport(&server);
        let queue = BoundedEventQueue::new(4, ConnectionState::MockConnected);
        queue.set_application_id(123);
        let panel = serde_json::json!({
            "interaction_id":"701","token":"tok","kind":"reply","ephemeral":true,
            "components_v2":[{"type":10,"content":"@everyone choose"},
              {"type":1,"components":[{"type":3,"custom_id":"topic","options":[{"label":"One","value":"a;b"}]}]}]
        });
        live.reply_interaction(&queue, &panel.to_string()).unwrap();
        let modal = serde_json::json!({"interaction_id":"702","token":"tok","kind":"modal","custom_id":"review","title":"Review",
            "fields":[{"type":18,"label":"Notes","component":{"type":4,"style":2,"custom_id":"notes","required":true}}]});
        live.reply_interaction(&queue, &modal.to_string()).unwrap();
        let bodies: Vec<serde_json::Value> = server
            .bodies
            .lock()
            .unwrap()
            .iter()
            .map(|s| serde_json::from_str(s).unwrap())
            .collect();
        assert_eq!(bodies[0]["type"], 4);
        let data = &bodies[0]["data"];
        assert_eq!(data["flags"], 32768 + 64);
        assert_eq!(data["allowed_mentions"]["parse"], serde_json::json!([]));
        assert!(data.get("content").is_none() && data.get("embeds").is_none());
        assert_eq!(
            data["components"][1]["components"][0]["options"][0]["value"],
            "a;b"
        );
        assert_eq!(bodies[1]["type"], 9);
        assert_eq!(bodies[1]["data"]["custom_id"], "review");
        assert_eq!(bodies[1]["data"]["components"][0]["component"]["style"], 2);
        let mut invalid = panel;
        invalid["content"] = serde_json::json!("incompatible");
        assert!(message_components(&invalid).is_err());
        invalid.as_object_mut().unwrap().remove("content");
        invalid["components_v2"][1]["components"][0]["max_values"] = serde_json::json!(2);
        assert!(message_components(&invalid).is_err());
        let mut duplicate = modal;
        duplicate["fields"] = serde_json::json!([duplicate["fields"][0], duplicate["fields"][0]]);
        assert!(modal_response(&duplicate).is_err());
    }

    #[test]
    fn submitted_modal_fields_accept_labels_and_legacy_rows() {
        let fields: Vec<ModalInteractionComponent> = serde_json::from_value(serde_json::json!([
            {"type":18,"id":1,"component":{"type":4,"id":2,"custom_id":"a;b","value":"x=y\nz"}},
            {"type":1,"id":3,"components":[{"type":4,"id":4,"custom_id":"note","value":"|%"}]}
        ]))
        .unwrap();
        let mut pairs = vec![];
        encode_modal_fields(&fields, &mut pairs);
        assert_eq!(pairs.join(";"), "a%3Bb=x%3Dy%0Az;note=%7C%25");
    }

    #[test]
    fn autocomplete_and_moderation_use_discord_payloads() {
        let server = CaptureServer::start(4);
        let live = test_transport(&server);
        let queue = BoundedEventQueue::new(4, ConnectionState::MockConnected);
        queue.set_application_id(123);
        live.reply_interaction(&queue, r#"{"interaction_id":"701","token":"tok","kind":"autocomplete","option_type":"string","choices":[{"name":"Result","value":"a;b=c"}]}"#).unwrap();
        let until = timeout_until(&serde_json::json!({"seconds":300})).unwrap();
        live.moderate("timeout", "111", "222", "spam", until)
            .unwrap();
        live.moderate("timeout", "111", "222", "clear", None)
            .unwrap();
        live.bulk_delete(Id::new(333), &[Id::new(123), Id::new(456)], "spam")
            .unwrap();
        let bodies: Vec<serde_json::Value> = server
            .bodies
            .lock()
            .unwrap()
            .iter()
            .map(|s| serde_json::from_str(s).unwrap())
            .collect();
        assert_eq!(bodies[0]["type"], 8);
        assert_eq!(
            bodies[0]["data"]["choices"],
            serde_json::json!([{"name":"Result","value":"a;b=c"}])
        );
        assert_eq!(
            bodies[1]["communication_disabled_until"],
            serde_json::json!(until)
        );
        assert_eq!(
            bodies[2].get("communication_disabled_until"),
            Some(&serde_json::Value::Null)
        );
        assert_eq!(bodies[3]["messages"], serde_json::json!(["123", "456"]));
    }

    #[test]
    fn typed_discord_routes_and_multipart_upload() {
        let server = CaptureServer::start(8);
        let live = test_transport(&server);
        assert!(live.resource("member|11|../../token").is_err());
        for request in [
            "guild|11|",
            "channel|22|",
            "roles|11|",
            "member|11|44",
            "message|22|33",
        ] {
            live.resource(request).unwrap();
        }
        for add in [true, false] {
            let change=role_change(&serde_json::json!({"guild":"11","user":"44","role":"55","reason":"approved","add":add}).to_string()).unwrap();
            live.change_role(&change).unwrap();
        }
        assert_eq!(
            live.send_message_rich(
                r#"{"channel_id":"22","attachment":{"filename":"notes.txt","base64":"aGVsbG8="}}"#
            )
            .unwrap(),
            "33"
        );
        let routes = server.routes.lock().unwrap();
        for (route, expected) in routes.iter().zip([
            "GET /guilds/11",
            "GET /channels/22",
            "GET /guilds/11/roles",
            "GET /guilds/11/members/44",
            "GET /channels/22/messages/33",
            "PUT /guilds/11/members/44/roles/55",
            "DELETE /guilds/11/members/44/roles/55",
            "POST /channels/22/messages",
        ]) {
            assert_eq!(
                route.replace("/api/v10", ""),
                format!("{expected} HTTP/1.1")
            );
        }
        let bodies = server.bodies.lock().unwrap();
        let upload = &bodies[7];
        for field in ["files[0]", "notes.txt", "hello", "allowed_mentions"] {
            assert!(upload.contains(field), "{upload}");
        }
    }

    #[test]
    fn live_message_and_interaction_paths_disable_mentions() {
        let server = CaptureServer::start(4);
        let live = test_transport(&server);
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
