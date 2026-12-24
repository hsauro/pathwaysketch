//! The interface used by the web version (WebAssembly, no other packages).
//!
//! Strings are passed as UTF-8 bytes: the page asks for memory with `ps_alloc`,
//! writes the text there, and calls a function with the pointer and length.
//! Each function leaves its answer in a result buffer, read back with
//! `ps_result_ptr` and `ps_result_len`, and returns 0 for success or 1 when the
//! answer is an error message.

use std::cell::RefCell;

thread_local! {
    static RESULT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

fn set(bytes: Vec<u8>) {
    RESULT.with(|r| *r.borrow_mut() = bytes);
}

fn answer(r: Result<Vec<u8>, String>) -> u32 {
    match r {
        Ok(bytes) => {
            set(bytes);
            0
        }
        Err(msg) => {
            set(msg.into_bytes());
            1
        }
    }
}

/// # Safety
/// `ptr` and `len` must describe memory from `ps_alloc` holding UTF-8 text.
unsafe fn text<'a>(ptr: *const u8, len: usize) -> &'a str {
    if len == 0 {
        return "";
    }
    std::str::from_utf8(std::slice::from_raw_parts(ptr, len)).unwrap_or("")
}

#[no_mangle]
pub extern "C" fn ps_alloc(len: usize) -> *mut u8 {
    let mut v = Vec::<u8>::with_capacity(len.max(1));
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p
}

/// # Safety
/// `ptr` must come from `ps_alloc(len)` and not have been freed.
#[no_mangle]
pub unsafe extern "C" fn ps_free(ptr: *mut u8, len: usize) {
    drop(Vec::from_raw_parts(ptr, 0, len.max(1)));
}

#[no_mangle]
pub extern "C" fn ps_result_ptr() -> *const u8 {
    RESULT.with(|r| r.borrow().as_ptr())
}

#[no_mangle]
pub extern "C" fn ps_result_len() -> usize {
    RESULT.with(|r| r.borrow().len())
}

/// # Safety
/// See `text`.
#[no_mangle]
pub unsafe extern "C" fn ps_render(ptr: *const u8, len: usize) -> u32 {
    answer(Ok(crate::api::render_json(text(ptr, len)).into_bytes()))
}

/// # Safety
/// See `text`.
#[no_mangle]
pub unsafe extern "C" fn ps_export(fmt: *const u8, fmt_len: usize, ptr: *const u8, len: usize) -> u32 {
    let fmt = text(fmt, fmt_len);
    if fmt == "pdf" {
        return answer(Err(
            "PDF needs LaTeX, which a web page cannot run. Use SVG, or TikZ document and compile it with pdflatex.".into(),
        ));
    }
    answer(crate::api::export(text(ptr, len), fmt).map(|(bytes, _)| bytes))
}

/// # Safety
/// See `text`.
#[no_mangle]
pub unsafe extern "C" fn ps_import(name: *const u8, name_len: usize, ptr: *const u8, len: usize) -> u32 {
    answer(crate::api::import(text(ptr, len), text(name, name_len)).map(String::into_bytes))
}

#[no_mangle]
pub extern "C" fn ps_examples() -> u32 {
    answer(Ok(crate::api::examples_json().into_bytes()))
}

#[no_mangle]
pub extern "C" fn ps_starter() -> u32 {
    answer(Ok(crate::api::STARTER.as_bytes().to_vec()))
}
