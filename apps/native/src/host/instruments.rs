//! Loads recorded instruments in the background.
//!
//! The packs are in `assets/instruments`, next to the program or, during development, further up the
//! folder tree. Decoding one takes up to a second, so a thread of its own does it, in the order the
//! interface asks for with [`Instruments::need`]. Whatever became ready is handed out by
//! [`Instruments::take_ready`]; sounds that use it have to be built again then. Until that happens a
//! modelled voice plays. When it will not happen the player has to know, or they judge the instrument by its
//! stand-in: see [`InstrumentState::Failed`] and [`moved_away`].
//!
//! Instruments nobody needs any more stay in memory until all of them together pass [`KEEP_BYTES`].

use rh_dsp::samples::{self, Pack, SampleSet};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError,
    },
    thread::{self, JoinHandle},
};

/// Decoded recordings kept in memory before unused ones are dropped.
const KEEP_BYTES: usize = 400 << 20;
/// Threads that decode one pack together. The rest of the computer is for the sound and the window.
const DECODERS: usize = 4;
const FOLDER: &str = "assets/instruments";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InstrumentState {
    /// There is no pack for it. The modelled voice stays.
    Missing,
    /// Waiting its turn, or being read right now.
    Loading,
    Ready,
    /// The pack is there but damaged; the text says what is wrong, for the log.
    Failed(String),
}

