//! Regression tests for pre-release review findings (expected to fail on 9977561).
use kurumi_discord_bridge::{kr_bridge_call, kr_bridge_free_buf};
use std::ptr;

fn call(op: &str, handle: i64, arg_i64: i64, arg: &str) -> (i32, i64, Vec<u8>) {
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
            arg_i64,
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

#[test]
fn bot_prefixed_token_is_accepted() {
    let valid = "MTIzNDU2Nzg5MDEyMzQ1Njc4.GhIjKl.MnOpQrStUvWxYz0123456789";
    let parsed = kurumi_discord_bridge::live::validate_bot_token(&format!("Bot {valid}"))
        .expect("documented optional 'Bot ' prefix must be accepted");
    assert_eq!(parsed, valid);
}

#[test]
fn mock_session_uses_wire_format_understood_by_callback_sdk() {
    let (rc, h, err) = call("discord_connect_mock", 0, 1024, "");
    assert_eq!(rc, 0, "{}", String::from_utf8_lossy(&err));
    let (rc, _, err) = call("discord_start_mock_session", h, 0, "KurumiBot");
    assert_eq!(rc, 0, "{}", String::from_utf8_lossy(&err));
    let mut first = Vec::new();
    for _ in 0..8 {
        let (rc, _, ev) = call("discord_poll_event", h, 1000, "");
        assert_eq!(rc, 0, "{}", String::from_utf8_lossy(&ev));
        let s = String::from_utf8_lossy(&ev).into_owned();
        if s != "TIMEOUT" && !s.is_empty() {
            first = s.into_bytes();
            break;
        }
    }
    let s = String::from_utf8_lossy(&first);
    let tag = s.split('|').next().unwrap_or("");
    assert_eq!(tag, "READY", "first mock event: {s}");
    assert!(
        s.split('|').count() >= 4,
        "READY must carry name|id|app per dispatch_once, got: {s}"
    );
    let _ = call("discord_shutdown", h, 0, "");
}

#[test]
fn field_escape_does_not_destroy_pipes_or_newlines() {
    // Expected-failure probe: live events substitute '|' with U+00A6 and newlines with spaces.
    let escaped = kurumi_discord_bridge::queue::escape_field("a|b\nc");
    assert_eq!(escaped, "a|b\nc");
}
