//! Independent `kr_bridge_v1` SQLite3 Database Bridge for `packages/sqlite`.
//!
//! Security & design invariants:
//! - 100% parameterized statements (`sqlite3_prepare_v2` + `sqlite3_bind_*`); user values
//!   are never interpolated into SQL text.
//! - Zero new Rust crate dependencies (links system `libsqlite3`, Public Domain).
//! - Tracks active database handles via `kr_bridge_active_handles()` for safe `dlclose`.
//! - Busy timeout (5000 ms) configured on open; clean `sqlite3_finalize` on every path.

use std::{
    collections::HashMap,
    ffi::{CStr, CString, c_char, c_double, c_int},
    panic::{AssertUnwindSafe, catch_unwind},
    ptr, slice,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicI64, Ordering},
    },
};

pub const KR_BRIDGE_ABI_V1: u32 = 1;
const MAX_RESULT_ROWS: usize = 10_000;
const MAX_RESULT_BYTES: usize = 4 * 1024 * 1024;

const SQLITE_OK: c_int = 0;
const SQLITE_ROW: c_int = 100;
const SQLITE_DONE: c_int = 101;
const SQLITE_INTEGER: c_int = 1;
const SQLITE_FLOAT: c_int = 2;
const SQLITE_TEXT: c_int = 3;
const SQLITE_BLOB: c_int = 4;
const SQLITE_NULL: c_int = 5;

#[repr(C)]
struct Sqlite3 {
    _private: [u8; 0],
}
#[repr(C)]
struct Sqlite3Stmt {
    _private: [u8; 0],
}

#[link(name = "sqlite3")]
unsafe extern "C" {
    fn sqlite3_open(filename: *const c_char, pp_db: *mut *mut Sqlite3) -> c_int;
    fn sqlite3_close_v2(db: *mut Sqlite3) -> c_int;
    fn sqlite3_busy_timeout(db: *mut Sqlite3, ms: c_int) -> c_int;
    fn sqlite3_errmsg(db: *mut Sqlite3) -> *const c_char;
    fn sqlite3_prepare_v2(
        db: *mut Sqlite3,
        sql: *const c_char,
        n_byte: c_int,
        pp_stmt: *mut *mut Sqlite3Stmt,
        pz_tail: *mut *const c_char,
    ) -> c_int;
    fn sqlite3_bind_int64(stmt: *mut Sqlite3Stmt, idx: c_int, val: i64) -> c_int;
    fn sqlite3_bind_double(stmt: *mut Sqlite3Stmt, idx: c_int, val: c_double) -> c_int;
    fn sqlite3_bind_text(
        stmt: *mut Sqlite3Stmt,
        idx: c_int,
        val: *const c_char,
        n: c_int,
        destructor: isize,
    ) -> c_int;
    fn sqlite3_bind_null(stmt: *mut Sqlite3Stmt, idx: c_int) -> c_int;
    fn sqlite3_step(stmt: *mut Sqlite3Stmt) -> c_int;
    fn sqlite3_finalize(stmt: *mut Sqlite3Stmt) -> c_int;
    fn sqlite3_changes(db: *mut Sqlite3) -> c_int;
    fn sqlite3_column_count(stmt: *mut Sqlite3Stmt) -> c_int;
    fn sqlite3_column_name(stmt: *mut Sqlite3Stmt, n: c_int) -> *const c_char;
    fn sqlite3_column_type(stmt: *mut Sqlite3Stmt, n: c_int) -> c_int;
    fn sqlite3_column_int64(stmt: *mut Sqlite3Stmt, n: c_int) -> i64;
    fn sqlite3_column_double(stmt: *mut Sqlite3Stmt, n: c_int) -> c_double;
    fn sqlite3_column_text(stmt: *mut Sqlite3Stmt, n: c_int) -> *const u8;
    fn sqlite3_column_blob(stmt: *mut Sqlite3Stmt, n: c_int) -> *const u8;
    fn sqlite3_column_bytes(stmt: *mut Sqlite3Stmt, n: c_int) -> c_int;
}

