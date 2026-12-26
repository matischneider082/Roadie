//! The audio engine, called from inside an AudioWorklet.
//!
//! The browser gives the worklet a single thread, so [`rh_engine_commands`] has to parse and
//! prepare on the audio thread, between two blocks. Everything a player does while performing
//! (touch, MIDI, processing, events, status) avoids that and does not allocate.

use crate::io::{json_input, reply, reserve_output, text, with_input, BAD_HANDLE, FAILED};
use crate::status::{encode, StatusBlock, STATUS_LEN};
use crate::Slab;
use rh_engine::{Engine, Preparer};
use rh_model::EngineCmd;
use std::cell::RefCell;

/// Longest block one [`rh_engine_process`] call renders.
const MAX_FRAMES: usize = 1024;
/// Memory claimed up front, so that loading a song rarely has to grow it while audio runs.
#[cfg(target_arch = "wasm32")]
const HEADROOM_BYTES: usize = 32 << 20;
/// Enough for a few hundred events, the most a player produces between two polls.
const EVENT_BYTES: usize = 64 << 10;

struct EngineHost {
    engine: Engine,
    preparer: Preparer,
    left: Box<[f32]>,
    right: Box<[f32]>,
    status: Box<StatusBlock>,
}

impl EngineHost {
    fn run(&mut self, cmd: EngineCmd) {
        // What the engine hands back is freed right here: there is no other thread to do it.
        drop(self.engine.apply(self.preparer.prepare(cmd)));
    }
}

thread_local! {
    static ENGINES: RefCell<Slab<EngineHost>> = const { RefCell::new(Slab::new()) };
}

fn with_engine<R>(handle: u32, f: impl FnOnce(&mut EngineHost) -> R) -> Option<R> {
    ENGINES.with_borrow_mut(|engines| engines.get(handle).map(f))
}

/// Returns a handle.
#[no_mangle]
pub extern "C" fn rh_engine_new(sample_rate: f32) -> u32 {
    #[cfg(target_arch = "wasm32")]
    drop(std::hint::black_box(Vec::<u8>::with_capacity(
        HEADROOM_BYTES,
    )));
    reserve_output(EVENT_BYTES);
    let host = EngineHost {
        engine: Engine::new(sample_rate),
        preparer: Preparer::new(sample_rate),
        left: vec![0.0; MAX_FRAMES].into(),
        right: vec![0.0; MAX_FRAMES].into(),
        status: Box::new([0.0; STATUS_LEN]),
    };
    ENGINES.with_borrow_mut(|engines| engines.insert(host))
}

#[no_mangle]
pub extern "C" fn rh_engine_free(handle: u32) {
    ENGINES.with_borrow_mut(|engines| engines.remove(handle));
}

/// Input: a JSON array of `EngineCmd`. All or none are applied.
#[no_mangle]
pub extern "C" fn rh_engine_commands(handle: u32, len: usize) -> i32 {
    reply(|_| {
        let commands: Vec<EngineCmd> = json_input(len)?;
        with_engine(handle, |host| {
            commands.into_iter().for_each(|cmd| host.run(cmd))
        })
        .ok_or(BAD_HANDLE)?;
        Ok(())
    })
}

/// How late the player hears the engine, for whatever they do from now on: seconds between the next frame
/// to be made and the one they were hearing. It decides where notes are recorded, never what sounds. See
/// [`Engine::set_hearing_delay`].
#[no_mangle]
pub extern "C" fn rh_engine_hearing_delay(handle: u32, secs: f64) {
    with_engine(handle, |host| host.engine.set_hearing_delay(secs));
}

/// One MIDI channel message. `data2` is ignored for the kinds that have only one data byte.
#[no_mangle]
pub extern "C" fn rh_engine_midi(handle: u32, status: u8, data1: u8, data2: u8) {
    rh_engine_midi_at(handle, status, data1, data2, 0.0);
}

/// One MIDI channel message that arrived `ago_secs` before the next processed frame.
#[no_mangle]
pub extern "C" fn rh_engine_midi_at(handle: u32, status: u8, data1: u8, data2: u8, ago_secs: f64) {
    let bytes = [status, data1, data2];
    let len = if matches!(status & 0xF0, 0xC0 | 0xD0) {
        2
    } else {
        3
    };
    with_engine(handle, |host| host.engine.midi_at(&bytes[..len], ago_secs));
}

