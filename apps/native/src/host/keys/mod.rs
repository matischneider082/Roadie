//! Keys for language-model services, kept by the system.
//!
//! * Windows: Credential Manager, see `windows.rs`.
//! * macOS: the login keychain. Linux: whatever answers as the Secret Service, such as GNOME's keyring or
//!   KWallet. Both through the `keyring` crate, see `elsewhere.rs`.
//!
//! They encrypt the keys for this user. There is one entry per service, called "Roadie/<service>", which can
//! also be seen and deleted in the system's own settings. On a computer without such a store a key is kept in
//! memory until the program ends, and the player is told so. A [`Key`] never shows itself: not in `Debug` output,
//! settings, logs or error messages.

#[cfg(not(windows))]
#[path = "elsewhere.rs"]
mod store;
#[cfg(windows)]
#[path = "windows.rs"]
mod store;

use super::system::{APP, KEEPS_KEYS, NAME};
use std::{
    fmt,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, MutexGuard, PoisonError,
    },
};
use zeroize::Zeroizing;

/// Longer than any real key, and well within what every store accepts.
const LONGEST: usize = 2_000;

/// Windows can lose an entry when two are written at the same moment, so this program does one thing at a
/// time. Another program may still write just then, which is why [`KeyRing::save`] looks afterwards.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
const ATTEMPTS: usize = 4;

/// Set when a key could only be kept in memory, until the player has been told.
static IN_MEMORY: AtomicBool = AtomicBool::new(false);
/// What the player is told then.
const ONLY_IN_MEMORY: &str =
    "This computer has no safe place for keys that Roadie can use. The key works until \
    you close the app, and has to be pasted again next time.";
/// The store did not answer when it was last asked, so keys are only kept in memory.
static NO_STORE: AtomicBool = AtomicBool::new(false);
/// Takes the place of [`KEEPS_KEYS`] then.
const KEPT_FOR_NOW: &str =
    "This computer has no safe place for keys, so this one is kept only until you close the app.";

fn take_turns() -> MutexGuard<'static, ()> {
    ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A key, erased from memory when it is no longer needed.
#[derive(Clone, PartialEq, Eq)]
pub struct Key(Zeroizing<String>);

impl Key {
    /// Take a pasted key: spaces and quotes around it are removed. The error is a sentence for the player.
    pub fn from_pasted(text: &str) -> Result<Self, String> {
        let key = text.trim().trim_matches(['"', '\'', '`']).trim();
        if key.is_empty() {
            return Err("Paste the key first.".into());
        }
        // Keys go into a web request's header, where only plain characters may appear.
        if key.len() > LONGEST || !key.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(
                "That does not look like a key. Copy it again, without anything around it.".into(),
            );
        }
        Ok(Self(Zeroizing::new(key.to_owned())))
    }

    /// The key itself, for a request header and nothing else.
    pub fn reveal(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Key(hidden)")
    }
}

/// Where the keys are. Cheap to clone, and holds none itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyRing {
    /// First part of the entries' names.
    group: String,
}

impl KeyRing {
    /// The one the app uses.
    pub fn standard() -> Self {
        Self::named(APP)
    }

    /// A separate ring, for tests and automated checks.
    pub fn named(group: impl Into<String>) -> Self {
        Self {
            group: group.into(),
        }
    }

    /// Keep a key, replacing the one before. When it could only be kept for now, [`KeyRing::take_notice`] has
    /// something to say about it.
    pub fn save(&self, service: &str, key: &Key) -> Result<(), String> {
        let _turn = take_turns();
        for _ in 0..ATTEMPTS {
            store::write(&self.group, service, key)?;
            if store::read(&self.group, service).as_ref() == Some(key) {
                return Ok(());
            }
        }
        Err(format!("{NAME} did not keep the key. Try again."))
    }

    /// The key kept for a service, if there is one.
    pub fn load(&self, service: &str) -> Option<Key> {
        let _turn = take_turns();
        store::read(&self.group, service)
    }

    pub fn has(&self, service: &str) -> bool {
        self.load(service).is_some()
    }

