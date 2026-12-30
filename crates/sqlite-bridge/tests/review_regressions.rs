//! Regression tests for pre-release SQLite bridge findings (expected to fail on 9977561).
use kurumi_sqlite_bridge::{kr_bridge_call, kr_bridge_free_buf};
use std::{
    ptr,
    sync::atomic::{AtomicU64, Ordering},
};

static SEQ: AtomicU64 = AtomicU64::new(0);

fn call(op: &str, handle: i64, arg: &str) -> (i32, i64, Vec<u8>) {
    let mut out_i = 0i64;
    let mut out_f = 0u64;
    let mut buf_p: *mut u8 = ptr::null_mut();
    let mut buf_l = 0u64;
    let mut err_p: *mut u8 = ptr::null_mut();
    let mut err_l = 0u64;
    let rc = unsafe {
        kr_bridge_call(
            op.as_ptr(),
            op.len() as u64,
            handle,
            0,
            0,
            arg.as_ptr(),
            arg.len() as u64,
            &mut out_i,
            &mut out_f,
            &mut buf_p,
            &mut buf_l,
            &mut err_p,
            &mut err_l,
        )
    };
    let bytes = if rc == 0 {
        let v = if buf_p.is_null() {
            Vec::new()
        } else {
            unsafe { std::slice::from_raw_parts(buf_p, buf_l as usize) }.to_vec()
        };
        if !buf_p.is_null() {
            unsafe { kr_bridge_free_buf(buf_p, buf_l) };
        }
        v
    } else {
        let v = if err_p.is_null() {
            Vec::new()
        } else {
            unsafe { std::slice::from_raw_parts(err_p, err_l as usize) }.to_vec()
        };
        if !err_p.is_null() {
            unsafe { kr_bridge_free_buf(err_p, err_l) };
        }
        v
    };
    (rc, out_i, bytes)
}

fn open_db() -> (i64, std::path::PathBuf) {
    let path = std::env::temp_dir().join(format!(
        "kurumi-review-sqlite-{}-{}.db",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_file(&path);
    let (rc, h, out) = call("sqlite_open", 0, path.to_str().unwrap());
    assert_eq!(rc, 0, "{}", String::from_utf8_lossy(&out));
    (h, path)
}

#[test]
fn multi_statement_exec_does_not_silently_drop_statements() {
    let (h, path) = open_db();
    let (rc, _, out) = call(
        "sqlite_exec",
        h,
        r#"{"sql":"CREATE TABLE m1(x INT); CREATE TABLE m2(y INT);","params":[]}"#,
    );
    assert_eq!(rc, 0, "{}", String::from_utf8_lossy(&out));
    let (rc, _, res) = call(
        "sqlite_query",
        h,
        r#"{"sql":"SELECT name FROM sqlite_master WHERE type='table' ORDER BY name","params":[]}"#,
    );
    assert_eq!(rc, 0, "{}", String::from_utf8_lossy(&res));
    let v: serde_json::Value = serde_json::from_slice(&res).unwrap();
    assert_eq!(
        v.as_array().map(Vec::len),
        Some(2),
        "second statement silently ignored: {v}"
    );
    let _ = call("sqlite_close", h, "");
    let _ = std::fs::remove_file(path);
}

#[test]
fn blob_values_are_not_silently_converted_to_null() {
    let (h, path) = open_db();
    let _ = call(
        "sqlite_exec",
        h,
        r#"{"sql":"CREATE TABLE t(b BLOB)","params":[]}"#,
    );
    let _ = call(
        "sqlite_exec",
        h,
        r#"{"sql":"INSERT INTO t VALUES (X'000102')","params":[]}"#,
    );
    let (rc, _, res) = call(
        "sqlite_query",
        h,
        r#"{"sql":"SELECT b FROM t","params":[]}"#,
    );
    let text = String::from_utf8_lossy(&res);
    assert!(
        rc != 0 || !text.contains("\"b\":null"),
        "BLOB silently lost as null: {text}"
    );
    let _ = call("sqlite_close", h, "");
    let _ = std::fs::remove_file(path);
}

#[test]
fn duplicate_column_names_are_not_silently_overwritten() {
    let (h, path) = open_db();
    let (rc, _, res) = call(
        "sqlite_query",
        h,
        r#"{"sql":"SELECT 1 AS x, 2 AS x","params":[]}"#,
    );
    assert_eq!(rc, 0, "{}", String::from_utf8_lossy(&res));
    let v: serde_json::Value = serde_json::from_slice(&res).unwrap();
    let obj = v[0].as_object().unwrap();
    assert!(
        obj.len() == 2 || rc != 0,
        "duplicate column silently collapsed to one key: {v}"
    );
    let _ = call("sqlite_close", h, "");
    let _ = std::fs::remove_file(path);
}
