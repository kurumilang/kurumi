//! Versioned C-ABI (`kr_bridge_v1`) Rust Native Bridge & Discord Transport Backend.
//!
//! Architecture & safety invariants:
//! - Exposes only `extern "C"` v1 entrypoints (`kr_bridge_abi_version`, `kr_bridge_call`,
//!   `kr_bridge_free_buf`, and optional `kr_bridge_active_handles`). Never exposes unstable Rust ABI.
//! - Every `extern "C"` call is wrapped in `std::panic::catch_unwind` to prevent UB from
//!   unwinding across FFI. Note: `catch_unwind` is NOT a security sandbox; only load trusted libraries.
//! - Mock transport (`TransportMode::Mock`) and Live Tokio+Twilight transport (`TransportMode::Live`)
//!   are strictly separated. Mock operations never touch the network; live operations require a
//!   valid bot token and never silently fall back to mock.
//! - Background worker threads (Tokio or mock) NEVER touch Kurumi's GC heap or `Context`;
//!   all events flow through `BoundedEventQueue` (capacity 1024, high-priority interaction preservation,
//!   `Condvar` blocking wait) polled on Kurumi's main thread.
//! - Discord bot tokens are never logged, echoed in events, or embedded in error messages.

pub mod live;
pub mod queue;

use std::{
    collections::BTreeMap,
    panic::{AssertUnwindSafe, catch_unwind},
    slice,
    sync::{Arc, Mutex, OnceLock},
    thread::{self, JoinHandle},
    time::Duration,
};

use live::{LiveTransport, parse_command_specs, validate_bot_token};
use queue::{BoundedEventQueue, ConnectionState, DEFAULT_QUEUE_CAPACITY, EventPriority};

pub const KR_BRIDGE_ABI_V1: u32 = 1;

struct CounterResource {
    value: i64,
}

enum TransportBackend {
    Mock {
        worker: Mutex<Option<JoinHandle<()>>>,
    },
    Live(Box<LiveTransport>),
}

struct DiscordClientHandle {
    queue: Arc<BoundedEventQueue>,
    backend: TransportBackend,
}

impl DiscordClientHandle {
    fn is_live(&self) -> bool {
        matches!(self.backend, TransportBackend::Live(_))
    }

    fn shutdown(&self) {
        self.queue.mark_shutdown();
        match &self.backend {
            TransportBackend::Mock { worker } => {
                let handle = worker.lock().ok().and_then(|mut slot| slot.take());
                if let Some(w) = handle {
                    let _ = w.join();
                }
            }
            TransportBackend::Live(live) => {
                live.shutdown(&self.queue);
            }
        }
    }
}

enum Resource {
    Counter(CounterResource),
    Discord(Arc<DiscordClientHandle>),
}

struct Registry {
    next_id: i64,
    items: BTreeMap<i64, Resource>,
}

fn registry() -> &'static Mutex<Registry> {
    static REG: OnceLock<Mutex<Registry>> = OnceLock::new();
    REG.get_or_init(|| {
        Mutex::new(Registry {
            next_id: 1,
            items: BTreeMap::new(),
        })
    })
}

fn discord_client(handle: i64) -> Result<Arc<DiscordClientHandle>, String> {
    let reg = registry()
        .lock()
        .map_err(|_| "registry poisoned".to_string())?;
    match reg.items.get(&handle) {
        Some(Resource::Discord(client)) => Ok(Arc::clone(client)),
        _ => Err("invalid Discord client handle".to_string()),
    }
}

fn alloc_buf(data: Vec<u8>) -> (*mut u8, u64) {
    let mut boxed = data.into_boxed_slice();
    let len = boxed.len() as u64;
    let ptr = boxed.as_mut_ptr();
    std::mem::forget(boxed);
    (ptr, len)
}