    /// Delete a key. Fine when there is none.
    pub fn forget(&self, service: &str) -> Result<(), String> {
        let _turn = take_turns();
        for _ in 0..ATTEMPTS {
            store::delete(&self.group, service)?;
            if store::read(&self.group, service).is_none() {
                return Ok(());
            }
        }
        Err(format!("{NAME} did not delete the key. Try again."))
    }

    /// Whether the store answered when it was last asked. Where it did not, nobody knows which keys are in it.
    pub fn answers() -> bool {
        !NO_STORE.load(Ordering::Acquire)
    }

    /// One sentence about where a key is kept on this computer. Right from the first time a key was looked for.
    pub fn says_where() -> &'static str {
        if Self::answers() {
            KEEPS_KEYS
        } else {
            KEPT_FOR_NOW
        }
    }

    /// Something the player should know about where a key was kept. Returned once.
    pub fn take_notice() -> Option<&'static str> {
        IN_MEMORY
            .swap(false, Ordering::AcqRel)
            .then_some(ONLY_IN_MEMORY)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ring of its own that leaves nothing behind.
    struct Throwaway(KeyRing);
    impl Throwaway {
        fn new(name: &str) -> Self {
            Self(KeyRing::named(format!(
                "Roadie test {name} {}",
                std::process::id()
            )))
        }
    }
    impl Drop for Throwaway {
        fn drop(&mut self) {
            let _ = self.0.forget("one");
            let _ = self.0.forget("two");
        }
    }

    #[test]
    fn a_key_is_kept_replaced_and_deleted() {
        let ring = Throwaway::new("keep");
        let ring = &ring.0;
        let key = |text| Key::from_pasted(text).unwrap();
        assert!(!ring.has("one"));
        assert_eq!(ring.forget("one"), Ok(()), "nothing to delete is fine");
        ring.save("one", &key("not-a-real-key-1")).unwrap();
        ring.save("two", &key("not-a-real-key-2")).unwrap();
        ring.save("one", &key("not-a-real-key-3")).unwrap();
        assert_eq!(ring.load("one").unwrap().reveal(), "not-a-real-key-3");
        assert_eq!(ring.load("two").unwrap().reveal(), "not-a-real-key-2");
        ring.forget("one").unwrap();
        assert!(!ring.has("one") && ring.has("two"));
        ring.save("two", &key(&"k".repeat(LONGEST))).unwrap();
        assert_eq!(ring.load("two").unwrap().reveal().len(), LONGEST);
    }

    #[test]
    fn many_at_once_do_not_lose_each_other() {
        std::thread::scope(|scope| {
            for i in 0..8 {
                scope.spawn(move || {
                    let ring = Throwaway::new(&format!("crowd {i}"));
                    let key = Key::from_pasted("not-a-real-key").unwrap();
                    for _ in 0..20 {
                        ring.0.save("one", &key).unwrap();
                        (0..3).for_each(|_| assert!(ring.0.has("one")));
                    }
                });
            }
        });
    }

    #[test]
    fn pasted_keys_are_cleaned_and_checked() {
        for text in [" abc-123\n", "\"abc-123\"", "'abc-123' "] {
            assert_eq!(Key::from_pasted(text).unwrap().reveal(), "abc-123");
        }
        for wrong in [
            "",
            "  ",
            "my key",
            "abc\ndef",
            "clé",
            &"k".repeat(LONGEST + 1),
        ] {
            let problem = Key::from_pasted(wrong).unwrap_err();
            assert!(wrong.trim().is_empty() || !problem.contains(wrong));
        }
    }

    #[test]
    fn it_is_said_when_a_key_is_not_kept_for_long() {
        let ring = Throwaway::new("where");
        assert!(!ring.0.has("one"));
        if cfg!(windows) {
            assert_eq!(KeyRing::says_where(), KEEPS_KEYS);
        }
        assert!(KEPT_FOR_NOW.contains("only until you close the app"));
    }

    #[test]
    fn a_key_never_shows_itself() {
        let key = Key::from_pasted("very-secret").unwrap();
        assert_eq!(
            format!("{key:?} {:?}", Some(&key)),
            "Key(hidden) Some(Key(hidden))"
        );
    }
}
