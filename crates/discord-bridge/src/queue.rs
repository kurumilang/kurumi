//! Bounded, priority-aware, thread-safe event queue for bridging async Rust
//! Discord transport tasks with Kurumi's single-threaded GC main loop.
//!
//! Design invariants:
//! - Total queued events never exceed `capacity` (default: 1024).
//! - High-priority events (`INTERACTION`, `READY`, `RECONNECT`, `DISCONNECT`, `ERROR`)
//!   are dequeued before normal-priority events and evict oldest normal events on overflow
//!   so critical Discord 3-second interaction deadlines are preserved under load.
//! - Blocking `poll(timeout)` uses `Condvar::wait_timeout` (zero busy-spin idle CPU).
//! - Tracks recent interaction IDs (bounded ring of 512) to detect duplicate dispatches.

use std::{
    collections::VecDeque,
    sync::{Condvar, Mutex},
    time::Duration,
};

pub const DEFAULT_QUEUE_CAPACITY: usize = 1024;
const MAX_SEEN_INTERACTIONS: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventPriority {
    High,
    Normal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionState {
    Disconnected,
    Connecting,
    Connected,
    Reconnecting,
    Shutdown,
    MockConnected,
}

impl ConnectionState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Disconnected => "DISCONNECTED",
            Self::Connecting => "CONNECTING",
            Self::Connected => "CONNECTED",
            Self::Reconnecting => "RECONNECTING",
            Self::Shutdown => "SHUTDOWN",
            Self::MockConnected => "MOCK_CONNECTED",
        }
    }
}

pub struct QueueState {
    capacity: usize,
    high: VecDeque<String>,
    normal: VecDeque<String>,
    seen_interactions: VecDeque<String>,
    pub dropped_normal: u64,
    pub dropped_high: u64,
    pub duplicate_interactions: u64,
    pub shutdown: bool,
    pub state: ConnectionState,
    pub slash_commands: Vec<String>,
    pub sent_messages: Vec<String>,
    pub interaction_responses: Vec<String>,
    pub edited_messages: Vec<String>,
    pub deleted_messages: Vec<String>,
    pub bot_application_id: Option<u64>,
}

impl QueueState {
    pub fn new(capacity: usize, initial_state: ConnectionState) -> Self {
        Self {
            capacity: capacity.max(1),
            high: VecDeque::new(),
            normal: VecDeque::new(),
            seen_interactions: VecDeque::new(),
            dropped_normal: 0,
            dropped_high: 0,
            duplicate_interactions: 0,
            shutdown: false,
            state: initial_state,
            slash_commands: Vec::new(),
            sent_messages: Vec::new(),
            interaction_responses: Vec::new(),
            edited_messages: Vec::new(),
            deleted_messages: Vec::new(),
            bot_application_id: None,
        }
    }

    pub fn len(&self) -> usize {
        self.high.len() + self.normal.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn record_interaction_id(&mut self, id: &str) -> bool {
        if self.seen_interactions.iter().any(|existing| existing == id) {
            self.duplicate_interactions += 1;
            return false;
        }
        if self.seen_interactions.len() >= MAX_SEEN_INTERACTIONS {
            self.seen_interactions.pop_front();
        }
        self.seen_interactions.push_back(id.to_string());
        true
    }

    pub fn push(&mut self, priority: EventPriority, event: String) {
        if self.shutdown {
            return;
        }
        if self.len() >= self.capacity {
            match priority {
                EventPriority::High => {
                    if self.normal.pop_front().is_some() {
                        self.dropped_normal += 1;
                    } else if self.high.pop_front().is_some() {
                        self.dropped_high += 1;
                    }
                    self.high.push_back(event);
                }
                EventPriority::Normal => {
                    if self.normal.pop_front().is_some() {
                        self.dropped_normal += 1;
                        self.normal.push_back(event);
                    } else {
                        // Queue is completely full of high-priority events; drop incoming normal.
                        self.dropped_normal += 1;
                    }
                }
            }
            return;
        }
        match priority {
            EventPriority::High => self.high.push_back(event),
            EventPriority::Normal => self.normal.push_back(event),
        }
    }

    pub fn pop(&mut self) -> Option<String> {
        self.high.pop_front().or_else(|| self.normal.pop_front())
    }
}

pub struct BoundedEventQueue {
    inner: Mutex<QueueState>,
    cvar: Condvar,
}

impl BoundedEventQueue {
    pub fn new(capacity: usize, initial_state: ConnectionState) -> Self {
        Self {
            inner: Mutex::new(QueueState::new(capacity, initial_state)),
            cvar: Condvar::new(),
        }
    }

    pub fn lock(&self) -> Result<std::sync::MutexGuard<'_, QueueState>, String> {
        self.inner
            .lock()
            .map_err(|_| "discord queue mutex poisoned".to_string())
    }

    pub fn push(&self, priority: EventPriority, event: String) {
        if let Ok(mut st) = self.inner.lock() {
            if st.shutdown {
                return;
            }
            st.push(priority, event);
            self.cvar.notify_one();
        }
    }

    pub fn push_interaction(&self, interaction_id: &str, event: String) -> bool {
        if let Ok(mut st) = self.inner.lock() {
            if st.shutdown {
                return false;
            }
            if !st.record_interaction_id(interaction_id) {
                return false;
            }
            st.push(EventPriority::High, event);
            self.cvar.notify_one();
            return true;
        }
        false
    }

    pub fn set_state(&self, state: ConnectionState) {
        if let Ok(mut st) = self.inner.lock() {
            st.state = state;
        }
    }

    pub fn set_application_id(&self, app_id: u64) {
        if let Ok(mut st) = self.inner.lock() {
            st.bot_application_id = Some(app_id);
        }
    }

    pub fn application_id(&self) -> Option<u64> {
        self.inner.lock().ok().and_then(|st| st.bot_application_id)
    }

    pub fn poll(&self, timeout: Duration) -> Result<String, String> {
        let mut st = self.lock()?;
        if let Some(ev) = st.pop() {
            return Ok(ev);
        }
        if st.shutdown {
            return Ok("SHUTDOWN".to_string());
        }
        if timeout.is_zero() {
            return Ok("TIMEOUT".to_string());
        }
        let (mut st2, _) = self
            .cvar
            .wait_timeout(st, timeout)
            .map_err(|_| "discord queue condvar poisoned".to_string())?;
        if let Some(ev) = st2.pop() {
            Ok(ev)
        } else if st2.shutdown {
            Ok("SHUTDOWN".to_string())
        } else {
            Ok("TIMEOUT".to_string())
        }
    }

    pub fn mark_shutdown(&self) {
        if let Ok(mut st) = self.inner.lock() {
            st.shutdown = true;
            st.state = ConnectionState::Shutdown;
            self.cvar.notify_all();
        }
    }
}

/// Preserve field content verbatim. Wire records use `encode_wire_field` so that
/// pipes/control characters cannot spoof event fields and decoding is lossless.
pub fn escape_field(raw: &str) -> String {
    raw.to_string()
}

/// Percent-style reversible encoding for pipe-delimited event fields.
pub fn encode_wire_field(raw: &str) -> String {
    raw.replace('%', "%25")
        .replace('|', "%7C")
        .replace('\r', "%0D")
        .replace('\n', "%0A")
}

/// Reversible encoding for `key=value;key=value` command option fields.
pub fn encode_option_part(raw: &str) -> String {
    encode_wire_field(raw)
        .replace(';', "%3B")
        .replace('=', "%3D")
}
