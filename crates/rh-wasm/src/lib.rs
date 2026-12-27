//! The shared core for the browser, as plain C functions. No wasm-bindgen: one `.wasm` file with
//! no imports runs both on the page (the [`Session`](rh_session::Session)) and inside an
//! AudioWorklet (the [`Engine`](rh_engine::Engine)), where bindgen's glue does not work.
//!
//! The TypeScript side is `apps/web/src/core/wasm.ts`; nothing else calls these functions.
//!
//! # Passing data
//!
//! **In**: `rh_alloc(len)` makes room in the one input buffer and returns its address. Write the
//! bytes there, then call a function that takes `len`.
//!
//! **Out**: functions that produce data return 0, or 1 on failure. Either way read
//! [`rh_out_ptr`](io::rh_out_ptr) and [`rh_out_len`](io::rh_out_len) next: the data, or a
//! plain-text reason. Session functions may also leave engine commands in a second buffer,
//! [`rh_commands_ptr`](io::rh_commands_ptr). Buffers stay valid until the next call.
//!
//! **Memory growth**: any call may grow the memory, which detaches JavaScript's views of it. Take
//! `memory.buffer` again after every call and before touching an address. Addresses never move.
//!
//! **Handles** are small numbers from 1; 0 is never valid. An unknown handle is reported, not
//! followed.
//!
//! **Panics** end in a WebAssembly trap. The instance must not be used again, except for
//! [`rh_panic_ptr`](io::rh_panic_ptr) and [`rh_panic_len`](io::rh_panic_len), which say what
//! happened. `rh_init` must be called once first to make that work.
//!
//! # Functions
//!
//! * [`io`]: buffers and panics
//! * [`engine`]: audio, live MIDI, touch, events, status
//! * [`session`]: document, own sounds, settings, export, catalog, chord names
//! * [`samples`]: recorded instruments
//! * [`tuner`]: pitch, from the guitar's messages or from sound
//! * [`ai`]: designing sounds with a language model
//!
//! A new module defines its own functions and uses the helpers in [`io`]: `json_input` or
//! `with_input` for what comes in, `reply` for what goes out. The page calls them through
//! `Core.json`, `Core.text` and `Core.data` in `wasm.ts`.

pub mod ai;
pub mod delta;
pub mod engine;
pub mod io;
pub mod play_song;
pub mod samples;
pub mod session;
pub mod status;
pub mod tuner;

/// Values addressed from JavaScript by small numbers.
struct Slab<T>(Vec<Option<T>>);

impl<T> Slab<T> {
    const fn new() -> Self {
        Self(Vec::new())
    }
    fn insert(&mut self, value: T) -> u32 {
        let free = self.0.iter().position(Option::is_none).unwrap_or_else(|| {
            self.0.push(None);
            self.0.len() - 1
        });
        self.0[free] = Some(value);
        free as u32 + 1
    }
    fn get(&mut self, handle: u32) -> Option<&mut T> {
        self.0.get_mut((handle as usize).checked_sub(1)?)?.as_mut()
    }
    fn remove(&mut self, handle: u32) {
        if let Some(slot) = (handle as usize)
            .checked_sub(1)
            .and_then(|i| self.0.get_mut(i))
        {
            *slot = None;
        }
    }
}
