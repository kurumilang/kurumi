//! Native standard functions. Arguments stay rooted in the caller until return.
use crate::abi::{Frame, RuntimeContext, kr_alloc_v1};
use hmac::{Hmac, KeyInit, Mac};
use sha2::{Digest, Sha256};
use std::{
    fs,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};
use subtle::ConstantTimeEq;
use time::{OffsetDateTime, UtcOffset, format_description::well_known::Rfc3339};

const INVALID: i32 = 71;

// Both literal and heap byte strings carry an eight-byte length at offset 8.
// The compiler supplies a live, immutable header with that many payload bytes.
unsafe fn bytes<'a>(header: *const u8) -> &'a [u8] {
    let len = unsafe { header.add(8).cast::<usize>().read_unaligned() };
    unsafe { std::slice::from_raw_parts(header.add(16), len) }
}

unsafe fn write_bytes(
    ctx: *mut RuntimeContext,
    frame: *mut Frame,
    index: usize,
    value: &[u8],
) -> i32 {
    let status = kr_alloc_v1(ctx, frame, index, value.len(), 1);
    if status == 0 {
        // kr_alloc_v1 validated the frame and registered the new output root.
        unsafe {
            let header = frame.add(1).cast::<*mut u8>().add(index).read();
            std::ptr::copy_nonoverlapping(value.as_ptr(), header.add(16), value.len());
        }
    }
    status
}

#[unsafe(no_mangle)]
unsafe extern "C" fn kr_str_case_v1(
    ctx: *mut RuntimeContext,
    frame: *mut Frame,
    index: usize,
    text: *const u8,
    upper: i64,
    _at: u64,
) -> i32 {
    let Ok(s) = std::str::from_utf8(unsafe { bytes(text) }) else {
        return INVALID;
    };
    let out = if upper != 0 {
        s.to_uppercase()
    } else {
        s.to_lowercase()
    };
    unsafe { write_bytes(ctx, frame, index, out.as_bytes()) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn kr_digest_v1(
    ctx: *mut RuntimeContext,
    frame: *mut Frame,
    index: usize,
    data: *const u8,
    key: *const u8,
) -> i32 {
    let input = unsafe { bytes(data) };
    let digest = if key.is_null() {
        Sha256::digest(input)
    } else {
        let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(unsafe { bytes(key) }) else {
            return INVALID;
        };
        mac.update(input);
        mac.finalize().into_bytes()
    };
    unsafe { write_bytes(ctx, frame, index, &digest) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn kr_secure_eq_v1(left: *const u8, right: *const u8) -> i32 {
    let (a, b) = unsafe { (bytes(left), bytes(right)) };
    i32::from(a.ct_eq(b).unwrap_u8())
}

enum Value {
    Scalar(i64),
    Text(String),
}

fn temporary(dir: &str) -> Result<Value, &'static str> {
    let mut random = [0; 16];
    getrandom::fill(&mut random).map_err(|_| "random source unavailable")?;
    let path = Path::new(dir).join(format!("kurumi-{:032x}", u128::from_be_bytes(random)));
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .map_err(|_| "cannot create temporary file")?;
    Ok(Value::Text(path.to_string_lossy().into_owned()))
}

fn evaluate(kind: i64, left: &str, right: &str, a: i64, b: i64) -> Result<Value, &'static str> {
    match kind {
        0 => {
            if left.len() > 65536 {
                return Err("regex pattern exceeds 64 KiB");
            }
            let re = regex::RegexBuilder::new(left)
                .size_limit(4 * 1024 * 1024)
                .dfa_size_limit(1024 * 1024)
                .build()
                .map_err(|_| "invalid or oversized regex")?;
            Ok(Value::Scalar(i64::from(re.is_match(right))))
        }
        1 => OffsetDateTime::parse(left, &Rfc3339)
            .map(|v| Value::Scalar(v.unix_timestamp()))
            .map_err(|_| "invalid RFC 3339 timestamp"),
        2 => {
            if !(-1439..=1439).contains(&b) {
                return Err("UTC offset outside +/-23:59");
            }
            let offset =
                UtcOffset::from_whole_seconds((b * 60) as i32).map_err(|_| "invalid UTC offset")?;
            OffsetDateTime::from_unix_timestamp(a)
                .ok()
                .and_then(|v| v.checked_to_offset(offset))
                .and_then(|v| v.format(&Rfc3339).ok())
                .map(Value::Text)
                .ok_or("timestamp outside RFC 3339 range")
        }
        3..=5 => {
            let meta = fs::symlink_metadata(left).map_err(|_| "cannot read file metadata")?;
            Ok(Value::Scalar(match kind {
                3 => i64::try_from(meta.len()).map_err(|_| "file too large")?,
                4 => meta.mtime(),
                _ => i64::from(meta.is_symlink()),
            }))
        }
        6 => temporary(left),
        _ => Err("unknown standard operation"),
    }
}

// Result<T, IoError> has two scalar words and one reference slot. Only the
// formatting operation receives integer arguments in place of string headers.
#[unsafe(no_mangle)]
unsafe extern "C" fn kr_standard_v1(
    ctx: *mut RuntimeContext,
    frame: *mut Frame,
    index: usize,
    scalar: *mut i64,
    kind: i64,
    a: usize,
    b: usize,
) -> i32 {
    let read = |ptr: usize| {
        if ptr == 0 || kind == 2 {
            Ok("")
        } else {
            std::str::from_utf8(unsafe { bytes(ptr as *const u8) })
        }
    };
    let (Ok(left), Ok(right)) = (read(a), read(b)) else {
        return INVALID;
    };
    match evaluate(kind, left, right, a as i64, b as i64) {
        Ok(Value::Scalar(v)) => {
            unsafe { scalar.add(1).write(v) };
            0
        }
        Ok(Value::Text(s)) => unsafe { write_bytes(ctx, frame, index, s.as_bytes()) },
        Err(message) => unsafe {
            scalar.write(1);
            scalar.add(1).write(if kind >= 3 { 1 } else { 4 });
            write_bytes(ctx, frame, index, message.as_bytes())
        },
    }
}
