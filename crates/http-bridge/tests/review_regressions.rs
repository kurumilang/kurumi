//! Regression tests for pre-release HTTP bridge findings (expected to fail on 9977561).
use kurumi_http_bridge::{kr_bridge_call, kr_bridge_free_buf};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    ptr,
    sync::mpsc,
    thread,
    time::Duration,
};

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
fn relative_redirect_location_is_resolved_against_current_url() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        for stream in listener.incoming().take(2) {
            let mut s = stream.unwrap();
            let mut buf = [0u8; 2048];
            let _ = s.read(&mut buf);
            let req = String::from_utf8_lossy(&buf);
            let resp = if req.starts_with("GET /start ") {
                "HTTP/1.1 302 Found\r\nLocation: /final\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            } else {
                "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok"
            };
            let _ = s.write_all(resp.as_bytes());
        }
    });
    let req = format!(
        "{{\"method\":\"GET\",\"url\":\"http://127.0.0.1:{port}/start\",\"body\":\"\",\"headers\":{{}}}}"
    );
    let (rc, _, out) = call("http_request", 0, 5000, &req);
    assert_eq!(
        rc,
        0,
        "relative redirect failed: {}",
        String::from_utf8_lossy(&out)
    );
    let v: serde_json::Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(v["status"], 200);
    assert_eq!(v["body"], "ok");
}

#[test]
fn server_rejects_crlf_in_response_content_type() {
    let (rc, _, start) = call("http_server_start", 0, 0, "");
    assert_eq!(rc, 0, "{}", String::from_utf8_lossy(&start));
    let v: serde_json::Value = serde_json::from_slice(&start).unwrap();
    let port = v["port"].as_u64().unwrap() as u16;
    let handle = v["handle"].as_i64().unwrap();

    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        s.write_all(b"GET / HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
        let mut out = Vec::new();
        let _ = s.read_to_end(&mut out);
        let _ = tx.send(out);
    });

    let mut req_id = None;
    for _ in 0..20 {
        let (rc, _, poll) = call("http_server_poll", handle, 200, "");
        assert_eq!(rc, 0, "{}", String::from_utf8_lossy(&poll));
        if !poll.is_empty() {
            let p: serde_json::Value = serde_json::from_slice(&poll).unwrap();
            req_id = p["id"].as_i64();
            break;
        }
    }
    let req_id = req_id.expect("request was not delivered to poll");
    let body = serde_json::json!({
        "status": 200,
        "content_type": "text/plain\r\nX-Injected: 1",
        "body": "hi"
    })
    .to_string();
    let (rc, _, _) = call("http_server_respond", handle, req_id, &body);
    assert_eq!(rc, 0);
    let response = rx.recv_timeout(Duration::from_secs(4)).unwrap();
    let _ = call("http_server_stop", handle, 0, "");
    let text = String::from_utf8_lossy(&response);
    assert!(
        !text.contains("X-Injected"),
        "CRLF header injection: {text}"
    );
}
