//! Recorded instruments: unpacking them in a worker, and handing them to the engine piece by piece.
//!
//! A pack is far too big to decode on the browser's audio thread, or even to copy there in one go.
//! So a worker with an instance of its own opens the pack and decodes one recording at a time, and
//! the engine's instance takes the samples in small pieces between two blocks:
//!
//! ```text
//! worker: rh_pack_room, rh_pack_open  --header-->   engine: rh_samples_begin
//!         rh_pack_decode(0), (1), ... --pieces-->           rh_samples_add, again and again
//!         rh_free, rh_pack_close                            rh_samples_finish
//! ```
//!
//! Where nothing else waits, as when exporting, `rh_pack_install` does it all in one instance.
//!
//! Functions that return a code follow the rules in the crate's documentation.

use crate::io::{reply, text, with_input, FAILED, OK};
use rh_dsp::samples::{self, Delivery, Pack};
use std::cell::RefCell;

thread_local! {
    /// Bytes of a pack on their way in. Not the common input buffer, so that opening the pack
    /// need not copy them.
    static ROOM: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static PACK: RefCell<Option<Pack<Vec<u8>>>> = const { RefCell::new(None) };
    static SAMPLES: RefCell<Vec<i16>> = const { RefCell::new(Vec::new()) };
    static DELIVERY: RefCell<Option<Delivery>> = const { RefCell::new(None) };
}

const NO_PACK: &str = "no pack is open";
const NO_DELIVERY: &str = "no instrument is on its way";

// ------------------------------------------------------------------------------------- in a worker

/// Make room for a pack of `len` bytes and return where to write it.
#[no_mangle]
pub extern "C" fn rh_pack_room(len: usize) -> *mut u8 {
    PACK.take();
    ROOM.with_borrow_mut(|room| {
        *room = vec![0; len];
        room.as_mut_ptr()
    })
}

/// Open the pack written to [`rh_pack_room`]. Output: its header, for [`rh_samples_begin`].
#[no_mangle]
pub extern "C" fn rh_pack_open() -> i32 {
    reply(|out| {
        let pack = Pack::open(ROOM.take())?;
        out.extend_from_slice(pack.header_json());
        PACK.set(Some(pack));
        Ok(())
    })
}

/// How many recordings the open pack has.
#[no_mangle]
pub extern "C" fn rh_pack_recordings() -> usize {
    PACK.with_borrow(|pack| pack.as_ref().map_or(0, Pack::zones))
}

/// Decode one recording into [`rh_pack_samples`]. The output buffer holds the reason if it fails.
#[no_mangle]
pub extern "C" fn rh_pack_decode(index: usize) -> i32 {
    reply(|_| {
        PACK.with_borrow(|pack| {
            let pack = pack.as_ref().filter(|p| index < p.zones()).ok_or(NO_PACK)?;
            SAMPLES.with_borrow_mut(|samples| pack.decode(index, samples))
        })
    })
}

/// Address of the decoded samples, 16-bit little-endian.
#[no_mangle]
pub extern "C" fn rh_pack_samples() -> *const i16 {
    SAMPLES.with_borrow(|samples| samples.as_ptr())
}
/// Their length in bytes.
#[no_mangle]
pub extern "C" fn rh_pack_samples_len() -> usize {
    SAMPLES.with_borrow(|samples| samples.len() * 2)
}

/// Decode the whole pack and make the instrument available in this same instance. Closes the pack.
#[no_mangle]
pub extern "C" fn rh_pack_install() -> i32 {
    reply(|_| {
        let pack = PACK.take().ok_or(NO_PACK)?;
        samples::install(pack.read()?);
        Ok(())
    })
}

/// Forget the open pack.
#[no_mangle]
pub extern "C" fn rh_pack_close() {
    PACK.take();
    SAMPLES.take();
}

// ------------------------------------------------------------------------------------ in the engine

/// Work out what every sampled voice shares. Takes some milliseconds: call it before there is sound.
#[no_mangle]
pub extern "C" fn rh_samples_prepare() {
    rh_dsp::voices::sampled::prepare();
}

