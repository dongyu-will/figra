use std::slice;

use crate::MAX_ABI_REQUEST_BYTES;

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
/// or a packed result pointer from `figra_render_math` / `figra_render_dsl`,
/// and must not be freed more than once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn figra_dealloc(ptr: u32, len: u32) {
    if ptr == 0 || len == 0 {
        return;
    }
    let slice_ptr = std::ptr::slice_from_raw_parts_mut(ptr as usize as *mut u8, len as usize);
    // SAFETY: Caller guarantees `(ptr, len)` came from `figra_alloc` or `pack_bytes` (`into_boxed_slice`).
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

fn pack_bytes(out: String) -> u64 {
    let boxed = out.into_bytes().into_boxed_slice();
    let len = boxed.len() as u32;
    let ptr = if len == 0 {
        0
    } else {
        Box::into_raw(boxed) as *mut u8 as usize as u32
    };
    ((ptr as u64) << 32) | (len as u64)
}

/// # Safety
/// Caller must ensure `[ptr, ptr + len)` points to a valid UTF-8 JSON buffer allocated via `figra_alloc`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn figra_render_math(ptr: u32, len: u32) -> u64 {
    // SAFETY: Forwarded from caller's contract on `(ptr, len)`.
    let out = match unsafe { read_input(ptr, len) } {
        Ok(input) => crate::render_math_json(input),
        Err(msg) => crate::serialize_math_error(&msg),
    };
    pack_bytes(out)
}

/// # Safety
/// Caller must ensure `[ptr, ptr + len)` points to a valid UTF-8 JSON buffer allocated via `figra_alloc`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn figra_render_dsl(ptr: u32, len: u32) -> u64 {
    // SAFETY: Forwarded from caller's contract on `(ptr, len)`.
    let out = match unsafe { read_input(ptr, len) } {
        Ok(input) => crate::render_dsl_json(input),
        Err(msg) => crate::serialize_dsl_error("E_RESOURCE_LIMIT", &msg),
    };
    pack_bytes(out)
}

/// # Safety
/// Caller must ensure `[ptr, ptr + len)` points to a valid UTF-8 JSON buffer allocated via `figra_alloc`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn figra_session_create(ptr: u32, len: u32) -> u64 {
    // SAFETY: Forwarded from caller's contract on `(ptr, len)`.
    let out = match unsafe { read_input(ptr, len) } {
        Ok(input) => crate::session_create_json(input),
        Err(msg) => crate::serialize_session_error("E_RESOURCE_LIMIT", &msg),
    };
    pack_bytes(out)
}

/// # Safety
/// Caller must ensure `[ptr, ptr + len)` points to a valid UTF-8 JSON buffer allocated via `figra_alloc`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn figra_session_action(ptr: u32, len: u32) -> u64 {
    // SAFETY: Forwarded from caller's contract on `(ptr, len)`.
    let out = match unsafe { read_input(ptr, len) } {
        Ok(input) => crate::session_action_json(input),
        Err(msg) => crate::serialize_session_error("E_RESOURCE_LIMIT", &msg),
    };
    pack_bytes(out)
}

#[unsafe(no_mangle)]
pub extern "C" fn figra_session_destroy(handle: u32) -> u32 {
    u32::from(crate::session_destroy(handle))
}
