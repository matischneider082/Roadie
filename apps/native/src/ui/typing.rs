//! Typing: the system's clipboard and web browser, and the room a touch keyboard takes.
//!
//! On Windows, egui is built without the parts that reach the clipboard and the browser, so that neither needs
//! another library. [`Typing::before`] and [`Typing::after`] go around every frame and stand in for them. In
//! between, everything works as egui describes it: [`Context::copy_text`], [`Context::open_url`], Ctrl+C, X and
//! V. On macOS and Linux egui does all of this itself.

use eframe::egui::{Context, Event, Key, OutputCommand};

pub use crate::host::system::shortcut;
pub use system::clipboard_text;

/// Remembers what egui-winit does not pass on.
#[derive(Default)]
pub struct Typing {
    /// Keys whose way down was seen. Ctrl+V goes missing while egui's own clipboard is empty, and then
    /// only the way up arrives.
    down: Vec<Key>,
    /// Height of the touch keyboard over the window, and when to look again.
    covered: f32,
    look_again: f64,
    pane: system::Pane,
}

impl Typing {
    /// Give a text field that is pasted into the text the system has, and tell everybody else about Ctrl+V.
    pub fn before(&mut self, ctx: &Context) {
        if !system::STANDS_IN {
            return;
        }
        // A button that was reached with Tab has the focus as well, but nothing is typed into it.
        let writing = ctx.text_edit_focused();
        ctx.input_mut(|input| {
            let mut missed = None;
            for event in &mut input.events {
                match event {
                    Event::Paste(text) => {
                        if let Some(real) = clipboard_text() {
                            *text = real;
                        }
                    }
                    Event::Key {
                        key: key @ (Key::V | Key::Insert),
                        pressed,
                        ..
                    } => {
                        if *pressed {
                            self.down.push(*key);
                        } else if self.down.contains(key) {
                            self.down.retain(|k| k != key);
                        } else {
                            missed = Some(*key);
                        }
                    }
                    _ => {}
                }
            }
            let pasted = |e: &Event| matches!(e, Event::Paste(_));
            if input.events.iter().any(pasted) {
                return;
            }
            let text = match missed {
                Some(_) if writing => clipboard_text(),
                // For blocks in Arrange, which Roadie itself remembers, whatever the system has. Insert may have been
                // pressed to copy.
                Some(Key::V) => Some(clipboard_text().unwrap_or_default()),
                _ => None,
            };
            input.events.extend(text.map(Event::Paste));
        });
        self.look_for_keyboard(ctx, ctx.egui_wants_keyboard_input());
    }

    /// Carry out what the frame asked for.
    pub fn after(&mut self, ctx: &Context) {
        ctx.output_mut(|output| {
            output.commands.retain(|command| match command {
                // Nothing but a web page is ever opened, whoever wrote the address.
                OutputCommand::OpenUrl(page) if !page.url.starts_with("https://") => false,
                _ if !system::STANDS_IN => true,
                OutputCommand::CopyText(text) => {
                    system::copy(text);
                    false
                }
                OutputCommand::OpenUrl(page) => {
                    system::open_page(&page.url);
                    false
                }
                _ => true,
            });
        });
    }

    /// How much of the window's lower end is behind the touch keyboard, in logical pixels.
    pub fn covered(&self) -> f32 {
        self.covered
    }

    fn look_for_keyboard(&mut self, ctx: &Context, typing: bool) {
        const PAUSE: f64 = 0.2;
        let (now, window) = ctx.input(|i| (i.time, i.viewport().inner_rect));
        if !typing {
            (self.covered, self.look_again) = (0.0, 0.0);
            return;
        }
        if now < self.look_again {
            return;
        }
        self.look_again = now + PAUSE;
        ctx.request_repaint_after_secs(PAUSE as f32 + 0.01);
        let bottom = window.map(|w| w.bottom() * ctx.pixels_per_point());
        let top = bottom.and_then(|_| self.pane.top());
        self.covered = match (bottom, top) {
            (Some(bottom), Some(top)) => ((bottom - top) / ctx.pixels_per_point())
                .clamp(0.0, ctx.content_rect().height() * 0.7),
            _ => 0.0,
        };
    }
}

/// macOS and Linux. egui reaches the clipboard for its text fields; this is for a button that pastes.
#[cfg(all(not(test), not(windows)))]
mod system {
    pub const STANDS_IN: bool = false;

    /// The text on the clipboard, if it holds any.
    pub fn clipboard_text() -> Option<String> {
        let text = arboard::Clipboard::new().ok()?.get_text().ok()?;
        Some(text).filter(|t| !t.is_empty())
    }
    pub fn copy(_: &str) {}
    pub fn open_page(_: &str) {}

    #[derive(Default)]
    pub struct Pane;
    impl Pane {
        pub fn top(&mut self) -> Option<f32> {
            None
        }
    }
}

/// Windows. Tests must not touch the clipboard of whoever sits at the computer.
#[cfg(all(not(test), windows))]
mod system {
    use std::ffi::c_void;
    use windows::{
        core::{w, HSTRING},
        Win32::{
            Foundation::RECT,
            System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
            UI::{
                Shell::{FrameworkInputPane, IFrameworkInputPane, ShellExecuteW},
                WindowsAndMessaging::SW_SHOWNORMAL,
            },
        },
    };

    pub const STANDS_IN: bool = true;