/// # Safety
/// Must only be called with a `(ptr, len)` pair previously returned by `kr_bridge_call`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kr_bridge_free_buf(ptr: *mut u8, len: u64) {
    if !ptr.is_null() {
        let _ = catch_unwind(AssertUnwindSafe(|| {
            // SAFETY: `ptr` and `len` originate from `Box<[u8]>::into_raw` in `alloc_buf`.
            unsafe {
                let s = slice::from_raw_parts_mut(ptr, len as usize);
                drop(Box::from_raw(s));
            }
        }));
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn kr_bridge_abi_version() -> u32 {
    KR_BRIDGE_ABI_V1
}

/// Optional lifecycle hook queried by `kr_bridge_close_v1` before `dlclose`.
/// Returns the number of live handles (including active Tokio/mock workers) so the host
/// runtime refuses to unload the shared library while background threads are still alive.
#[unsafe(no_mangle)]
pub extern "C" fn kr_bridge_active_handles() -> i64 {
    catch_unwind(AssertUnwindSafe(|| {
        registry()
            .lock()
            .map(|r| r.items.len() as i64)
            .unwrap_or(-1)
    }))
    .unwrap_or(-1)
}

enum BridgeOutput {
    Int(i64),
    Float(f64),
    Bool(bool),
    Bytes(Vec<u8>),
}

fn dispatch(
    op: &str,
    handle: i64,
    arg_i64: i64,
    arg_f64: f64,
    arg_str: &str,
) -> Result<BridgeOutput, String> {
    match op {
        // --- P1: Core typed FFI + binary buffer + panic isolation + opaque handle ---
        "add_i64" => {
            let rhs: i64 = arg_str
                .parse()
                .map_err(|_| "add_i64 expects integer string".to_string())?;
            arg_i64
                .checked_add(rhs)
                .map(BridgeOutput::Int)
                .ok_or_else(|| "integer overflow in rust bridge".to_string())
        }
        "mul_f64" => {
            let rhs: f64 = arg_str
                .parse()
                .map_err(|_| "mul_f64 expects float string".to_string())?;
            Ok(BridgeOutput::Float(arg_f64 * rhs))
        }
        "is_even" => Ok(BridgeOutput::Bool(arg_i64 % 2 == 0)),
        "greet_utf8" => Ok(BridgeOutput::Bytes(
            format!("Rust says hi to {arg_str} (#{arg_i64}) 🦀").into_bytes(),
        )),
        "raw_bytes_demo" => Ok(BridgeOutput::Bytes(vec![
            0xDE,
            0xAD,
            0xBE,
            0xEF,
            arg_i64 as u8,
        ])),
        "trigger_panic" => {
            // Exercise the FFI unwind boundary without invoking the process-global
            // panic hook (which belongs to the host application and must not be
            // replaced or silenced by the bridge).
            std::panic::resume_unwind(Box::new("deliberate rust panic inside bridge"));
        }
        "handle_create" => {
            let mut reg = registry()
                .lock()
                .map_err(|_| "registry poisoned".to_string())?;
            let id = reg.next_id;
            reg.next_id += 1;
            reg.items
                .insert(id, Resource::Counter(CounterResource { value: arg_i64 }));
            Ok(BridgeOutput::Int(id))
        }
        "handle_add" => {
            let mut reg = registry()
                .lock()
                .map_err(|_| "registry poisoned".to_string())?;
            let Some(Resource::Counter(c)) = reg.items.get_mut(&handle) else {
                return Err("invalid or closed counter handle".to_string());
            };
            c.value = c
                .value
                .checked_add(arg_i64)
                .ok_or_else(|| "counter overflow".to_string())?;
            Ok(BridgeOutput::Int(c.value))
        }
        "handle_close" => {
            let removed = {
                let mut reg = registry()
                    .lock()
                    .map_err(|_| "registry poisoned".to_string())?;
                reg.items.remove(&handle)
            };
            match removed {
                Some(Resource::Counter(_)) => Ok(BridgeOutput::Int(0)),
                Some(Resource::Discord(d)) => {
                    d.shutdown();
                    Ok(BridgeOutput::Int(0))
                }
                None => Err("handle already closed or invalid".to_string()),
            }
        }

        // --- P2 + P3: Strictly separated Mock and Live Tokio+Twilight transports ---
        // Legacy compatibility alias (`discord_connect` with MOCK_TRANSPORT creates mock client).
        "discord_connect" | "discord_connect_mock" => {
            if op == "discord_connect" && arg_str.trim().is_empty() {
                return Err("missing Discord token (set DISCORD_TOKEN or use mock)".to_string());
            }
            let cap = if arg_i64 > 0 {
                (arg_i64 as usize).min(4096)
            } else {
                DEFAULT_QUEUE_CAPACITY
            };
            let queue = Arc::new(BoundedEventQueue::new(cap, ConnectionState::MockConnected));
            let mut reg = registry()
                .lock()
                .map_err(|_| "registry poisoned".to_string())?;
            let id = reg.next_id;
            reg.next_id += 1;
            reg.items.insert(
                id,
                Resource::Discord(Arc::new(DiscordClientHandle {
                    queue,
                    backend: TransportBackend::Mock {
                        worker: Mutex::new(None),
                    },
                })),
            );
            Ok(BridgeOutput::Int(id))
        }
        "discord_connect_live" => {
            let token = validate_bot_token(arg_str)?;
            let live = LiveTransport::new(token, arg_i64)?;
            let queue = Arc::new(BoundedEventQueue::new(
                DEFAULT_QUEUE_CAPACITY,
                ConnectionState::Disconnected,
            ));
            let mut reg = registry()
                .lock()
                .map_err(|_| "registry poisoned".to_string())?;
            let id = reg.next_id;
            reg.next_id += 1;
            reg.items.insert(
                id,
                Resource::Discord(Arc::new(DiscordClientHandle {
                    queue,
                    backend: TransportBackend::Live(Box::new(live)),
                })),
            );
            Ok(BridgeOutput::Int(id))
        }
        "discord_start_live_gateway" => {
            let client = discord_client(handle)?;
            let queue = Arc::clone(&client.queue);
            match &client.backend {
                TransportBackend::Live(live) => {
                    live.start_gateway(queue)?;
                    Ok(BridgeOutput::Int(1))
                }
                TransportBackend::Mock { .. } => {
                    Err("cannot start live gateway on a mock transport client".to_string())
                }
            }
        }
        "discord_register_slash" => {
            let client = discord_client(handle)?;
            let mut st = client.queue.lock()?;
            if !st.slash_commands.iter().any(|c| c == arg_str) {
                st.slash_commands.push(arg_str.to_string());
            }
            Ok(BridgeOutput::Int(st.slash_commands.len() as i64))
        }
        "discord_sync_guild_commands" => {
            // arg_str format: "<guild_id>|<json_array_of_command_specs>"
            let (guild_id, cmds_json) = arg_str
                .split_once('|')
                .ok_or_else(|| "expected '<guild_id>|<commands_json>'".to_string())?;
            let guild = guild_id
                .parse::<u64>()
                .ok()
                .filter(|g| *g > 0)
                .ok_or("invalid guild_id")?;
            let client = discord_client(handle)?;
            let count = match &client.backend {
                TransportBackend::Live(live) => {
                    live.sync_guild_commands(&client.queue, guild_id, cmds_json)? as usize
                }
                TransportBackend::Mock { .. } => parse_command_specs(cmds_json)?.len(),
            };
            let mut st = client.queue.lock()?;
            if count == 0 {
                st.guild_counts.remove(&guild);
            } else {
                st.guild_counts.insert(guild, count);
            }
            Ok(BridgeOutput::Int(count as i64))
        }
        "discord_start_mock_session" => {
            let client = discord_client(handle)?;
            let queue = Arc::clone(&client.queue);
            let TransportBackend::Mock { worker } = &client.backend else {
                return Err("cannot start mock session on a live transport client".to_string());
            };
            let mut slot = worker
                .lock()
                .map_err(|_| "mock worker lock poisoned".to_string())?;
            if slot.is_some() {
                return Err("mock gateway session already started".to_string());
            }
            let bot_name = if arg_str.is_empty() {
                "KurumiBot".to_string()
            } else {
                arg_str.to_string()
            };
            let safe_name = queue::encode_wire_field(&bot_name);
            let handle_thread = thread::spawn(move || {
                let events = [
                    (EventPriority::High, format!("READY|{safe_name}|1001|2001")),
                    (
                        EventPriority::Normal,
                        "MESSAGE_CREATE|general|msg-1001|user-1001|Hello Kurumi!".to_string(),
                    ),
                    (
                        EventPriority::High,
                        "INTERACTION_CMD|int-1001|token-1001|ping|guild-1001|user-1001|KurumiBot|"
                            .to_string(),
                    ),
                    (
                        EventPriority::High,
                        "RECONNECT|resumed-session-1".to_string(),
                    ),
                ];
                for (prio, ev) in events {
                    if queue.lock().map(|s| s.shutdown).unwrap_or(true) {
                        return;
                    }
                    queue.push(prio, ev);
                    thread::sleep(Duration::from_millis(2));
                }
            });
            *slot = Some(handle_thread);
            Ok(BridgeOutput::Int(1))
        }
        "discord_inject_mock_event" => {
            let client = discord_client(handle)?;
            if client.is_live() {
                return Err("cannot inject mock events into a live transport client".to_string());
            }
            let is_high = arg_i64 != 0
                || arg_str.starts_with("INTERACTION")
                || arg_str.starts_with("READY|")
                || arg_str.starts_with("RECONNECT|")
                || arg_str.starts_with("DISCONNECT|")
                || arg_str.starts_with("ERROR|");
            if arg_str.starts_with("INTERACTION_CMD|")
                || arg_str.starts_with("INTERACTION_COMP|")
                || arg_str.starts_with("INTERACTION_AUTOCOMPLETE|")
                || arg_str.starts_with("INTERACTION_MODAL|")
            {
                let mut parts = arg_str.split('|');
                let _ = parts.next();
                let id = parts.next().unwrap_or("");
                let inserted = client.queue.push_interaction(id, arg_str.to_string());
                return Ok(BridgeOutput::Int(i64::from(inserted)));
            }
            client.queue.push(
                if is_high {
                    EventPriority::High
                } else {
                    EventPriority::Normal
                },
                arg_str.to_string(),
            );
            Ok(BridgeOutput::Int(1))
        }
        "discord_poll_event" => {
            let queue = Arc::clone(&discord_client(handle)?.queue);
            let timeout = Duration::from_millis(arg_i64.clamp(0, 30_000) as u64);
            let ev = queue.poll(timeout)?;
            Ok(BridgeOutput::Bytes(ev.into_bytes()))
        }
        "discord_send_message" => {
            let client = discord_client(handle)?;
            match &client.backend {
                TransportBackend::Live(live) => {
                    let (channel_id, text) = arg_str
                        .split_once(':')
                        .ok_or_else(|| "expected '<channel_id>:<text>'".to_string())?;
                    let payload = serde_json::json!({
                        "channel_id": channel_id,
                        "content": text,
                    })
                    .to_string();
                    let _msg_id = live.send_message_rich(&payload)?;
                    let mut st = client.queue.lock()?;
                    st.sent_messages.push(arg_str.to_string());
                    Ok(BridgeOutput::Int(st.sent_messages.len() as i64))
                }
                TransportBackend::Mock { .. } => {
                    let mut st = client.queue.lock()?;
                    st.sent_messages.push(arg_str.to_string());
                    Ok(BridgeOutput::Int(st.sent_messages.len() as i64))
                }
            }
        }
        "discord_resource" => {
            let client = discord_client(handle)?;
            match &client.backend {
                TransportBackend::Live(live) => live.resource(arg_str).map(BridgeOutput::Bytes),
                TransportBackend::Mock { .. } => {
                    Err("resource reads require a Discord REST transport".into())
                }
            }
        }
        "discord_role_change" => {
            let client = discord_client(handle)?;
            let change = live::role_change(arg_str)?;
            match &client.backend {
                TransportBackend::Live(live) => live.change_role(&change)?,
                TransportBackend::Mock { .. } => client
                    .queue
                    .lock()?
                    .sent_messages
                    .push(format!("ROLE:{arg_str}")),
            }
            Ok(BridgeOutput::Int(1))
        }
        "discord_send_message_rich" => {
            let client = discord_client(handle)?;
            match &client.backend {
                TransportBackend::Live(live) => {
                    let msg_id = live.send_message_rich(arg_str)?;
                    let mut st = client.queue.lock()?;
                    st.sent_messages.push(msg_id.clone());
                    Ok(BridgeOutput::Bytes(msg_id.into_bytes()))
                }
                TransportBackend::Mock { .. } => {
                    let v: serde_json::Value = serde_json::from_str(arg_str)
                        .map_err(|e| format!("invalid message JSON: {e}"))?;
                    live::attachments(&v)?;
                    live::message_components(&v)?;
                    let mut st = client.queue.lock()?;
                    let id = format!("mock-msg-{}", st.sent_messages.len() + 1);
                    st.sent_messages.push(arg_str.to_string());
                    Ok(BridgeOutput::Bytes(id.into_bytes()))
                }
            }
        }
        "discord_edit_message" => {
            let client = discord_client(handle)?;
            match &client.backend {
                TransportBackend::Live(live) => live.edit_message(arg_str).map(BridgeOutput::Int),
                TransportBackend::Mock { .. } => {
                    let _: serde_json::Value = serde_json::from_str(arg_str)
                        .map_err(|e| format!("invalid edit JSON: {e}"))?;
                    let mut st = client.queue.lock()?;
                    st.edited_messages.push(arg_str.to_string());
                    Ok(BridgeOutput::Int(st.edited_messages.len() as i64))
                }
            }
        }
        "discord_delete_message" => {
            let client = discord_client(handle)?;
            match &client.backend {
                TransportBackend::Live(live) => live.delete_message(arg_str).map(BridgeOutput::Int),
                TransportBackend::Mock { .. } => {
                    let _: serde_json::Value = serde_json::from_str(arg_str)
                        .map_err(|e| format!("invalid delete JSON: {e}"))?;
                    let mut st = client.queue.lock()?;
                    st.deleted_messages.push(arg_str.to_string());
                    Ok(BridgeOutput::Int(st.deleted_messages.len() as i64))
                }
            }
        }
        "discord_mod_action" => {
            let v: serde_json::Value = serde_json::from_str(arg_str)
                .map_err(|e| format!("invalid moderation JSON: {e}"))?;
            let action = v
                .get("action")
                .and_then(|s| s.as_str())
                .ok_or_else(|| "missing moderation action".to_string())?;
            if !matches!(action, "kick" | "ban" | "unban" | "timeout" | "bulk_delete") {
                return Err(format!("unsupported moderation action: {action}"));
            }
            let reason = v.get("reason").and_then(|s| s.as_str()).unwrap_or("");
            if reason.len() > 512 {
                return Err("audit log reason exceeds 512 bytes".to_string());
            }
            let client = discord_client(handle)?;
            // Older mock clients recorded generic moderate(action, guild, target, reason)
            // calls. Never interpret a missing duration as a live timeout removal.
            let legacy_mock = !client.is_live()
                && v.get("seconds").is_none()
                && v.get("message_ids").is_none()
                && v.get("channel_id").is_none();
            if action == "bulk_delete" && !legacy_mock {
                let (channel, ids) = live::bulk_messages(&v)?;
                return match &client.backend {
                    TransportBackend::Live(live) => live
                        .bulk_delete(channel, &ids, reason)
                        .map(BridgeOutput::Int),
                    TransportBackend::Mock { .. } => {
                        client
                            .queue
                            .lock()?
                            .sent_messages
                            .push(format!("MOD:bulk_delete:{channel}:{ids:?}:{reason}"));
                        Ok(BridgeOutput::Int(1))
                    }
                };
            }
            let timeout = if action == "timeout" && !legacy_mock {
                live::timeout_until(&v)?
            } else {
                None
            };
            let guild_id = v.get("guild_id").and_then(|s| s.as_str()).unwrap_or("");
            if guild_id.parse::<u64>().unwrap_or(0) == 0 {
                return Err("invalid guild_id snowflake for moderation action".to_string());
            }
            let target = v.get("target_id").and_then(|s| s.as_str()).unwrap_or("");
            if target.parse::<u64>().unwrap_or(0) == 0 {
                return Err("invalid target_id snowflake for moderation action".into());
            }
            match &client.backend {
                TransportBackend::Mock { .. } => {
                    let mut st = client.queue.lock()?;
                    st.sent_messages
                        .push(format!("MOD:{action}:{guild_id}:{target}:{reason}"));
                    Ok(BridgeOutput::Int(1))
                }
                TransportBackend::Live(live) => live
                    .moderate(action, guild_id, target, reason, timeout)
                    .map(BridgeOutput::Int),
            }
        }
        "discord_respond_interaction" => {
            let client = discord_client(handle)?;
            match &client.backend {
                TransportBackend::Mock { .. } => {
                    let mut st = client.queue.lock()?;
                    st.interaction_responses+=1;
                    Ok(BridgeOutput::Int(st.interaction_responses))
                }
                TransportBackend::Live(_) => Err(
                    "legacy discord_respond_interaction is mock-only (no interaction token); use discord_reply_interaction"
                        .to_string(),
                ),
            }
        }
        "discord_reply_interaction" => {
            let client = discord_client(handle)?;
            match &client.backend {
                TransportBackend::Live(live) => {
                    let n = live.reply_interaction(&client.queue, arg_str)?;
                    let mut st = client.queue.lock()?;
                    st.interaction_responses += 1;
                    Ok(BridgeOutput::Int(n))
                }
                TransportBackend::Mock { .. } => {
                    let v: serde_json::Value = serde_json::from_str(arg_str)
                        .map_err(|e| format!("invalid interaction JSON: {e}"))?;
                    live::message_components(&v)?;
                    if v["kind"] == "modal" {
                        live::modal_response(&v)?;
                    }
                    if v["kind"] == "autocomplete" {
                        live::autocomplete_choices(&v)?;
                    }
                    let mut st = client.queue.lock()?;
                    st.mock_response(&v)?;
                    st.interaction_responses += 1;
                    Ok(BridgeOutput::Int(st.interaction_responses))
                }
            }
        }
        "discord_connection_state" => {
            let client = discord_client(handle)?;
            let st = client.queue.lock()?;
            Ok(BridgeOutput::Bytes(st.state.as_str().as_bytes().to_vec()))
        }
        "discord_queue_stats" => {
            let client = discord_client(handle)?;
            let mode = if client.is_live() { "live" } else { "mock" };
            let st = client.queue.lock()?;
            let summary = format!(
                "mode={mode} state={} queued={} dropped_normal={} dropped_high={} dup_interactions={}",
                st.state.as_str(),
                st.len(),
                st.dropped_normal,
                st.dropped_high,
                st.duplicate_interactions
            );
            Ok(BridgeOutput::Bytes(summary.into_bytes()))
        }
        "discord_stats" => {
            let client = discord_client(handle)?;
            let st = client.queue.lock()?;
            let summary = format!(
                "slash={} msgs={} replies={}",
                st.slash_commands.len() + st.guild_counts.values().sum::<usize>(),
                st.sent_messages.len(),
                st.interaction_responses
            );
            Ok(BridgeOutput::Bytes(summary.into_bytes()))
        }
        "discord_shutdown" => {
            let removed = {
                let mut reg = registry()
                    .lock()
                    .map_err(|_| "registry poisoned".to_string())?;
                reg.items.remove(&handle)
            };
            let Some(Resource::Discord(client)) = removed else {
                return Err("invalid or already closed Discord client handle".to_string());
            };
            client.shutdown();
            Ok(BridgeOutput::Int(0))
        }
        _ => Err(format!("unknown bridge operation: {op}")),
    }
}

/// # Safety
/// All pointer arguments must either be valid for the given lengths or null when length is 0.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn kr_bridge_call(
    op_ptr: *const u8,
    op_len: u64,
    handle: i64,
    arg_i64: i64,
    arg_f64_bits: u64,
    str_ptr: *const u8,
    str_len: u64,
    out_i64: *mut i64,
    out_f64_bits: *mut u64,
    out_buf_ptr: *mut *mut u8,
    out_buf_len: *mut u64,
    err_buf_ptr: *mut *mut u8,
    err_buf_len: *mut u64,
) -> i32 {
    let result = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: Caller guarantees valid UTF-8 byte slices for op and str.
        let op_bytes = if op_len == 0 {
            &[][..]
        } else {
            unsafe { slice::from_raw_parts(op_ptr, op_len as usize) }
        };
        let str_bytes = if str_len == 0 {
            &[][..]
        } else {
            unsafe { slice::from_raw_parts(str_ptr, str_len as usize) }
        };
        let op = std::str::from_utf8(op_bytes).map_err(|_| "invalid UTF-8 op".to_string())?;
        let arg_str =
            std::str::from_utf8(str_bytes).map_err(|_| "invalid UTF-8 string arg".to_string())?;
        dispatch(op, handle, arg_i64, f64::from_bits(arg_f64_bits), arg_str)
    }));

    match result {
        Ok(Ok(BridgeOutput::Int(v))) => {
            // SAFETY: Caller provides valid out pointers.
            unsafe { *out_i64 = v };
            0
        }
        Ok(Ok(BridgeOutput::Float(v))) => {
            unsafe { *out_f64_bits = v.to_bits() };
            0
        }
        Ok(Ok(BridgeOutput::Bool(v))) => {
            unsafe { *out_i64 = i64::from(v) };
            0
        }
        Ok(Ok(BridgeOutput::Bytes(bytes))) => {
            let (p, l) = alloc_buf(bytes);
            unsafe {
                *out_buf_ptr = p;
                *out_buf_len = l;
            }
            0
        }
        Ok(Err(msg)) => {
            let (p, l) = alloc_buf(msg.into_bytes());
            unsafe {
                *err_buf_ptr = p;
                *err_buf_len = l;
            }
            -1
        }
        Err(_) => {
            let (p, l) = alloc_buf(b"rust panic caught at bridge boundary".to_vec());
            unsafe {
                *err_buf_ptr = p;
                *err_buf_len = l;
            }
            -2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_bounds_and_interaction_priority() {
        let q = BoundedEventQueue::new(3, ConnectionState::MockConnected);
        q.push(EventPriority::Normal, "MESSAGE_CREATE|1".to_string());
        q.push(EventPriority::Normal, "MESSAGE_CREATE|2".to_string());
        q.push(EventPriority::Normal, "MESSAGE_CREATE|3".to_string());
        // Overflow with high-priority interaction: must evict oldest normal, keep interaction first.
        assert!(q.push_interaction("9001", "INTERACTION_CMD|9001|tok|ping".to_string()));
        assert!(!q.push_interaction("9001", "INTERACTION_CMD|9001|tok|ping".to_string()));

        let first = q.poll(Duration::from_millis(10)).unwrap();
        assert!(first.starts_with("INTERACTION_CMD|9001|"));
        let second = q.poll(Duration::from_millis(10)).unwrap();
        assert_eq!(second, "MESSAGE_CREATE|2");
        let third = q.poll(Duration::from_millis(10)).unwrap();
        assert_eq!(third, "MESSAGE_CREATE|3");

        let st = q.lock().unwrap();
        assert_eq!(st.dropped_normal, 1);
        assert_eq!(st.dropped_high, 0);
        assert_eq!(st.duplicate_interactions, 1);
    }

    #[test]
    fn validate_bot_token_rejects_bad_inputs_without_echoing_secret() {
        assert!(validate_bot_token("").is_err());
        assert!(validate_bot_token("MOCK_TRANSPORT").is_err());
        assert!(validate_bot_token("Bearer secret_oauth_token").is_err());
        let bad_secret = "not_a_real_token_secret_xyz";
        let err = validate_bot_token(bad_secret).unwrap_err();
        assert!(!err.contains(bad_secret));
        let ok = validate_bot_token("MTIzNDU2Nzg5MDEyMzQ1Njc4.GhIjKl.MnOpQrStUvWxYz0123456789")
            .expect("well-formed mock bot token");
        assert!(ok.starts_with("MTIz"));
    }

    #[test]
    fn simulator_checks_acknowledgement_and_guild_replacement() {
        let BridgeOutput::Int(h) = dispatch("discord_connect_mock", 0, 8, 0.0, "").unwrap() else {
            panic!()
        };
        let call = |op, body: &str| dispatch(op, h, 0, 0.0, body);
        let response = |kind: &str, token: &str| {
            call("discord_reply_interaction",&serde_json::json!({"interaction_id":"1","token":token,"kind":kind,"content":"test"}).to_string())
        };
        call(
            "discord_inject_mock_event",
            "INTERACTION_CMD|1|mock|hello|11|22|Tester|",
        )
        .unwrap();
        call("discord_poll_event", "").unwrap();
        assert!(response("followup", "mock").is_err());
        assert!(response("reply", "wrong").is_err());
        response("defer", "mock").unwrap();
        assert!(response("reply", "mock").is_err());
        response("edit", "mock").unwrap();
        response("delete", "mock").unwrap();
        assert!(response("edit", "mock").is_err());
        response("followup", "mock").unwrap();
        let sync = |body: &str| call("discord_sync_guild_commands", body);
        assert!(sync("0|[]").is_err());
        for guild in ["11", "22", "11"] {
            sync(&format!(
                r#"{guild}|[{{"name":"ping","description":"Ping"}}]"#
            ))
            .unwrap();
        }
        let stats = || {
            let BridgeOutput::Bytes(v) = call("discord_stats", "").unwrap() else {
                panic!()
            };
            String::from_utf8(v).unwrap()
        };
        assert_eq!(stats(), "slash=2 msgs=0 replies=4");
        sync("11|[]").unwrap();
        assert_eq!(stats(), "slash=1 msgs=0 replies=4");
        call("discord_shutdown", "").unwrap();
    }

    #[test]
    fn mock_and_live_transports_are_strictly_separated() {
        let mock_h = match dispatch("discord_connect_mock", 0, 8, 0.0, "").unwrap() {
            BridgeOutput::Int(id) => id,
            _ => panic!("expected int"),
        };
        assert!(dispatch("discord_start_live_gateway", mock_h, 0, 0.0, "").is_err());
        assert!(
            dispatch(
                "discord_sync_guild_commands",
                mock_h,
                0,
                0.0,
                r#"123456789012345678|[{"name":"ping","description":"Check latency"}]"#
            )
            .is_ok()
        );
        assert!(dispatch("discord_shutdown", mock_h, 0, 0.0, "").is_ok());
        // Double shutdown fails cleanly.
        assert!(dispatch("discord_shutdown", mock_h, 0, 0.0, "").is_err());
    }

    #[test]
    fn live_client_construction_and_clean_shutdown_without_network() {
        let fake_tok = "MTIzNDU2Nzg5MDEyMzQ1Njc4.GhIjKl.MnOpQrStUvWxYz0123456789";
        let live_h = match dispatch("discord_connect_live", 0, 0, 0.0, fake_tok).unwrap() {
            BridgeOutput::Int(id) => id,
            _ => panic!("expected int"),
        };
        // Live client refuses mock session & mock event injection.
        assert!(dispatch("discord_start_mock_session", live_h, 0, 0.0, "Bot").is_err());
        assert!(dispatch("discord_inject_mock_event", live_h, 0, 0.0, "READY|Fake").is_err());
        let legacy = match dispatch(
            "discord_respond_interaction",
            live_h,
            0,
            0.0,
            "123456789012345678:hello",
        ) {
            Err(err) => err,
            Ok(_) => panic!("live legacy respond must fail explicitly"),
        };
        assert!(legacy.contains("mock-only"), "{legacy}");
        let state = match dispatch("discord_connection_state", live_h, 0, 0.0, "").unwrap() {
            BridgeOutput::Bytes(b) => String::from_utf8(b).unwrap(),
            _ => panic!("expected bytes"),
        };
        assert_eq!(state, "DISCONNECTED");
        let timeout_ev = match dispatch("discord_poll_event", live_h, 5, 0.0, "").unwrap() {
            BridgeOutput::Bytes(b) => String::from_utf8(b).unwrap(),
            _ => panic!("expected bytes"),
        };
        assert_eq!(timeout_ev, "TIMEOUT");
        assert!(dispatch("discord_shutdown", live_h, 0, 0.0, "").is_ok());
    }
}