/// Owns the loading thread; dropping it ends the thread after the pack it is at.
pub struct Instruments {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

struct Shared {
    desk: Mutex<Desk>,
    work: Condvar,
    keep_bytes: usize,
}

/// What the interface and the loading thread tell each other.
#[derive(Default)]
struct Desk {
    /// Wanted now, most urgent first.
    needed: Vec<String>,
    queue: VecDeque<String>,
    states: HashMap<String, InstrumentState>,
    /// Loaded ones with their size, least recently needed first.
    loaded: Vec<(String, usize)>,
    ready: Vec<String>,
    quit: bool,
}

impl Shared {
    fn desk(&self) -> MutexGuard<'_, Desk> {
        self.desk.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Instruments {
    /// `changed` is called from the loading thread whenever a state changes; let it wake the UI.
    pub fn start(changed: impl Fn() + Send + 'static) -> Self {
        Self::from_folder(folder(), KEEP_BYTES, changed)
    }

    /// Without recordings, unless a test has said which ones there are, see [`pretend`].
    #[cfg(test)]
    pub(crate) fn modelled_only() -> Self {
        Self::from_folder(pretend::FOLDER.take(), KEEP_BYTES, || {})
    }

    fn from_folder(
        folder: Option<PathBuf>,
        keep_bytes: usize,
        changed: impl Fn() + Send + 'static,
    ) -> Self {
        let shared = Arc::new(Shared {
            desk: Mutex::default(),
            work: Condvar::new(),
            keep_bytes,
        });
        let theirs = shared.clone();
        let thread = thread::Builder::new()
            .name("instruments".into())
            .spawn(move || load_all(&theirs, folder.as_deref(), &changed));
        Self {
            shared,
            // Without the thread there are only modelled voices, which is no reason to stop.
            thread: thread.ok(),
        }
    }

    /// Say which instruments are needed, most urgent first: those that sound, then any that are
    /// likely to come next. Replaces what was asked for before. Cheap when nothing changed.
    pub fn need<S: AsRef<str>>(&self, ids: impl IntoIterator<Item = S>) {
        let ids: Vec<String> = ids.into_iter().map(|id| id.as_ref().to_owned()).collect();
        let mut desk = self.shared.desk();
        if desk.needed == ids {
            return;
        }
        desk.ask_for(ids);
        self.shared.work.notify_one();
    }

    /// `None` for an instrument nobody asked for yet.
    pub fn state(&self, id: &str) -> Option<InstrumentState> {
        self.shared.desk().states.get(id).cloned()
    }

    /// The instruments that became ready since the last call. Sounds that use them have to be built
    /// again to have the recordings.
    pub fn take_ready(&self) -> Vec<String> {
        std::mem::take(&mut self.shared.desk().ready)
    }

    /// The needed instrument that is being loaded, for showing that something is happening.
    pub fn loading(&self) -> Option<String> {
        let desk = self.shared.desk();
        let loading = |id: &&String| desk.states.get(*id) == Some(&InstrumentState::Loading);
        desk.needed.iter().find(loading).cloned()
    }
}

impl Drop for Instruments {
    fn drop(&mut self) {
        self.shared.desk().quit = true;
        self.shared.work.notify_one();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Desk {
    fn ask_for(&mut self, ids: Vec<String>) {
        // What nobody waits for any more has not been loaded, and can be asked for again.
        for id in self.queue.drain(..) {
            self.states.remove(&id);
        }
        for id in &ids {
            let failed = matches!(self.states.get(id), Some(InstrumentState::Failed(_)));
            // Another program may have been at the file. Whoever comes back to the sound has it tried again.
            let again = failed && !self.needed.contains(id);
            if self.states.contains_key(id) && !again {
                // Used again, so among the last to be dropped.
                if let Some(at) = self.loaded.iter().position(|(loaded, _)| loaded == id) {
                    let entry = self.loaded.remove(at);
                    self.loaded.push(entry);
                }
                continue;
            }
            self.states.insert(id.clone(), InstrumentState::Loading);
            self.queue.push_back(id.clone());
        }
        self.needed = ids;
    }

    fn finish(&mut self, id: &str, result: Result<usize, InstrumentState>) {
        let state = match result {
            Ok(bytes) => {
                self.loaded.push((id.to_owned(), bytes));
                self.ready.push(id.to_owned());
                InstrumentState::Ready
            }
            Err(state) => state,
        };
        self.states.insert(id.to_owned(), state);
    }

    /// Take instruments nobody needs off the list until the rest fits, and return them.
    fn surplus(&mut self, keep_bytes: usize) -> Vec<String> {
        let needed: HashSet<&String> = self.needed.iter().collect();
        let mut total: usize = self.loaded.iter().map(|(_, bytes)| bytes).sum();
        let mut dropped = vec![];
        self.loaded.retain(|(id, bytes)| {
            let drop_it = total > keep_bytes && !needed.contains(id);
            if drop_it {
                total -= bytes;
                dropped.push(id.clone());
            }
            !drop_it
        });
        for id in &dropped {
            self.states.remove(id);
            self.ready.retain(|ready| ready != id);
        }
        dropped
    }
}

/// The loading thread.
fn load_all(shared: &Shared, folder: Option<&Path>, changed: &dyn Fn()) {
    let mut desk = shared.desk();
    while !desk.quit {
        let Some(id) = desk.queue.pop_front() else {
            desk = shared
                .work
                .wait(desk)
                .unwrap_or_else(PoisonError::into_inner);
            continue;
        };
        drop(desk);
        let result = load(folder, &id).map(|set| {
            let bytes = set.bytes();
            samples::install(set);
            bytes
        });
        if let Err(InstrumentState::Failed(reason)) = &result {
            eprintln!("Instrument {id}: {reason}");
        }
        desk = shared.desk();
        desk.finish(&id, result);
        for id in desk.surplus(shared.keep_bytes) {
            // Sounds that still ring with it hold on to it; the memory goes when they do.
            samples::uninstall(&id);
        }
        drop(desk);
        changed();
        desk = shared.desk();
    }
}

fn load(folder: Option<&Path>, id: &str) -> Result<SampleSet, InstrumentState> {
    let path = folder
        .filter(|_| is_plain(id))
        .map(|f| f.join(id).with_extension("rhpack"))
        .filter(|p| p.is_file())
        .ok_or(InstrumentState::Missing)?;
    let failed = InstrumentState::Failed;
    let bytes = std::fs::read(path).map_err(|e| failed(e.to_string()))?;
    let set = decode(&bytes).map_err(failed)?;
    if set.info.id != id {
        return Err(InstrumentState::Failed(format!(
            "the file holds {}",
            set.info.id
        )));
    }
    Ok(set)
}

/// Like [`samples::read_pack`], shared among a few threads: the sooner the recordings are there, the
/// fewer notes are played without them.
fn decode(bytes: &[u8]) -> Result<SampleSet, String> {
    let pack = Pack::open(bytes)?;
    let next = AtomicUsize::new(0);
    let helper = || {
        let mut done = vec![];
        loop {
            let i = next.fetch_add(1, Ordering::Relaxed);
            if i >= pack.zones() {
                return Ok(done);
            }
            let mut frames = vec![];
            pack.decode(i, &mut frames)?;
            done.push((i, frames));
        }
    };
    let parts: Vec<Result<Vec<_>, String>> = thread::scope(|scope| {
        let helpers = [(); DECODERS].map(|()| scope.spawn(helper));
        let lost = |_| Err("a helper stopped".into());
        helpers.map(|h| h.join().unwrap_or_else(lost)).into()
    });
    let parts = parts.into_iter().collect::<Result<Vec<_>, _>>()?;
    let mut recordings: Vec<_> = parts.into_iter().flatten().collect();
    recordings.sort_unstable_by_key(|(i, _)| *i);
    pack.assemble(recordings.into_iter().map(|(_, frames)| frames).collect())
}

/// Ids come out of songs, which come from anywhere. They must not name a file somewhere else.
fn is_plain(id: &str) -> bool {
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    !id.is_empty() && id.len() <= 64 && id.chars().all(plain)
}

/// `assets/instruments` next to the program, or in one of the folders above it.
pub fn folder() -> Option<PathBuf> {
    super::system::own_folder(FOLDER)
}

/// Whether the program was moved out of the folder it came in, without its recordings. A program built from the source
/// may have none either, but it has the folder.
pub fn moved_away() -> bool {
    static MOVED: OnceLock<bool> = OnceLock::new();
    *MOVED.get_or_init(|| folder().is_none())
}

/// For the tests of the interface.
#[cfg(test)]
pub(crate) mod pretend {
    use std::{cell::RefCell, path::PathBuf};

    thread_local! {
        /// Where the next [`super::Instruments::modelled_only`] of this thread looks for recordings.
        pub(crate) static FOLDER: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        sync::mpsc,
        time::{Duration, Instant},
    };

    const TINY: &[u8] = include_bytes!("../../../../crates/rh-dsp/tests/data/tiny.rhpack");

    /// A folder with the same small instrument under several names.
    struct Shelf(PathBuf);
    impl Shelf {
        fn new(name: &str, ids: &[&str]) -> Self {
            let folder =
                std::env::temp_dir().join(format!("rh-shelf-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&folder).unwrap();
            for id in ids {
                // Same length, so that nothing else in the header moves.
                assert_eq!(id.len(), 4);
                let from = b"\"id\":\"tiny\"";
                let at = TINY.windows(from.len()).position(|w| w == from).unwrap() + 6;
                let mut pack = TINY.to_vec();
                pack[at..at + 4].copy_from_slice(id.as_bytes());
                std::fs::write(folder.join(id).with_extension("rhpack"), pack).unwrap();
            }
            Self(folder)
        }
    }
    impl Drop for Shelf {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn until(what: &str, done: impl Fn() -> bool) {
        let start = Instant::now();
        while !done() {
            assert!(start.elapsed() < Duration::from_secs(10), "{what}");
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn loads_what_is_there_and_says_so() {
        let shelf = Shelf::new("states", &["aaa1", "aaa2"]);
        std::fs::write(shelf.0.join("aaa3.rhpack"), b"CMPK rubbish").unwrap();
        let (told, hear) = mpsc::channel();
        let it = Instruments::from_folder(Some(shelf.0.clone()), KEEP_BYTES, move || {
            let _ = told.send(());
        });
        assert_eq!(it.state("aaa1"), None);
        it.need(["aaa2", "aaa3", "aaa4", "../aaa1", "aaa1"]);
        for _ in 0..5 {
            hear.recv_timeout(Duration::from_secs(10))
                .expect("a sign of life");
        }
        assert_eq!(it.state("aaa1"), Some(InstrumentState::Ready));
        assert_eq!(it.state("aaa4"), Some(InstrumentState::Missing));
        assert_eq!(it.state("../aaa1"), Some(InstrumentState::Missing));
        assert!(matches!(it.state("aaa3"), Some(InstrumentState::Failed(_))));
        assert_eq!(it.take_ready(), ["aaa2", "aaa1"], "in the order asked for");
        assert!(it.take_ready().is_empty() && it.loading().is_none());
        assert!(samples::installed("aaa1").is_some() && samples::installed("aaa3").is_none());
    }

    #[test]
    fn drops_what_is_not_needed_once_there_is_too_much() {
        let shelf = Shelf::new("memory", &["bbb1", "bbb2", "bbb3"]);
        let one = samples::read_pack(TINY).unwrap().bytes();
        let it = Instruments::from_folder(Some(shelf.0.clone()), 2 * one, || {});
        let ready = |id: &str| it.state(id) == Some(InstrumentState::Ready);
        it.need(["bbb1"]);
        until("the first", || ready("bbb1"));
        it.need(["bbb2"]);
        until("the second", || ready("bbb2"));
        // The first is used again, so the second is the one to go.
        it.need(["bbb1"]);
        it.need(["bbb3"]);
        until("the third", || ready("bbb3"));
        assert!(ready("bbb1") && it.state("bbb2").is_none());
        assert!(samples::installed("bbb2").is_none() && samples::installed("bbb1").is_some());
        // What is needed stays, however much it is.
        it.need(["bbb1", "bbb2", "bbb3"]);
        until("all of them", || {
            ready("bbb1") && ready("bbb2") && ready("bbb3")
        });
    }

    /// It may have been in use by another program at that moment. Whoever comes back to the sound does not have to
    /// start the app again for it.
    #[test]
    fn what_could_not_be_read_is_tried_again_when_it_is_needed_again() {
        let shelf = Shelf::new("again", &["ddd1", "ddd2"]);
        let file = shelf.0.join("ddd1.rhpack");
        let good = std::fs::read(&file).unwrap();
        std::fs::write(&file, b"CMPK rubbish").unwrap();
        let it = Instruments::from_folder(Some(shelf.0.clone()), KEEP_BYTES, || {});
        let failed = || matches!(it.state("ddd1"), Some(InstrumentState::Failed(_)));
        it.need(["ddd1"]);
        until("a verdict", failed);
        std::fs::write(&file, good).unwrap();
        // Somebody looks at another sound beside it.
        it.need(["ddd1", "ddd2"]);
        until("the other one", || {
            it.state("ddd2") == Some(InstrumentState::Ready)
        });
        assert!(failed(), "it was there all the time");
        it.need(["ddd2"]);
        it.need(["ddd2", "ddd1"]);
        until("it as well", || {
            it.state("ddd1") == Some(InstrumentState::Ready)
        });
    }

    #[test]
    fn without_a_folder_everything_is_missing() {
        let it = Instruments::from_folder(None, KEEP_BYTES, || {});
        it.need(["ccc1"]);
        until("an answer", || {
            it.state("ccc1") == Some(InstrumentState::Missing)
        });
    }
}
