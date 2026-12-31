//! Local database drivers for the native bridge. Each session owns its executor.
//! Connection parameters are structured, and driver errors never echo user data.
use mongodb::{
    bson::{self, Document, doc},
    options::{ClientOptions, ServerAddress},
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    panic::{AssertUnwindSafe, catch_unwind},
    slice,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicI64, Ordering},
    },
    time::Duration,
};
use tokio::runtime::{Builder, Runtime};

const LIMIT: usize = 4 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(5);
type Result<T> = std::result::Result<T, &'static str>;
enum Backend {
    Redis(redis::aio::MultiplexedConnection),
    Postgres(tokio_postgres::Client),
    Mongo(mongodb::Database),
}
struct Session {
    _slot: tokio::sync::SemaphorePermit<'static>,
    backend: Backend,
    runtime: Runtime,
}
static NEXT: AtomicI64 = AtomicI64::new(1);
type Registry = BTreeMap<i64, Arc<Mutex<Session>>>;
static SESSIONS: OnceLock<Mutex<Registry>> = OnceLock::new();
fn sessions() -> &'static Mutex<Registry> {
    SESSIONS.get_or_init(Mutex::default)
}

fn field<'a>(v: &'a Value, name: &str) -> Result<&'a str> {
    v[name].as_str().ok_or("expected string field")
}
fn identifier<'a>(v: &'a Value, name: &str) -> Result<&'a str> {
    field(v, name)
        .ok()
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 63
                && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        })
        .ok_or("invalid database identifier")
}

async fn connect(kind: &str, port: u16, arg: &Value) -> Result<Backend> {
    let host = "127.0.0.1";
    match kind {
        "redis_open" => {
            let client = redis::Client::open((host, port)).map_err(|_| "invalid Redis address")?;
            let conn = client
                .get_multiplexed_async_connection()
                .await
                .map_err(|_| "Redis connection failed")?;
            Ok(Backend::Redis(conn))
        }
        "postgres_open" => {
            let mut cfg = tokio_postgres::Config::new();
            cfg.host(host)
                .port(port)
                .user(identifier(arg, "user")?)
                .dbname(identifier(arg, "database")?)
                .ssl_mode(tokio_postgres::config::SslMode::Disable);
            let (client, connection) = cfg
                .connect(tokio_postgres::NoTls)
                .await
                .map_err(|_| "PostgreSQL connection failed")?;
            tokio::spawn(connection);
            Ok(Backend::Postgres(client))
        }
        "mongo_open" => {
            let name = identifier(arg, "database")?;
            let addr = ServerAddress::parse(format!("{host}:{port}"))
                .map_err(|_| "invalid MongoDB address")?;
            let options = ClientOptions::builder()
                .hosts(vec![addr])
                .direct_connection(true)
                .server_selection_timeout(TIMEOUT)
                .connect_timeout(TIMEOUT)
                .max_pool_size(1)
                .build();
            let client =
                mongodb::Client::with_options(options).map_err(|_| "invalid MongoDB options")?;
            let db = client.database(name);
            db.run_command(doc! {"ping":1})
                .await
                .map_err(|_| "MongoDB connection failed")?;
            Ok(Backend::Mongo(db))
        }
        _ => Err("unknown data backend"),
    }
}

async fn request(db: &mut Backend, op: &str, v: &Value) -> Result<Value> {
    match (db, op) {
        (Backend::Redis(conn), "redis_set") => {
            let mut cmd = redis::cmd("SET");
            cmd.arg(field(v, "key")?).arg(field(v, "value")?);
            let ttl = v["ttl"].as_u64().ok_or("invalid Redis expiry")?;
            if ttl > 0 {
                cmd.arg("EX").arg(ttl);
            }
            cmd.query_async::<()>(conn)
                .await
                .map_err(|_| "Redis SET failed")?;
            Ok(json!({"saved":true}))
        }
        (Backend::Redis(conn), "redis_get") => {
            let value = redis::cmd("GET")
                .arg(field(v, "key")?)
                .query_async::<Option<String>>(conn)
                .await
                .map_err(|_| "Redis GET failed")?;
            Ok(json!({"found":value.is_some(),"value":value.unwrap_or_default()}))
        }
        (Backend::Redis(conn), "redis_delete") => {
            let count = redis::cmd("DEL")
                .arg(field(v, "key")?)
                .query_async::<i64>(conn)
                .await
                .map_err(|_| "Redis DEL failed")?;
            Ok(json!({"count":count}))
        }
        (Backend::Postgres(client), "postgres_exec" | "postgres_query") => {
            // A single typed JSON parameter keeps values separate from SQL text.
            let sql = field(v, "sql")?;
            let param: Value =
                serde_json::from_str(field(v, "param")?).map_err(|_| "invalid JSON parameter")?;
            if op == "postgres_exec" {
                let count = client
                    .execute(sql, &[&param])
                    .await
                    .map_err(|_| "PostgreSQL execution failed")?;
                return Ok(json!({"count":count}));
            }
            let row = client
                .query_one(sql, &[&param])
                .await
                .map_err(|_| "expected one PostgreSQL row")?;
            if row.len() != 1 {
                return Err("expected one JSON column");
            }
            let value: Option<Value> = row.try_get(0).map_err(|_| "expected JSON or JSONB")?;
            Ok(value.unwrap_or(Value::Null))
        }
        (Backend::Mongo(db), "mongo_insert" | "mongo_find_one") => {
            let collection = db.collection::<Document>(identifier(v, "collection")?);
            let document: Value =
                serde_json::from_str(field(v, "document")?).map_err(|_| "invalid JSON document")?;
            let doc =
                bson::serialize_to_document(&document).map_err(|_| "expected BSON document")?;
            if op == "mongo_insert" {
                let result = collection
                    .insert_one(doc)
                    .await
                    .map_err(|_| "MongoDB insert failed")?;
                return serde_json::to_value(result.inserted_id)
                    .map_err(|_| "cannot encode inserted ID");
            }
            let found = collection
                .find_one(doc)
                .await
                .map_err(|_| "MongoDB query failed")?;
            serde_json::to_value(found).map_err(|_| "cannot encode document")
        }
        _ => Err("operation does not match database"),
    }
}