const SQLITE_TRANSIENT: isize = -1;

struct DbConn(*mut Sqlite3);
unsafe impl Send for DbConn {}

impl Drop for DbConn {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { sqlite3_close_v2(self.0) };
            self.0 = ptr::null_mut();
        }
    }
}

struct DbRegistry {
    next_id: AtomicI64,
    conns: Mutex<HashMap<i64, Arc<Mutex<DbConn>>>>,
}

fn registry() -> &'static DbRegistry {
    static REG: OnceLock<DbRegistry> = OnceLock::new();
    REG.get_or_init(|| DbRegistry {
        next_id: AtomicI64::new(1),
        conns: Mutex::new(HashMap::new()),
    })
}

fn alloc_buf(data: Vec<u8>) -> (*mut u8, u64) {
    let mut boxed = data.into_boxed_slice();
    let len = boxed.len() as u64;
    let ptr = boxed.as_mut_ptr();
    std::mem::forget(boxed);
    (ptr, len)
}

fn db_errmsg(db: *mut Sqlite3) -> String {
    if db.is_null() {
        return "null sqlite handle".to_string();
    }
    let p = unsafe { sqlite3_errmsg(db) };
    if p.is_null() {
        "sqlite error".to_string()
    } else {
        unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
    }
}

fn bind_params(
    db: *mut Sqlite3,
    stmt: *mut Sqlite3Stmt,
    params: &[serde_json::Value],
) -> Result<(), String> {
    for (idx, val) in params.iter().enumerate() {
        let pos = (idx + 1) as c_int;
        let rc = match val {
            serde_json::Value::Null => unsafe { sqlite3_bind_null(stmt, pos) },
            serde_json::Value::Bool(b) => unsafe {
                sqlite3_bind_int64(stmt, pos, if *b { 1 } else { 0 })
            },
            serde_json::Value::Number(n) => {
                if let Some(i) = n.as_i64() {
                    unsafe { sqlite3_bind_int64(stmt, pos, i) }
                } else if let Some(f) = n.as_f64() {
                    unsafe { sqlite3_bind_double(stmt, pos, f) }
                } else {
                    return Err("unsupported numeric SQL parameter".to_string());
                }
            }
            serde_json::Value::String(s) => bind_text_param(stmt, pos, s)?,
            _ => return Err("SQL parameters must be null, bool, int, float, or str".to_string()),
        };
        if rc != SQLITE_OK {
            return Err(format!("bind param {pos} failed: {}", db_errmsg(db)));
        }
    }
    Ok(())
}

fn op_open(path: &str) -> Result<i64, String> {
    let cpath = CString::new(path).map_err(|_| "database path contains NUL".to_string())?;
    let mut db: *mut Sqlite3 = ptr::null_mut();
    let rc = unsafe { sqlite3_open(cpath.as_ptr(), &mut db) };
    if rc != SQLITE_OK || db.is_null() {
        let msg = db_errmsg(db);
        if !db.is_null() {
            unsafe { sqlite3_close_v2(db) };
        }
        return Err(format!("sqlite_open failed: {msg}"));
    }
    unsafe { sqlite3_busy_timeout(db, 5000) };
    let id = registry().next_id.fetch_add(1, Ordering::Relaxed);
    registry()
        .conns
        .lock()
        .map_err(|_| "sqlite registry poisoned".to_string())?
        .insert(id, Arc::new(Mutex::new(DbConn(db))));
    Ok(id)
}

fn op_close(handle: i64) -> Result<(), String> {
    // Dropping the last Arc closes the connection; an in-flight query keeps it alive
    // until it finishes instead of racing with sqlite3_close_v2.
    let entry = registry()
        .conns
        .lock()
        .map_err(|_| "sqlite registry poisoned".to_string())?
        .remove(&handle);
    drop(entry);
    Ok(())
}