    #[link(name = "user32", kind = "raw-dylib")]
    unsafe extern "system" {
        fn GetActiveWindow() -> *mut c_void;
        fn OpenClipboard(owner: *mut c_void) -> i32;
        fn CloseClipboard() -> i32;
        fn EmptyClipboard() -> i32;
        fn GetClipboardData(format: u32) -> *mut c_void;
        fn SetClipboardData(format: u32, memory: *mut c_void) -> *mut c_void;
    }
    #[link(name = "kernel32", kind = "raw-dylib")]
    unsafe extern "system" {
        fn GlobalAlloc(flags: u32, bytes: usize) -> *mut c_void;
        fn GlobalFree(memory: *mut c_void) -> *mut c_void;
        fn GlobalLock(memory: *mut c_void) -> *mut c_void;
        fn GlobalUnlock(memory: *mut c_void) -> i32;
        fn GlobalSize(memory: *mut c_void) -> usize;
    }
    const UNICODE_TEXT: u32 = 13;
    const MOVEABLE: u32 = 2;

    /// Open until it goes out of scope.
    struct Clipboard;

    impl Clipboard {
        fn open() -> Option<Self> {
            // Another program may have it open for a moment.
            for _ in 0..8 {
                // SAFETY: plain calls; the owner is a window of this thread or null.
                if unsafe { OpenClipboard(GetActiveWindow()) } != 0 {
                    return Some(Self);
                }
                std::thread::sleep(std::time::Duration::from_millis(8));
            }
            None
        }
    }

    impl Drop for Clipboard {
        fn drop(&mut self) {
            // SAFETY: `open` opened it.
            unsafe { CloseClipboard() };
        }
    }

    /// The text on the clipboard, if it holds any.
    pub fn clipboard_text() -> Option<String> {
        let _open = Clipboard::open()?;
        // SAFETY: the memory belongs to the clipboard and stays valid while it is open. It is only read,
        // no further than its size, and unlocked again.
        let text = unsafe {
            let memory = GetClipboardData(UNICODE_TEXT);
            if memory.is_null() {
                return None;
            }
            let start = GlobalLock(memory).cast::<u16>();
            if start.is_null() {
                return None;
            }
            let units = std::slice::from_raw_parts(start, GlobalSize(memory) / 2);
            let end = units.iter().position(|u| *u == 0).unwrap_or(units.len());
            let text = String::from_utf16_lossy(&units[..end]);
            GlobalUnlock(memory);
            text
        };
        Some(text.replace("\r\n", "\n")).filter(|t| !t.is_empty())
    }

    pub fn copy(text: &str) {
        let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
        let Some(_open) = Clipboard::open() else {
            return;
        };
        // SAFETY: the new memory is exactly as large as what is copied into it. Windows owns it once
        // `SetClipboardData` succeeds; otherwise it is freed here.
        unsafe {
            let memory = GlobalAlloc(MOVEABLE, units.len() * 2);
            if memory.is_null() {
                return;
            }
            let start = GlobalLock(memory).cast::<u16>();
            if !start.is_null() {
                start.copy_from_nonoverlapping(units.as_ptr(), units.len());
                GlobalUnlock(memory);
                EmptyClipboard();
                if !SetClipboardData(UNICODE_TEXT, memory).is_null() {
                    return;
                }
            }
            GlobalFree(memory);
        }
    }

    /// Show a page in the player's browser.
    pub fn open_page(address: &str) {
        // SAFETY: the texts outlive the call.
        unsafe {
            let address = HSTRING::from(address);
            ShellExecuteW(None, w!("open"), &address, None, None, SW_SHOWNORMAL);
        }
    }

    /// Windows' word for the touch keyboard and the handwriting panel.
    #[derive(Default)]
    pub struct Pane {
        pane: Option<IFrameworkInputPane>,
        tried: bool,
    }

    impl Pane {
        /// Its upper edge on the screen in physical pixels, while it is there.
        pub fn top(&mut self) -> Option<f32> {
            if !self.tried {
                self.tried = true;
                // SAFETY: a plain call; the window's event loop has prepared COM on this thread.
                self.pane =
                    unsafe { CoCreateInstance(&FrameworkInputPane, None, CLSCTX_INPROC_SERVER) }
                        .ok();
            }
            // SAFETY: a plain call on a valid object.
            let place: RECT = unsafe { self.pane.as_ref()?.Location() }.ok()?;
            (place.bottom > place.top).then_some(place.top as f32)
        }
    }
}

#[cfg(test)]
mod system {
    use std::cell::RefCell;

    pub const STANDS_IN: bool = true;

    thread_local! {
        pub static CLIPBOARD: RefCell<String> = RefCell::default();
        pub static PAGES: RefCell<Vec<String>> = RefCell::default();
    }

    pub fn clipboard_text() -> Option<String> {
        CLIPBOARD.with_borrow(|t| (!t.is_empty()).then(|| t.clone()))
    }
    pub fn copy(text: &str) {
        CLIPBOARD.with_borrow_mut(|t| *t = text.into());
    }
    pub fn open_page(address: &str) {
        PAGES.with_borrow_mut(|p| p.push(address.into()));
    }

    #[derive(Default)]
    pub struct Pane;
    impl Pane {
        pub fn top(&mut self) -> Option<f32> {
            None
        }
    }
}

/// The pretend clipboard and browser, for tests of what the buttons do.
#[cfg(test)]
pub mod pretend {
    use super::system;

    pub fn put(text: &str) {
        system::copy(text);
    }
    pub fn copied() -> String {
        system::clipboard_text().unwrap_or_default()
    }
    pub fn pages() -> Vec<String> {
        system::PAGES.with_borrow(Clone::clone)
    }
}