fn dispatch(op: &str, handle: i64, port: i64, input: &[u8]) -> Result<(i64, Vec<u8>)> {
    let arg: Value = if input.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(input).map_err(|_| "invalid database request JSON")?
    };
    let registry = || {
        sessions()
            .lock()
            .map_err(|_| "database registry unavailable")
    };
    if matches!(op, "redis_open" | "postgres_open" | "mongo_open") {
        static SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(64);
        let slot = SLOTS
            .try_acquire()
            .map_err(|_| "too many database sessions")?;
        let port = u16::try_from(port)
            .ok()
            .filter(|&v| v != 0)
            .ok_or("invalid database port")?;
        let runtime = Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| "cannot start database runtime")?;
        let backend = runtime
            .block_on(async { tokio::time::timeout(TIMEOUT, connect(op, port, &arg)).await })
            .map_err(|_| "database connect timeout")??;
        let id = NEXT
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
            .map_err(|_| "session IDs exhausted")?;
        registry()?.insert(
            id,
            Arc::new(Mutex::new(Session {
                backend,
                runtime,
                _slot: slot,
            })),
        );
        return Ok((id, Vec::new()));
    }
    let shared = registry()?
        .get(&handle)
        .cloned()
        .ok_or("unknown database session")?;
    let mut guard = shared.try_lock().map_err(|_| "database session busy")?;
    // A concurrent close may have retired this handle after lookup.
    if !registry()?.contains_key(&handle) {
        return Err("unknown database session");
    }
    let session = &mut *guard;
    if op == "data_close" {
        registry()?.remove(&handle);
        if let Backend::Mongo(db) = &session.backend {
            session
                .runtime
                .block_on(async { db.client().clone().shutdown().immediate(true).await });
        }
        return Ok((1, Vec::new()));
    }
    let result = match session.runtime.block_on(async {
        tokio::time::timeout(TIMEOUT, request(&mut session.backend, op, &arg)).await
    }) {
        Ok(value) => value?,
        Err(_) => {
            // The server may have applied a write. Never replay it or reuse this session.
            registry()?.remove(&handle);
            return Err("database request timeout");
        }
    };
    let bytes = serde_json::to_vec(&result).map_err(|_| "cannot encode database result")?;
    if bytes.len() > LIMIT {
        return Err("database result exceeds 4 MiB");
    }
    Ok((0, bytes))
}

#[unsafe(no_mangle)]
pub extern "C" fn kr_bridge_abi_version() -> u32 {
    1
}
#[unsafe(no_mangle)]
pub extern "C" fn kr_bridge_active_handles() -> i64 {
    sessions().lock().map_or(1, |m| m.len() as i64)
}

/// # Safety
/// The caller must return each nonempty buffer exactly once with its original length.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kr_bridge_free_buf(ptr: *mut u8, len: u64) {
    if !ptr.is_null() {
        unsafe {
            drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(
                ptr,
                len as usize,
            )))
        }
    }
}

/// # Safety
/// Nonempty inputs must be readable for their lengths. Output slots must be writable.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn kr_bridge_call(
    op: *const u8,
    op_len: u64,
    handle: i64,
    port: i64,
    _bits: u64,
    input: *const u8,
    len: u64,
    number: *mut i64,
    _float: *mut u64,
    output: *mut *mut u8,
    size: *mut u64,
    error: *mut *mut u8,
    error_size: *mut u64,
) -> i32 {
    if number.is_null()
        || output.is_null()
        || size.is_null()
        || error.is_null()
        || error_size.is_null()
    {
        return -1;
    }
    let result = catch_unwind(AssertUnwindSafe(|| {
        if op.is_null() || op_len > 64 || len > LIMIT as u64 || (len != 0 && input.is_null()) {
            return Err("invalid database request");
        }
        let op = std::str::from_utf8(unsafe { slice::from_raw_parts(op, op_len as usize) })
            .map_err(|_| "invalid operation")?;
        let bytes = if len == 0 {
            &[]
        } else {
            unsafe { slice::from_raw_parts(input, len as usize) }
        };
        dispatch(op, handle, port, bytes)
    }))
    .unwrap_or(Err("database driver failure"));
    let (code, buf, dest, count) = match result {
        Ok((value, buf)) => {
            unsafe {
                *number = value;
            }
            (0, buf, output, size)
        }
        Err(message) => (-1, message.as_bytes().to_vec(), error, error_size),
    };
    unsafe {
        *count = buf.len() as u64;
        *dest = if buf.is_empty() {
            std::ptr::null_mut()
        } else {
            Box::into_raw(buf.into_boxed_slice()).cast()
        };
    }
    code
}

#[cfg(test)]
mod tests;