fn bind_text_param(stmt: *mut Sqlite3Stmt, pos: c_int, s: &str) -> Result<c_int, String> {
    let len = c_int::try_from(s.len())
        .map_err(|_| "SQL text parameter exceeds SQLite c_int length limit".to_string())?;
    Ok(unsafe {
        sqlite3_bind_text(
            stmt,
            pos,
            s.as_ptr().cast::<c_char>(),
            len,
            SQLITE_TRANSIENT,
        )
    })
}

fn op_exec_or_query(handle: i64, req_json: &str, is_query: bool) -> Result<Vec<u8>, String> {
    let v: serde_json::Value =
        serde_json::from_str(req_json).map_err(|e| format!("invalid sqlite request JSON: {e}"))?;
    let sql = v
        .get("sql")
        .and_then(|s| s.as_str())
        .ok_or_else(|| "missing 'sql' field".to_string())?;
    let params = v
        .get("params")
        .and_then(|a| a.as_array())
        .map(Vec::as_slice)
        .unwrap_or(&[]);

    let sql_c = CString::new(sql).map_err(|_| "SQL text contains NUL byte".to_string())?;

    let conn_lock = {
        let conns = registry()
            .conns
            .lock()
            .map_err(|_| "sqlite registry poisoned".to_string())?;
        conns
            .get(&handle)
            .cloned()
            .ok_or_else(|| "invalid sqlite connection handle".to_string())?
    };
    let conn = conn_lock
        .lock()
        .map_err(|_| "sqlite connection lock poisoned".to_string())?;
    let db = conn.0;

    if !is_query {
        // Multi-statement exec: prepare/execute each statement to the end of the SQL text.
        let mut changes: i64 = 0;
        let mut executed: usize = 0;
        let mut cursor = sql_c.as_ptr();
        loop {
            let mut stmt: *mut Sqlite3Stmt = ptr::null_mut();
            let mut tail: *const c_char = ptr::null();
            let rc = unsafe { sqlite3_prepare_v2(db, cursor, -1, &mut stmt, &mut tail) };
            if rc != SQLITE_OK {
                return Err(format!("sqlite prepare failed: {}", db_errmsg(db)));
            }
            if stmt.is_null() {
                break;
            }
            if executed > 0 && !params.is_empty() {
                unsafe { sqlite3_finalize(stmt) };
                return Err(
                    "SQL parameters are only supported for a single statement in sqlite_exec"
                        .to_string(),
                );
            }
            let res = (|| -> Result<i64, String> {
                bind_params(db, stmt, params)?;
                // Drain all rows (including RETURNING output) until DONE.
                loop {
                    let step_rc = unsafe { sqlite3_step(stmt) };
                    if step_rc == SQLITE_DONE {
                        break;
                    }
                    if step_rc == SQLITE_ROW {
                        continue;
                    }
                    return Err(format!("sqlite exec failed: {}", db_errmsg(db)));
                }
                Ok(i64::from(unsafe { sqlite3_changes(db) }))
            })();
            unsafe { sqlite3_finalize(stmt) };
            changes = changes
                .checked_add(res?)
                .ok_or_else(|| "sqlite changes counter overflow".to_string())?;
            executed += 1;
            if tail.is_null() || tail == cursor {
                break;
            }
            cursor = tail;
        }
        return Ok(serde_json::json!({ "changes": changes })
            .to_string()
            .into_bytes());
    }

    // Query: exactly one statement; reject silent trailing-statement truncation.
    let mut stmt: *mut Sqlite3Stmt = ptr::null_mut();
    let mut tail: *const c_char = ptr::null();
    let rc = unsafe { sqlite3_prepare_v2(db, sql_c.as_ptr(), -1, &mut stmt, &mut tail) };
    if rc != SQLITE_OK || stmt.is_null() {
        if !stmt.is_null() {
            unsafe { sqlite3_finalize(stmt) };
        }
        return Err(format!("sqlite prepare failed: {}", db_errmsg(db)));
    }
    if !tail.is_null() {
        let mut extra: *mut Sqlite3Stmt = ptr::null_mut();
        let mut extra_tail: *const c_char = ptr::null();
        let extra_rc = unsafe { sqlite3_prepare_v2(db, tail, -1, &mut extra, &mut extra_tail) };
        if extra_rc != SQLITE_OK {
            let msg = db_errmsg(db);
            unsafe { sqlite3_finalize(stmt) };
            return Err(format!("sqlite prepare failed: {msg}"));
        }
        if !extra.is_null() {
            unsafe {
                sqlite3_finalize(extra);
                sqlite3_finalize(stmt);
            }
            return Err("sqlite_query expects exactly one SQL statement".to_string());
        }
    }

    let res = (|| -> Result<Vec<u8>, String> {
        bind_params(db, stmt, params)?;
        let col_count = unsafe { sqlite3_column_count(stmt) };
        // Disambiguate duplicate column names deterministically instead of overwriting.
        let mut used_names = std::collections::HashSet::new();
        let mut col_names = Vec::with_capacity(col_count.max(0) as usize);
        for c in 0..col_count {
            let cname_p = unsafe { sqlite3_column_name(stmt, c) };
            let base = if cname_p.is_null() {
                format!("col_{c}")
            } else {
                unsafe { CStr::from_ptr(cname_p) }
                    .to_string_lossy()
                    .into_owned()
            };
            let mut name = base.clone();
            let mut suffix = 2usize;
            while !used_names.insert(name.clone()) {
                name = format!("{base}_{suffix}");
                suffix += 1;
            }
            col_names.push(name);
        }
        let mut rows = Vec::new();
        let mut result_bytes: usize = 2; // "[]"
        loop {
            let step_rc = unsafe { sqlite3_step(stmt) };
            if step_rc == SQLITE_DONE {
                break;
            }
            if step_rc != SQLITE_ROW {
                return Err(format!("sqlite query failed: {}", db_errmsg(db)));
            }
            if rows.len() >= MAX_RESULT_ROWS {
                return Err(format!(
                    "sqlite query result exceeds {MAX_RESULT_ROWS} row limit"
                ));
            }
            let mut obj = serde_json::Map::new();
            for (cname, ci) in col_names.iter().zip(0..col_count) {
                let c = ci;
                let ctype = unsafe { sqlite3_column_type(stmt, c) };
                let jval = match ctype {
                    SQLITE_INTEGER => {
                        serde_json::Value::from(unsafe { sqlite3_column_int64(stmt, c) })
                    }
                    SQLITE_FLOAT => {
                        serde_json::Value::from(unsafe { sqlite3_column_double(stmt, c) })
                    }
                    SQLITE_TEXT => {
                        let tp = unsafe { sqlite3_column_text(stmt, c) };
                        let len = unsafe { sqlite3_column_bytes(stmt, c) }.max(0) as usize;
                        if tp.is_null() || len == 0 {
                            serde_json::Value::String(String::new())
                        } else {
                            let bytes = unsafe { slice::from_raw_parts(tp, len) };
                            match std::str::from_utf8(bytes) {
                                Ok(text) => serde_json::Value::String(text.to_string()),
                                Err(_) => {
                                    return Err(format!(
                                        "sqlite TEXT column '{cname}' contains invalid UTF-8"
                                    ));
                                }
                            }
                        }
                    }
                    SQLITE_BLOB => {
                        let bp = unsafe { sqlite3_column_blob(stmt, c) };
                        let len = unsafe { sqlite3_column_bytes(stmt, c) }.max(0) as usize;
                        if bp.is_null() || len == 0 {
                            serde_json::Value::Object(
                                [(
                                    "$blob".to_string(),
                                    serde_json::Value::String(String::new()),
                                )]
                                .into_iter()
                                .collect(),
                            )
                        } else {
                            let bytes = unsafe { slice::from_raw_parts(bp, len) };
                            const HEX: &[u8; 16] = b"0123456789abcdef";
                            let mut hex = String::with_capacity(bytes.len() * 2);
                            for b in bytes {
                                hex.push(HEX[(b >> 4) as usize] as char);
                                hex.push(HEX[(b & 0x0f) as usize] as char);
                            }
                            serde_json::Value::Object(
                                [("$blob".to_string(), serde_json::Value::String(hex))]
                                    .into_iter()
                                    .collect(),
                            )
                        }
                    }
                    SQLITE_NULL => serde_json::Value::Null,
                    _ => serde_json::Value::Null,
                };
                obj.insert(cname.clone(), jval);
            }
            let row_value = serde_json::Value::Object(obj);
            let row_len = row_value.to_string().len();
            result_bytes = result_bytes
                .checked_add(row_len + 1)
                .ok_or_else(|| "sqlite query result size overflow".to_string())?;
            if result_bytes > MAX_RESULT_BYTES {
                return Err(format!(
                    "sqlite query result exceeds {MAX_RESULT_BYTES} byte limit"
                ));
            }
            rows.push(row_value);
        }
        Ok(serde_json::Value::Array(rows).to_string().into_bytes())
    })();

    unsafe { sqlite3_finalize(stmt) };
    res
}

