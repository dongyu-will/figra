use std::slice;
use std::sync::{Mutex, OnceLock};

use serde::Serialize;

use crate::{FigraErrorInfo, FigraResp, MAX_ABI_REQUEST_BYTES, MathResp, SessionResp};

/// Reusable linear-memory scratch buffer for WASM JSON responses.
///
/// Single-active-result lifetime: each packed `(ptr << 32) | len` returned by
/// `figra_render_math`, `figra_render_dsl`, `figra_session_create`, or
/// `figra_session_action` points into this buffer and remains valid until the
/// next call returning a packed result. Calling `figra_dealloc` on the scratch
/// pointer is a safe no-op.
static SCRATCH_BUF: OnceLock<Mutex<Vec<u8>>> = OnceLock::new();

fn scratch_buf() -> &'static Mutex<Vec<u8>> {
    SCRATCH_BUF.get_or_init(|| Mutex::new(Vec::new()))
}

fn is_scratch_ptr(ptr: u32) -> bool {
    let buf = scratch_buf()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    buf.capacity() > 0 && (buf.as_ptr() as usize as u32) == ptr
}

#[unsafe(no_mangle)]
pub extern "C" fn figra_alloc(len: u32) -> u32 {
    if len == 0 || (len as usize) > MAX_ABI_REQUEST_BYTES {
        return 0;
    }
    let buf = vec![0u8; len as usize].into_boxed_slice();
    Box::into_raw(buf) as *mut u8 as usize as u32
}

/// # Safety
/// `ptr` and `len` must match an active allocation returned by `figra_alloc`
/// or a packed result pointer from `figra_render_math` / `figra_render_dsl` /
/// `figra_session_create` / `figra_session_action`, and must not be freed more
/// than once.
///
/// Packed result pointers reference the reusable scratch buffer (single-active-result
/// lifetime) and are safely ignored by `figra_dealloc`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn figra_dealloc(ptr: u32, len: u32) {
    if ptr == 0 || len == 0 || is_scratch_ptr(ptr) {
        return;
    }
    let slice_ptr = std::ptr::slice_from_raw_parts_mut(ptr as usize as *mut u8, len as usize);
    // SAFETY: Caller guarantees `(ptr, len)` came from `figra_alloc` (`into_boxed_slice`).
    unsafe {
        drop(Box::from_raw(slice_ptr));
    }
}

/// # Safety
/// Caller must ensure `[ptr, ptr + len)` is a valid readable slice in linear memory.
unsafe fn read_input(ptr: u32, len: u32) -> Result<&'static str, String> {
    if ptr == 0 || len == 0 {
        return Ok("");
    }
    let byte_len = len as usize;
    if byte_len > MAX_ABI_REQUEST_BYTES {
        return Err(format!(
            "input payload {byte_len} bytes exceeds limit ({MAX_ABI_REQUEST_BYTES})"
        ));
    }
    // SAFETY: Caller guarantees `[ptr, ptr + len)` is valid for reads.
    let bytes = unsafe { slice::from_raw_parts(ptr as usize as *const u8, byte_len) };
    std::str::from_utf8(bytes).map_err(|e| format!("invalid UTF-8 input: {e}"))
}

fn pack_json<T: Serialize>(value: &T, fallback_err: &[u8]) -> u64 {
    let mut buf = scratch_buf()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    buf.clear();
    if serde_json::to_writer(&mut *buf, value).is_err() {
        buf.clear();
        buf.extend_from_slice(fallback_err);
    }
    let len = buf.len() as u32;
    let ptr = if len == 0 {
        0
    } else {
        buf.as_ptr() as usize as u32
    };
    ((ptr as u64) << 32) | (len as u64)
}

/// # Safety
/// Caller must ensure `[ptr, ptr + len)` points to a valid UTF-8 JSON buffer allocated via `figra_alloc`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn figra_render_math(ptr: u32, len: u32) -> u64 {
    // SAFETY: Forwarded from caller's contract on `(ptr, len)`.
    let resp = match unsafe { read_input(ptr, len) } {
        Ok(input) => crate::render_math_resp(input),
        Err(msg) => MathResp {
            ok: false,
            error: Some(msg),
            font_size: 14.0,
            width: 0.0,
            ascent: 0.0,
            descent: 0.0,
            items: Vec::new(),
        },
    };
    pack_json(&resp, br#"{"ok":false,"error":"serialize failed"}"#)
}

/// # Safety
/// Caller must ensure `[ptr, ptr + len)` points to a valid UTF-8 JSON buffer allocated via `figra_alloc`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn figra_render_dsl(ptr: u32, len: u32) -> u64 {
    // SAFETY: Forwarded from caller's contract on `(ptr, len)`.
    let resp = match unsafe { read_input(ptr, len) } {
        Ok(input) => crate::render_dsl_resp(input),
        Err(msg) => FigraResp {
            ok: false,
            errors: vec![FigraErrorInfo {
                line: 1,
                code: "E_RESOURCE_LIMIT".to_owned(),
                message: msg,
                hint: None,
            }],
            width: 0.0,
            height: 0.0,
            background: None,
            plot_clip_rect: None,
            items: Vec::new(),
            math_table: Vec::new(),
            meta: crate::FigraMeta {
                has_3d: false,
                param_count: 0,
                step_count: 0,
            },
        },
    };
    pack_json(
        &resp,
        br#"{"ok":false,"errors":[{"line":1,"message":"serialize failed"}]}"#,
    )
}

/// # Safety
/// Caller must ensure `[ptr, ptr + len)` points to a valid UTF-8 JSON buffer allocated via `figra_alloc`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn figra_session_create(ptr: u32, len: u32) -> u64 {
    // SAFETY: Forwarded from caller's contract on `(ptr, len)`.
    let resp = match unsafe { read_input(ptr, len) } {
        Ok(input) => crate::session_create_resp(input),
        Err(msg) => SessionResp {
            ok: false,
            handle: 0,
            errors: vec![FigraErrorInfo {
                line: 1,
                code: "E_RESOURCE_LIMIT".to_owned(),
                message: msg,
                hint: None,
            }],
            render: None,
            state: None,
            hit: None,
        },
    };
    pack_json(
        &resp,
        br#"{"ok":false,"errors":[{"line":1,"code":"E_SERIALIZE","message":"serialize failed"}]}"#,
    )
}

/// # Safety
/// Caller must ensure `[ptr, ptr + len)` points to a valid UTF-8 JSON buffer allocated via `figra_alloc`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn figra_session_action(ptr: u32, len: u32) -> u64 {
    // SAFETY: Forwarded from caller's contract on `(ptr, len)`.
    let resp = match unsafe { read_input(ptr, len) } {
        Ok(input) => crate::session_action_resp(input),
        Err(msg) => SessionResp {
            ok: false,
            handle: 0,
            errors: vec![FigraErrorInfo {
                line: 1,
                code: "E_RESOURCE_LIMIT".to_owned(),
                message: msg,
                hint: None,
            }],
            render: None,
            state: None,
            hit: None,
        },
    };
    pack_json(
        &resp,
        br#"{"ok":false,"errors":[{"line":1,"code":"E_SERIALIZE","message":"serialize failed"}]}"#,
    )
}

#[unsafe(no_mangle)]
pub extern "C" fn figra_session_destroy(handle: u32) -> u32 {
    u32::from(crate::session_destroy(handle))
}