/// The MIDI device went away: end its notes.
#[no_mangle]
pub extern "C" fn rh_engine_midi_disconnected(handle: u32) {
    with_engine(handle, |host| host.engine.midi_disconnected());
}

#[no_mangle]
pub extern "C" fn rh_engine_touch_on(handle: u32, id: u32, key: u8, vel: u8, string: u8) {
    with_engine(handle, |host| {
        host.run(EngineCmd::TouchOn {
            id,
            key,
            vel,
            string,
        })
    });
}
#[no_mangle]
pub extern "C" fn rh_engine_touch_bend(handle: u32, id: u32, semis: f32) {
    with_engine(handle, |host| host.run(EngineCmd::TouchBend { id, semis }));
}
#[no_mangle]
pub extern "C" fn rh_engine_touch_off(handle: u32, id: u32) {
    with_engine(handle, |host| host.run(EngineCmd::TouchOff { id }));
}

/// Render up to 1024 frames into [`rh_engine_left`] and [`rh_engine_right`]; returns how many.
#[no_mangle]
pub extern "C" fn rh_engine_process(handle: u32, frames: usize) -> usize {
    let n = frames.min(MAX_FRAMES);
    with_engine(handle, |host| {
        host.engine
            .process(&mut host.left[..n], &mut host.right[..n]);
        n
    })
    .unwrap_or(0)
}
/// Planar 32-bit float output; the address never changes for the life of the engine.
#[no_mangle]
pub extern "C" fn rh_engine_left(handle: u32) -> *const f32 {
    with_engine(handle, |host| host.left.as_ptr()).unwrap_or(std::ptr::null())
}
#[no_mangle]
pub extern "C" fn rh_engine_right(handle: u32) -> *const f32 {
    with_engine(handle, |host| host.right.as_ptr()).unwrap_or(std::ptr::null())
}

/// Output: everything queued since the last call as a JSON array of `EngineEvent`, or nothing.
#[no_mangle]
pub extern "C" fn rh_engine_events(handle: u32) -> i32 {
    reply(|out| {
        with_engine(handle, |host| {
            while let Some(event) = host.engine.poll_event() {
                out.push(if out.is_empty() { b'[' } else { b',' });
                serde_json::to_writer(&mut *out, &event).map_err(text)?;
            }
            if !out.is_empty() {
                out.push(b']');
            }
            Ok(())
        })
        .unwrap_or(Err(BAD_HANDLE.into()))
    })
}

/// Take a status snapshot, which resets the peak meters, and return the address of its
/// [`StatusBlock`]. The address never changes for the life of the engine.
#[no_mangle]
pub extern "C" fn rh_engine_status(handle: u32) -> *const f64 {
    with_engine(handle, |host| {
        encode(&host.engine.status(), &mut host.status);
        host.status.as_ptr()
    })
    .unwrap_or(std::ptr::null())
}
#[no_mangle]
pub extern "C" fn rh_status_len() -> usize {
    STATUS_LEN
}

/// Tell the engine what share of the render time it uses, 0..=1.
#[no_mangle]
pub extern "C" fn rh_engine_set_load(handle: u32, load: f32) {
    with_engine(handle, |host| host.engine.set_load(load));
}

/// Input: a status block. Output: the same as `EngineStatus` JSON, for tests and debugging.
#[no_mangle]
pub extern "C" fn rh_status_json(len: usize) -> i32 {
    match with_input(len, read_status) {
        Some(status) => reply(|out| serde_json::to_writer(out, &status).map_err(text)),
        None => FAILED,
    }
}

/// Read a little-endian status block out of the input buffer.
pub(crate) fn read_status(bytes: &[u8]) -> Option<rh_model::EngineStatus> {
    if bytes.len() != STATUS_LEN * 8 {
        return None;
    }
    let mut block = [0.0; STATUS_LEN];
    for (value, raw) in block.iter_mut().zip(bytes.as_chunks().0) {
        *value = f64::from_le_bytes(*raw);
    }
    Some(crate::status::decode(&block))
}