#[unsafe(no_mangle)]
pub extern "C" fn kr_bridge_abi_version() -> u32 {
    KR_BRIDGE_ABI_V1
}

#[unsafe(no_mangle)]
pub extern "C" fn kr_bridge_active_handles() -> i64 {
    registry().conns.lock().map(|m| m.len() as i64).unwrap_or(0)
}

/// # Safety
/// Must only be called with a `(ptr, len)` pair previously returned by `kr_bridge_call`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kr_bridge_free_buf(ptr: *mut u8, len: u64) {
    if !ptr.is_null() {
        let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
            let s = slice::from_raw_parts_mut(ptr, len as usize);
            drop(Box::from_raw(s));
        }));
    }
}

/// # Safety
/// Pointer arguments must be valid for their given lengths or null when length is 0.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn kr_bridge_call(
    op_ptr: *const u8,
    op_len: u64,
    handle: i64,
    _arg_i64: i64,
    _arg_f64_bits: u64,
    str_ptr: *const u8,
    str_len: u64,
    out_i64: *mut i64,
    _out_f64_bits: *mut u64,
    out_buf_ptr: *mut *mut u8,
    out_buf_len: *mut u64,
    err_buf_ptr: *mut *mut u8,
    err_buf_len: *mut u64,
) -> i32 {
    let result = catch_unwind(AssertUnwindSafe(|| {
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
        match op {
            "sqlite_open" => {
                let id = op_open(arg_str)?;
                if !out_i64.is_null() {
                    unsafe { *out_i64 = id };
                }
                Ok(Vec::new())
            }
            "sqlite_close" => {
                op_close(handle)?;
                Ok(b"ok".to_vec())
            }
            "sqlite_exec" => op_exec_or_query(handle, arg_str, false),
            "sqlite_query" => op_exec_or_query(handle, arg_str, true),
            _ => Err(format!("unknown sqlite bridge op: {op}")),
        }
    }));

    match result {
        Ok(Ok(bytes)) => {
            if !bytes.is_empty() && !out_buf_ptr.is_null() && !out_buf_len.is_null() {
                let (p, l) = alloc_buf(bytes);
                unsafe {
                    *out_buf_ptr = p;
                    *out_buf_len = l;
                }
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
            let (p, l) = alloc_buf(b"rust panic caught at sqlite bridge boundary".to_vec());
            unsafe {
                *err_buf_ptr = p;
                *err_buf_len = l;
            }
            -2
        }
    }
}