/// Input: the header of a pack. An unfinished instrument before it is dropped.
#[no_mangle]
pub extern "C" fn rh_samples_begin(len: usize) -> i32 {
    reply(|_| {
        DELIVERY.set(Some(with_input(len, Delivery::new)?));
        Ok(())
    })
}

/// Input: the next samples, recording after recording, in pieces of any even length.
#[no_mangle]
pub extern "C" fn rh_samples_add(len: usize) -> i32 {
    let result = DELIVERY.with_borrow_mut(|delivery| match delivery {
        Some(delivery) => with_input(len, |piece| delivery.add(piece)),
        None => Err(NO_DELIVERY.into()),
    });
    // Between two blocks of sound, so do not even touch the output buffer when all is well.
    match result {
        Ok(()) => OK,
        Err(reason) => {
            reply(|_| Err(reason));
            FAILED
        }
    }
}

/// Everything has arrived: sounds built from now on can use the instrument.
#[no_mangle]
pub extern "C" fn rh_samples_finish() -> i32 {
    reply(|_| {
        let delivery = DELIVERY.take().ok_or(NO_DELIVERY)?;
        samples::install(delivery.finish()?);
        Ok(())
    })
}

/// Input: the id of an instrument to forget. Sounds that use it keep it until they are replaced.
#[no_mangle]
pub extern "C" fn rh_samples_uninstall(len: usize) -> i32 {
    reply(|_| {
        with_input(len, |id| {
            samples::uninstall(std::str::from_utf8(id).map_err(text)?);
            Ok(())
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::{rh_alloc, rh_out_len, rh_out_ptr};

    /// Two short made-up notes; `rh-pack` wrote it.
    const TINY: &[u8] = include_bytes!("../../rh-dsp/tests/data/tiny.rhpack");

    fn give(at: *mut u8, bytes: &[u8]) -> usize {
        // SAFETY: the function that returned the address made room for this many bytes.
        unsafe { std::slice::from_raw_parts_mut(at, bytes.len()) }.copy_from_slice(bytes);
        bytes.len()
    }
    fn output() -> Vec<u8> {
        // SAFETY: the two describe the output buffer.
        unsafe { std::slice::from_raw_parts(rh_out_ptr(), rh_out_len()) }.to_vec()
    }

    #[test]
    fn an_instrument_travels_from_a_worker_to_the_engine() {
        give(rh_pack_room(TINY.len()), TINY);
        assert_eq!(rh_pack_open(), OK);
        let header = output();
        assert_eq!(rh_samples_begin(give(rh_alloc(header.len()), &header)), OK);
        for i in 0..rh_pack_recordings() {
            assert_eq!(rh_pack_decode(i), OK);
            // SAFETY: the two describe the decoded samples.
            let samples = unsafe {
                std::slice::from_raw_parts(rh_pack_samples().cast::<u8>(), rh_pack_samples_len())
            };
            for piece in samples.chunks(5_000) {
                assert_eq!(rh_samples_add(give(rh_alloc(piece.len()), piece)), OK);
            }
        }
        rh_pack_close();
        assert_eq!(rh_samples_finish(), OK);
        let id = samples::read_pack(TINY).unwrap().info.id;
        assert!(samples::installed(&id).is_some());
        assert_eq!(
            rh_samples_uninstall(give(rh_alloc(id.len()), id.as_bytes())),
            OK
        );
        assert!(samples::installed(&id).is_none());
        // Or all at once.
        give(rh_pack_room(TINY.len()), TINY);
        assert_eq!((rh_pack_open(), rh_pack_install()), (OK, OK));
        assert!(samples::installed(&id).is_some());
    }

    #[test]
    fn doing_things_in_the_wrong_order_is_reported() {
        rh_pack_close();
        assert_eq!(rh_pack_open(), FAILED);
        assert_eq!(rh_pack_decode(0), FAILED);
        assert_eq!(rh_pack_install(), FAILED);
        assert_eq!(rh_samples_add(give(rh_alloc(2), &[0, 0])), FAILED);
        assert!(rh_out_len() > 0);
        assert_eq!(rh_samples_finish(), FAILED);
    }
}
