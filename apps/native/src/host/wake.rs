//! Lets the audio and MIDI threads wake a sleeping UI without ever waiting for it.
//!
//! `egui::Context::request_repaint` takes a lock, so real-time threads may not call it. They call
//! [`Waker::wake`], which only sets a flag and unparks a helper thread that asks on their behalf.

use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread::{self, JoinHandle, Thread},
    time::Duration,
};

#[derive(Default)]
struct Flags {
    wanted: AtomicBool,
    quit: AtomicBool,
}

/// Cheap to clone; safe to call from the audio thread.
#[derive(Clone)]
pub struct Waker {
    flags: Arc<Flags>,
    helper: Thread,
}

impl Waker {
    pub fn wake(&self) {
        if !self.flags.wanted.swap(true, Ordering::AcqRel) {
            self.helper.unpark();
        }
    }
}

/// Owns the helper thread; dropping it ends the thread.
pub struct WakeThread {
    waker: Waker,
    handle: Option<JoinHandle<()>>,
}

impl WakeThread {
    /// `repaint` runs on the helper thread, at most every few milliseconds.
    pub fn start(repaint: impl Fn() + Send + 'static) -> Self {
        let flags = Arc::new(Flags::default());
        let shared = flags.clone();
        let handle = thread::Builder::new()
            .name("ui-waker".into())
            .spawn(move || {
                while !shared.quit.load(Ordering::Acquire) {
                    if shared.wanted.swap(false, Ordering::AcqRel) {
                        repaint();
                        // One request per frame is plenty.
                        thread::sleep(Duration::from_millis(12));
                    } else {
                        thread::park();
                    }
                }
            })
            .expect("start the UI waker thread");
        Self {
            waker: Waker {
                flags,
                helper: handle.thread().clone(),
            },
            handle: Some(handle),
        }
    }

    pub fn waker(&self) -> Waker {
        self.waker.clone()
    }
}

impl Drop for WakeThread {
    fn drop(&mut self) {
        self.waker.flags.quit.store(true, Ordering::Release);
        self.waker.helper.unpark();
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn wakes_promptly_and_merges_bursts() {
        let count = Arc::new(AtomicUsize::new(0));
        let seen = count.clone();
        let thread = WakeThread::start(move || {
            seen.fetch_add(1, Ordering::SeqCst);
        });
        let waker = thread.waker();
        (0..1000).for_each(|_| waker.wake());
        thread::sleep(Duration::from_millis(100));
        let after_burst = count.load(Ordering::SeqCst);
        assert!(
            (1..20).contains(&after_burst),
            "{after_burst} repaints for one burst"
        );
        waker.wake();
        thread::sleep(Duration::from_millis(100));
        assert!(
            count.load(Ordering::SeqCst) > after_burst,
            "a later wake must not be lost"
        );
    }
}
