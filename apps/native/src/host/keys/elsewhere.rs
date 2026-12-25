//! The macOS keychain and the Linux Secret Service. When neither can be used, keys stay in memory.

use super::{Key, IN_MEMORY, NO_STORE};
use keyring::{Entry, Error};
use std::{
    sync::{atomic::Ordering, mpsc, Mutex, MutexGuard, PoisonError},
    thread,
    time::Duration,
};
use zeroize::Zeroizing;

/// The system may ask the player to unlock the store first, which takes as long as it takes. The window must
/// not wait for ever, though.
const PATIENCE: Duration = Duration::from_secs(45);

/// Keys that no store would take: group, service and key. Erased when the program ends or the key is deleted.
static MEMORY: Mutex<Vec<(String, String, Key)>> = Mutex::new(Vec::new());

fn memory() -> MutexGuard<'static, Vec<(String, String, Key)>> {
    MEMORY.lock().unwrap_or_else(PoisonError::into_inner)
}

/// True when there was one.
fn forget_here(group: &str, service: &str) -> bool {
    let mut all = memory();
    let before = all.len();
    all.retain(|(g, s, _)| (g.as_str(), s.as_str()) != (group, service));
    all.len() < before
}

fn keep_here(group: &str, service: &str, key: &Key) {
    forget_here(group, service);
    memory().push((group.into(), service.into(), key.clone()));
}

/// Do something with an entry of the system's store, on a thread that may be given up.
fn with_entry<T: Send + 'static>(
    group: &str,
    service: &str,
    work: impl FnOnce(Entry) -> Result<T, Error> + Send + 'static,
) -> Result<T, Error> {
    let (tell, told) = mpsc::channel();
    let (group, service) = (group.to_owned(), service.to_owned());
    let started = thread::Builder::new()
        .name("key store".into())
        .spawn(move || tell.send(Entry::new(&group, &service).and_then(work)));
    let answer = started.ok().and_then(|_| told.recv_timeout(PATIENCE).ok());
    let answer = answer.unwrap_or(Err(Error::NoDefaultStore));
    // A store that says that there is no such key works.
    let there = matches!(answer, Ok(_) | Err(Error::NoEntry));
    NO_STORE.store(!there, Ordering::Release);
    answer
}

pub fn write(group: &str, service: &str, key: &Key) -> Result<(), String> {
    let copy = key.clone();
    match with_entry(group, service, move |e| e.set_password(copy.reveal())) {
        Ok(()) => {
            forget_here(group, service);
        }
        Err(_) => {
            keep_here(group, service, key);
            IN_MEMORY.store(true, Ordering::Release);
        }
    }
    Ok(())
}

pub fn read(group: &str, service: &str) -> Option<Key> {
    let here = |(g, s, _): &&(String, String, Key)| (g.as_str(), s.as_str()) == (group, service);
    if let Some((_, _, key)) = memory().iter().find(here) {
        return Some(key.clone());
    }
    let found = with_entry(group, service, |e| e.get_password().map(Zeroizing::new));
    found.ok().filter(|k| !k.is_empty()).map(Key)
}

/// Fine when there is none, or no store.
pub fn delete(group: &str, service: &str) -> Result<(), String> {
    if forget_here(group, service) {
        return Ok(());
    }
    match with_entry(group, service, |e| e.delete_credential()) {
        Ok(()) | Err(Error::NoEntry | Error::NoDefaultStore) => Ok(()),
        // Its words name the entry at most, never the key.
        Err(e) => Err(format!("The key could not be deleted: {e}.")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_can_be_kept_in_memory() {
        let key = Key::from_pasted("not-a-real-key").unwrap();
        keep_here("Roadie test memory", "one", &key);
        keep_here("Roadie test memory", "one", &key);
        let ours = || {
            let all = memory();
            all.iter()
                .filter(|(g, _, _)| g == "Roadie test memory")
                .count()
        };
        assert_eq!(ours(), 1, "replaced, not added");
        assert_eq!(read("Roadie test memory", "one"), Some(key));
        forget_here("Roadie test memory", "one");
        assert_eq!(ours(), 0);
    }
}
