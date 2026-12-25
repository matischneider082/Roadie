//! The buffers data travels through, and what to do when something panics.

use std::cell::RefCell;

/// Return code: the output buffer holds the result.
pub const OK: i32 = 0;
/// Return code: the output buffer holds a plain-text reason.
pub const FAILED: i32 = 1;

thread_local! {
    static INPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static OUTPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static COMMANDS: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static PANIC: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Call once per instance, before anything else.
#[no_mangle]
pub extern "C" fn rh_init() {
    std::panic::set_hook(Box::new(|info| {
        PANIC.with_borrow_mut(|text| *text = info.to_string());
    }));
}

/// Make room for `len` input bytes and return where to write them.
#[no_mangle]
pub extern "C" fn rh_alloc(len: usize) -> *mut u8 {
    INPUT.with_borrow_mut(|input| {
        if input.len() < len {
            input.resize(len, 0);
        }
        input.as_mut_ptr()
    })
}

/// Give back the memory of all buffers, e.g. after a large export. They grow again when needed.
#[no_mangle]
pub extern "C" fn rh_free() {
    INPUT.take();
    OUTPUT.take();
    COMMANDS.take();
}

#[no_mangle]
pub extern "C" fn rh_out_ptr() -> *const u8 {
    OUTPUT.with_borrow(|b| b.as_ptr())
}
#[no_mangle]
pub extern "C" fn rh_out_len() -> usize {
    OUTPUT.with_borrow(|b| b.len())
}
/// A JSON array of `EngineCmd` left by the last session call; length 0 when there are none.
#[no_mangle]
pub extern "C" fn rh_commands_ptr() -> *const u8 {
    COMMANDS.with_borrow(|b| b.as_ptr())
}
#[no_mangle]
pub extern "C" fn rh_commands_len() -> usize {
    COMMANDS.with_borrow(|b| b.len())
}
/// UTF-8 text of the panic that ended this instance; length 0 while all is well.
#[no_mangle]
pub extern "C" fn rh_panic_ptr() -> *const u8 {
    PANIC.with_borrow(|t| t.as_ptr())
}
#[no_mangle]
pub extern "C" fn rh_panic_len() -> usize {
    PANIC.with_borrow(|t| t.len())
}
/// Panics, so that tests can prove panics are reported and recovered from.
#[no_mangle]
pub extern "C" fn rh_debug_panic() {
    panic!("deliberate panic for testing");
}

/// The first `len` bytes of the input buffer.
pub(crate) fn with_input<R>(len: usize, f: impl FnOnce(&[u8]) -> R) -> R {
    INPUT.with_borrow(|input| f(&input[..len.min(input.len())]))
}

/// The first `len` bytes of the input buffer, parsed as JSON.
pub(crate) fn json_input<T: serde::de::DeserializeOwned>(len: usize) -> Result<T, String> {
    with_input(len, |bytes| serde_json::from_slice(bytes).map_err(text))
}

/// Run `f` with an empty output buffer and turn its result into a return code.
pub(crate) fn reply(f: impl FnOnce(&mut Vec<u8>) -> Result<(), String>) -> i32 {
    OUTPUT.with_borrow_mut(|out| {
        out.clear();
        match f(out) {
            Ok(()) => OK,
            Err(reason) => {
                out.clear();
                out.extend_from_slice(reason.as_bytes());
                FAILED
            }
        }
    })
}

/// Run `f` with an empty command buffer.
pub(crate) fn with_commands<R>(f: impl FnOnce(&mut Vec<u8>) -> R) -> R {
    COMMANDS.with_borrow_mut(|commands| {
        commands.clear();
        f(commands)
    })
}

/// Make later replies up to `bytes` long allocation-free.
pub(crate) fn reserve_output(bytes: usize) {
    OUTPUT.with_borrow_mut(|out| out.reserve(bytes));
}

pub(crate) const BAD_HANDLE: &str = "unknown handle";

pub(crate) fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}
