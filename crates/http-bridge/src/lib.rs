//! Independent `kr_bridge_v1` HTTP/HTTPS Client Bridge for `packages/http`.
//!
//! Proves Kurumi's Native Bridge v1 is reusable for arbitrary Rust ecosystems with zero
//! compiler special-casing. Uses `hyper` + `hyper-rustls` (WebPKI roots, strict TLS
//! verification always enabled — never disabled) + `tokio` timeout enforcement.

mod server;
mod transport;
mod websocket;

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    slice,
    sync::OnceLock,
    time::Duration,
};

use bytes::Bytes;
use http::{Method, Request};
use http_body_util::{BodyExt, Full};
use hyper_rustls::HttpsConnectorBuilder;
use hyper_util::{client::legacy::Client, rt::TokioExecutor};
use tokio::runtime::Runtime;

pub const KR_BRIDGE_ABI_V1: u32 = 1;
const MAX_RESPONSE_BYTES: usize = 4 * 1024 * 1024;

pub(crate) fn build_runtime() -> Result<Runtime, String> {
    static TLS_INIT: OnceLock<()> = OnceLock::new();
    TLS_INIT.get_or_init(|| {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("kurumi-http-rt")
        .enable_all()
        .build()
        .map_err(|e| format!("failed to build Tokio HTTP runtime: {e}"))
}

fn alloc_buf(data: Vec<u8>) -> (*mut u8, u64) {
    let mut boxed = data.into_boxed_slice();
    let len = boxed.len() as u64;
    let ptr = boxed.as_mut_ptr();
    std::mem::forget(boxed);
    (ptr, len)
}

#[unsafe(no_mangle)]
pub extern "C" fn kr_bridge_abi_version() -> u32 {
    KR_BRIDGE_ABI_V1
}

#[unsafe(no_mangle)]
pub extern "C" fn kr_bridge_active_handles() -> i64 {
    server::active_server_count() + websocket::active_count()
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

fn resolve_redirect_url(current: &str, location: &str) -> Result<String, String> {
    let loc = location.split('#').next().unwrap_or(location);
    let base: http::Uri = current
        .parse()
        .map_err(|_| "redirect base URL is invalid".to_string())?;
    if let Ok(uri) = loc.parse::<http::Uri>()
        && uri.scheme().is_some()
    {
        return Ok(loc.to_string());
    }
    let scheme = base
        .scheme_str()
        .ok_or_else(|| "redirect base URL has no scheme".to_string())?;
    let authority = base
        .authority()
        .ok_or_else(|| "redirect base URL has no authority".to_string())?;
    if let Some(rest) = loc.strip_prefix("//") {
        return Ok(format!("{scheme}://{rest}"));
    }
    let path = if loc.starts_with('/') {
        loc.to_string()
    } else if loc.starts_with('?') {
        format!("{}{}", base.path(), loc)
    } else if loc.is_empty() {
        base.path_and_query()
            .map(|pq| pq.as_str().to_string())
            .unwrap_or_else(|| "/".to_string())
    } else {
        let base_path = base.path();
        let dir = base_path
            .rfind('/')
            .map(|i| &base_path[..=i])
            .unwrap_or("/");
        format!("{dir}{loc}")
    };
    Ok(format!("{scheme}://{authority}{path}"))
}

fn execute_http(req_json: &str, timeout_ms: i64, binary_body: bool) -> Result<Vec<u8>, String> {
    let v: serde_json::Value =
        serde_json::from_str(req_json).map_err(|e| format!("invalid http request JSON: {e}"))?;
    let method_str = v.get("method").and_then(|s| s.as_str()).unwrap_or("GET");
    let method: Method = method_str
        .parse()
        .map_err(|_| format!("invalid HTTP method: {method_str}"))?;
    let url = v
        .get("url")
        .and_then(|s| s.as_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "missing HTTP url".to_string())?
        .to_string();
    let body_str = v
        .get("body")
        .and_then(|s| s.as_str())
        .unwrap_or("")
        .to_string();
    let headers: Vec<(String, String)> = v
        .get("headers")
        .and_then(|h| h.as_object())
        .map(|obj| {
            obj.iter()
                .filter_map(|(k, val)| Some((k.clone(), val.as_str()?.to_string())))
                .collect()
        })
        .unwrap_or_default();

    let timeout = Duration::from_millis(timeout_ms.clamp(100, 120_000) as u64);
    let runtime = build_runtime()?;

    let result = runtime.block_on(async move {
        #[allow(deprecated)]
        let https = HttpsConnectorBuilder::new()
            .with_webpki_roots()
            .https_or_http()
            .enable_http1()
            .enable_http2()
            .build();
        let client = Client::builder(TokioExecutor::new()).build::<_, Full<Bytes>>(https);

        let mut current_url = url;
        let mut current_method = method;
        let mut current_body = body_str;
        let mut current_headers = headers;
        let mut redirects = 0u8;

        let resp = loop {
            let mut builder = Request::builder()
                .method(current_method.clone())
                .uri(&current_url);
            for (k, val) in &current_headers {
                builder = builder.header(k.as_str(), val.as_str());
            }
            let req = builder
                .body(Full::new(Bytes::from(current_body.clone())))
                .map_err(|e| format!("failed to build HTTP request: {e}"))?;

            let resp = tokio::time::timeout(timeout, client.request(req))
                .await
                .map_err(|_| "HTTP request timed out".to_string())?
                .map_err(|e| format!("HTTP request failed: {e}"))?;

            let st_code = resp.status().as_u16();
            if matches!(st_code, 301 | 302 | 303 | 307 | 308)
                && redirects < 5
                && let Some(loc) = resp
                    .headers()
                    .get(http::header::LOCATION)
                    .and_then(|v| v.to_str().ok())
            {
                let resolved = resolve_redirect_url(&current_url, loc)?;
                let old_uri: http::Uri = current_url.parse().unwrap_or_default();
                let next_uri: http::Uri = resolved
                    .parse()
                    .map_err(|_| "invalid redirect URI".to_string())?;
                // Strip sensitive auth/cookie headers on cross-origin redirects!
                let same_origin = old_uri.scheme() == next_uri.scheme()
                    && old_uri.host() == next_uri.host()
                    && old_uri.port_u16() == next_uri.port_u16();
                if !same_origin {
                    current_headers.retain(|(k, _)| {
                        !k.eq_ignore_ascii_case("authorization")
                            && !k.eq_ignore_ascii_case("cookie")
                    });
                }
                if matches!(st_code, 301..=303)
                    && current_method != Method::GET
                    && current_method != Method::HEAD
                {
                    current_method = Method::GET;
                    current_body.clear();
                }
                current_url = resolved;
                redirects += 1;
                continue;
            }
            break resp;
        };

        let status = resp.status().as_u16();
        let content_type = resp
            .headers()
            .get(http::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();

        let mut body = resp.into_body();
        let mut collected: Vec<u8> = Vec::new();
        loop {
            let frame = tokio::time::timeout(timeout, body.frame())
                .await
                .map_err(|_| "HTTP body read timed out".to_string())?;
            let Some(frame) = frame else {
                break;
            };
            let frame = frame.map_err(|e| format!("HTTP body read failed: {e}"))?;
            if let Ok(data) = frame.into_data() {
                if collected.len().saturating_add(data.len()) > MAX_RESPONSE_BYTES {
                    return Err("HTTP response exceeds 4 MiB limit".to_string());
                }
                collected.extend_from_slice(&data);
            }
        }

        if binary_body {
            Ok(collected)
        } else {
            let text = String::from_utf8(collected)
                .map_err(|_| "HTTP response body is not valid UTF-8".to_string())?;
            let out = serde_json::json!({
                "status": status,
                "content_type": content_type,
                "body": text,
            });
            Ok(out.to_string().into_bytes())
        }
    });
    // Drop the runtime before returning to FFI so no library worker threads
    // outlive a subsequent dlclose of this bridge.
    drop(runtime);
    result
}

/// # Safety
/// Pointer arguments must be valid for their given lengths or null when length is 0.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn kr_bridge_call(
    op_ptr: *const u8,
    op_len: u64,
    handle: i64,
    arg_i64: i64,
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
            "http_request" => execute_http(arg_str, arg_i64, false),
            "http_request_bytes" => execute_http(arg_str, arg_i64, true),
            "ws_listen" => websocket::listen(arg_i64, None),
            "ws_listen_tls" => websocket::listen(arg_i64, Some(transport::tls(arg_str)?)),
            "ws_stop" => {
                websocket::stop(handle)?;
                Ok(b"ok".to_vec())
            }
            "ws_accept" => {
                unsafe {
                    *out_i64 = websocket::accept(handle, arg_i64)?;
                }
                Ok(vec![])
            }
            "ws_receive_bytes" => websocket::receive_bytes(handle),
            "ws_send_bytes" | "ws_ping" => {
                unsafe {
                    *out_i64 = websocket::send_bytes(handle, arg_str, op == "ws_ping")? as i64;
                }
                Ok(vec![])
            }
            "ws_connect" => {
                let id = websocket::connect(arg_str, arg_i64)?;
                unsafe { *out_i64 = id };
                Ok(Vec::new())
            }
            "ws_send_text" => {
                websocket::send_text(handle, arg_str)?;
                unsafe { *out_i64 = arg_str.len() as i64 };
                Ok(Vec::new())
            }
            "ws_poll_text" => websocket::poll_text(handle),
            "ws_receive_text" => websocket::receive_text(handle),
            "ws_close" => {
                websocket::close(handle)?;
                unsafe { *out_i64 = 1 };
                Ok(Vec::new())
            }
            "http_server_tls" => server::listen(arg_i64, Some(transport::tls(arg_str)?)),
            "http_stream_write" => server::stream_write(handle, arg_i64, Some(arg_str)),
            "http_stream_finish" => server::stream_write(handle, arg_i64, None),
            "http_server_start" => server::start_server(arg_i64),
            "http_server_poll" => server::poll_request(handle, arg_i64),
            "http_server_respond" => server::respond_request(handle, arg_i64, arg_str),
            "http_server_stop" => server::stop_server(handle),
            _ => Err(format!("unknown http bridge op: {op}")),
        }
    }));

    match result {
        Ok(Ok(bytes)) => {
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
            let (p, l) = alloc_buf(b"rust panic caught at http bridge boundary".to_vec());
            unsafe {
                *err_buf_ptr = p;
                *err_buf_len = l;
            }
            -2
        }
    }
}
