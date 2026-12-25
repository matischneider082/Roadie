//! MIDI input: finds the guitar, opens it, and notices when it comes and goes.
//!
//! A background thread looks at the ports about once a second. Messages arrive on a thread owned by
//! the system and go straight into the ring that the audio thread empties before every block.
//!
//! A Jamstik shows up as two inputs, and which one carries the strings depends on the system. So both are
//! opened, and the first to play a note is the one listened to from then on.
//!
//! Every system has its own way of naming inputs:
//!
//! * Windows: "Jamstik" and "MIDIIN2 (Jamstik)", with "2- " in front of the name in another USB socket.
//! * macOS: the device's name, and that of the input behind it when there are several.
//! * Linux: "Jamstik:Jamstik MIDI 1 24:0". What is before the colon is the device. The numbers at the end change
//!   whenever it is plugged in. There is always a "Midi Through" that nobody plays.

use super::{bridge::MidiPacket, wake::Waker};
use midir::{ConnectErrorKind, Ignore, MidiInput, MidiInputConnection};
use rtrb::Producer;
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        Arc, Mutex, MutexGuard, PoisonError,
    },
    thread::{self, JoinHandle},
    time::Duration,
};

const POLL: Duration = Duration::from_millis(1000);
/// What other programs see us as.
const CLIENT: &str = "Roadie";

/// What is plugged in, in the words the UI shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum GuitarLink {
    #[default]
    None,
    Connected {
        name: String,
        is_jamstik: bool,
    },
    /// The port exists but another program holds it.
    Busy {
        name: String,
        message: String,
    },
}

/// The current link and every input port by name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MidiState {
    pub link: GuitarLink,
    pub ports: Vec<String>,
}

struct Shared {
    /// Read by the UI and written by the background thread, never by a real-time one.
    state: Mutex<MidiState>,
    /// Increases with every change of `state`.
    version: AtomicU32,
    wanted: Mutex<Option<String>>,
    quit: AtomicBool,
}

/// Handle on the background thread; dropping it closes the port.
pub struct MidiHost {
    shared: Arc<Shared>,
    seen: u32,
    thread: Option<JoinHandle<()>>,
    /// macOS tells a program about new devices on the thread that first asked for any, and only while that
    /// thread handles events. So the window's thread has to be that one.
    #[cfg(target_os = "macos")]
    _first: Option<MidiInput>,
}

impl MidiHost {
    /// `wanted` is the port the user chose earlier; `None` picks one automatically.
    pub fn start(out: Producer<MidiPacket>, wanted: Option<String>, waker: Waker) -> Self {
        #[cfg(target_os = "macos")]
        let first = MidiInput::new(CLIENT).ok();
        let shared = Arc::new(Shared {
            state: Mutex::default(),
            version: AtomicU32::new(0),
            wanted: Mutex::new(wanted),
            quit: AtomicBool::new(false),
        });
        let mut scout = Scout {
            shared: shared.clone(),
            out: Arc::new(Mutex::new(out)),
            lister: None,
            open: vec![],
            leader: Arc::default(),
            opened: 0,
            waker,
        };
        let thread = thread::Builder::new()
            .name("midi-scout".into())
            .spawn(move || {
                while !scout.shared.quit.load(Ordering::Acquire) {
                    scout.look();
                    thread::park_timeout(POLL);
                }
            })
            .expect("start the MIDI thread");
        Self {
            shared,
            seen: 0,
            thread: Some(thread),
            #[cfg(target_os = "macos")]
            _first: first,
        }
    }

    /// The new state if anything changed since the last call.
    pub fn changed(&mut self) -> Option<MidiState> {
        let version = self.shared.version.load(Ordering::Acquire);
        if version == self.seen {
            return None;
        }
        self.seen = version;
        Some(lock(&self.shared.state).clone())
    }

    pub fn choose_port(&self, wanted: Option<String>) {
        *lock(&self.shared.wanted) = wanted;
        self.poke();
    }

    fn poke(&self) {
        if let Some(thread) = &self.thread {
            thread.thread().unpark();
        }
    }
}

impl Drop for MidiHost {
    fn drop(&mut self) {
        self.shared.quit.store(true, Ordering::Release);
        self.poke();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// These mutexes only guard plain values, so a panic elsewhere cannot have left them half-written.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

struct OpenPort {
    id: String,
    number: u32,
    _connection: MidiInputConnection<()>,
    /// The OS thread calling us back on Linux, once it has.
    #[cfg(target_os = "linux")]
    thread: Arc<std::sync::atomic::AtomicI32>,
    #[cfg(target_os = "linux")]
    hurried: bool,
}

/// Which of the open ports is being played: the number of the first one that sent a note, or 0.
/// Until then, everything but notes passes from all of them, as it may describe the guitar's mode.
#[derive(Default)]
struct Leader(AtomicU32);

impl Leader {
    fn lets_through(&self, port: u32, message: &[u8]) -> bool {
        let note_on =
            matches!(message, [status, _, velocity] if status & 0xf0 == 0x90 && *velocity > 0);
        let leader = if note_on {
            match self
                .0
                .compare_exchange(0, port, Ordering::AcqRel, Ordering::Acquire)
            {
                Ok(_) => port,
                Err(leader) => leader,
            }
        } else {
            self.0.load(Ordering::Acquire)
        };
        leader == 0 || leader == port
    }

    fn current(&self) -> Option<u32> {
        let port = self.0.load(Ordering::Acquire);
        (port != 0).then_some(port)
    }

    fn known(&self) -> bool {
        self.current().is_some()
    }

    fn reset(&self) {
        self.0.store(0, Ordering::Release);
    }
}

fn next_port_number(opened: &mut u32) -> u32 {
    *opened = opened.wrapping_add(1);
    if *opened == 0 {
        *opened = 1;
    }
    *opened
}

struct Scout {
    shared: Arc<Shared>,
    /// Shared by the callbacks of the open ports. Each holds it only to push one packet.
    out: Arc<Mutex<Producer<MidiPacket>>>,
    /// Only looks at what there is. Kept, because on Linux and macOS a new one is news to every other program.
    lister: Option<MidiInput>,
    open: Vec<OpenPort>,
    leader: Arc<Leader>,
    /// Ports opened so far, to number the next one.
    opened: u32,
    waker: Waker,
}

impl Scout {
    /// Bring the connection in line with what is plugged in and what the user wants.
    fn look(&mut self) {
        if self.lister.is_none() {
            self.lister = MidiInput::new(CLIENT).ok();
        }
        let Some(input) = &self.lister else {
            return;
        };
        let ports: Vec<_> = input
            .ports()
            .into_iter()
            .filter_map(|p| input.port_name(&p).ok().map(|name| (name, p)))
            .filter(|(name, _)| !is_plumbing(name))
            .collect();
        let names: Vec<String> = ports.iter().map(|(name, _)| name.clone()).collect();

        let wanted = lock(&self.shared.wanted).clone();
        let chosen: Vec<_> = choose(&names, wanted.as_deref())
            .into_iter()
            .map(|i| &ports[i])
            .collect();
        let gone = |open: &OpenPort| chosen.iter().all(|(_, port)| port.id() != open.id);
        if self.open.iter().any(gone) {
            self.close();
        }
        // Once one port of a multi-port guitar has sent a note, drop unused siblings and stop
        // probing them: they can no longer pass bytes, and probing a busy sibling wakes other apps.
        let active_leader = self
            .leader
            .current()
            .filter(|&number| self.open.iter().any(|open| open.number == number));
        if let Some(leader) = active_leader {
            self.open.retain(|open| open.number == leader);
        }
        let mut busy = None;
        if active_leader.is_none() {
            for (name, port) in &chosen {
                if self.open.iter().any(|open| open.id == port.id()) {
                    continue;
                }
                match self.connect(port) {
                    Ok(open) => self.open.push(open),
                    Err(ConnectErrorKind::InvalidPort) => {}
                    Err(_) => busy = busy.or(Some(name)),
                }
            }
        }
        #[cfg(target_os = "linux")]
        for open in &mut self.open {
            if !open.hurried {
                let tid = open.thread.load(Ordering::Acquire);
                if tid != 0 {
                    open.hurried = true;
                    crate::host::system::hurry(tid);
                }
            }
        }
        // While one of the guitar's inputs is taken, only a note tells that it is the other one.
        let link = match (busy, chosen.first()) {
            (Some(name), _) if !self.leader.known() => GuitarLink::Busy {
                name: title(name),
                message: busy_message(name),
            },
            (_, Some((name, _))) if !self.open.is_empty() => connected(name),
            _ => GuitarLink::None,
        };
        self.publish(MidiState { link, ports: names });
    }

    fn connect(&mut self, port: &midir::MidiInputPort) -> Result<OpenPort, ConnectErrorKind> {
        let mut input = MidiInput::new(CLIENT).map_err(|_| ConnectErrorKind::Other("init"))?;
        input.ignore(Ignore::All);
        let number = next_port_number(&mut self.opened);
        let (leader, out) = (self.leader.clone(), self.out.clone());
        #[cfg(target_os = "linux")]
        let (thread, us) = {
            let thread = Arc::new(std::sync::atomic::AtomicI32::new(0));
            (thread.clone(), thread)
        };
        let forward = move |_time: u64, message: &[u8], _: &mut ()| {
            #[cfg(target_os = "linux")]
            if us.load(Ordering::Relaxed) == 0 {
                // SAFETY: a plain call that cannot fail.
                us.store(unsafe { libc::gettid() }, Ordering::Release);
            }
            if !leader.lets_through(number, message) {
                return;
            }
            if let Some(packet) = MidiPacket::from_bytes(message) {
                packet.push_to(&mut lock(&out));
            }
        };
        input
            .connect(port, "Roadie input", forward, ())
            .map(|connection| OpenPort {
                id: port.id(),
                number,
                _connection: connection,
                #[cfg(target_os = "linux")]
                thread,
                #[cfg(target_os = "linux")]
                hurried: false,
            })
            .map_err(|e| e.kind())
    }

    /// Close all ports and end the notes they left sounding.
    fn close(&mut self) {
        if !self.open.is_empty() {
            self.open.clear();
            self.leader.reset();
            MidiPacket::disconnected().push_to(&mut lock(&self.out));
        }
    }

    fn publish(&self, state: MidiState) {
        let mut current = lock(&self.shared.state);
        if *current != state {
            *current = state;
            self.shared.version.fetch_add(1, Ordering::Release);
            self.waker.wake();
        }
    }
}

impl Drop for Scout {
    fn drop(&mut self) {
        self.close();
    }
}

fn connected(name: &str) -> GuitarLink {
    GuitarLink::Connected {
        name: title(name),
        is_jamstik: is_jamstik(name),
    }
}

fn busy_message(name: &str) -> String {
    let name = title(name);
    if is_jamstik(&name) {
        format!(
            "{name} is being used by another program. Close LOON, Jamstik Creator, or the browser tab \
             with the Roadie web app. It will connect here by itself."
        )
    } else {
        format!("{name} is being used by another program. Close that program and it will connect here by itself.")
    }
}

fn is_jamstik(name: &str) -> bool {
    name.to_lowercase().contains("jamstik")
}

/// Inputs that Linux offers for connecting programs with each other. No instrument is behind them.
fn is_plumbing(name: &str) -> bool {
    let from = name.split(':').next().unwrap_or(name);
    // And our own ones, from another part of this program.
    from.eq_ignore_ascii_case("Midi Through") || from == CLIENT
}

/// ALSA puts its own numbers behind a name, as in "Jamstik:Jamstik MIDI 1 24:0".
fn without_address(name: &str) -> &str {
    let is_number = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
    let address = |t: &str| {
        t.split_once(':')
            .is_some_and(|(a, b)| is_number(a) && is_number(b))
    };
    match name.rsplit_once(' ') {
        Some((head, tail)) if address(tail) && head.contains(':') => head,
        _ => name,
    }
}

/// The part of a name that stays the same when the device is plugged in again.
fn lasting(name: &str) -> String {
    without_socket(without_address(name))
}

/// Windows puts "2- " in front of a device's name when it is plugged into a different USB socket:
/// "2- Jamstik" and "MIDIIN2 (2- Jamstik)".
fn without_socket(name: &str) -> String {
    if let Some((head, rest)) = name.split_once("- ") {
        let before = head.trim_end_matches(|c: char| c.is_ascii_digit());
        if before.len() < head.len() && (before.is_empty() || before.ends_with('(')) {
            return format!("{before}{rest}");
        }
    }
    name.into()
}

/// The device's own name, whichever of its inputs this is.
fn title(name: &str) -> String {
    let short = without_address(name);
    if short.len() < name.len() {
        // Linux: the device, a colon, and the input.
        return short.split(':').next().unwrap_or(short).to_owned();
    }
    let name = without_socket(name);
    let inside = name
        .strip_prefix("MIDIIN")
        .and_then(|rest| rest.split_once(" ("))
        .and_then(|(_, device)| device.strip_suffix(')'));
    // macOS numbers the inputs of one device.
    let numbered = name
        .rsplit_once(" Port ")
        .filter(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        .map(|(device, _)| device);
    inside.or(numbered).unwrap_or(&name).to_owned()
}

/// The ports to listen to: the one asked for, else every input of the Jamstik, else the first port.
pub fn choose(ports: &[String], wanted: Option<&str>) -> Vec<usize> {
    let find = |test: &dyn Fn(&str) -> bool| ports.iter().position(|p| test(p));
    let by_name = |wanted: &str| {
        find(&|p| p == wanted)
            .or_else(|| find(&|p| lasting(p).eq_ignore_ascii_case(&lasting(wanted))))
    };
    if let Some(port) = wanted.and_then(by_name) {
        return vec![port];
    }
    let guitar: Vec<usize> = (0..ports.len())
        .filter(|i| is_jamstik(&ports[*i]))
        .collect();
    if guitar.is_empty() {
        (0..ports.len()).take(1).collect()
    } else {
        guitar
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick<'a>(ports: &[&'a str], wanted: Option<&str>) -> Vec<&'a str> {
        let owned: Vec<String> = ports.iter().map(|p| p.to_string()).collect();
        choose(&owned, wanted)
            .into_iter()
            .map(|i| ports[i])
            .collect()
    }

    #[test]
    fn finds_the_guitar_among_other_ports() {
        assert_eq!(
            pick(&["Launchkey 49", "Jamstik MIDI OUT"], None),
            ["Jamstik MIDI OUT"]
        );
        assert_eq!(pick(&["loopMIDI", "2- JAMSTIK 1"], None), ["2- JAMSTIK 1"]);
    }

    #[test]
    fn listens_to_every_input_of_the_guitar() {
        let windows = ["Jamstik", "Launchkey 49", "MIDIIN2 (Jamstik)"];
        assert_eq!(pick(&windows, None), ["Jamstik", "MIDIIN2 (Jamstik)"]);
        assert_eq!(
            pick(&windows, Some("MIDIIN2 (Jamstik)")),
            ["MIDIIN2 (Jamstik)"]
        );
        assert_eq!(
            pick(
                &["2- Jamstik", "MIDIIN2 (2- Jamstik)"],
                Some("MIDIIN2 (Jamstik)")
            ),
            ["MIDIIN2 (2- Jamstik)"]
        );
    }

    #[test]
    fn the_first_input_that_plays_is_the_guitar() {
        let leader = Leader::default();
        let (on, off, bend) = ([0x91, 40, 90], [0x91, 40, 0], [0xe1, 0, 64]);
        assert!(leader.lets_through(1, &bend) && leader.lets_through(2, &bend));
        assert!(leader.lets_through(1, &off), "ending a note is not playing");
        assert!(!leader.known());
        assert_eq!(leader.current(), None);
        assert!(leader.lets_through(2, &on));
        assert_eq!(leader.current(), Some(2));
        for message in [on, off, bend] {
            assert!(leader.lets_through(2, &message));
            assert!(!leader.lets_through(1, &message), "the same note twice");
        }
        leader.reset();
        assert_eq!(leader.current(), None);
        assert!(leader.lets_through(1, &on));
        assert_eq!(leader.current(), Some(1));
        assert!(leader.lets_through(1, &[0xc0, 3]) && leader.lets_through(1, &[]));
    }

    #[test]
    fn port_numbers_never_collide_with_unknown_leader() {
        let mut opened = u32::MAX;
        assert_eq!(next_port_number(&mut opened), 1);
        assert_eq!(next_port_number(&mut opened), 2);
    }

    #[test]
    fn linux_and_mac_names_are_understood() {
        let linux = [
            "Midi Through:Midi Through Port-0 14:0",
            "Launchkey 49:Launchkey 49 MIDI 1 20:0",
            "Jamstik:Jamstik MIDI 1 24:0",
            "Jamstik:Jamstik MIDI 2 24:1",
        ];
        assert!(is_plumbing(linux[0]) && linux[1..].iter().all(|n| !is_plumbing(n)));
        assert!(is_plumbing("Roadie:Roadie input 129:0"));
        assert_eq!(pick(&linux, None), linux[2..]);
        assert_eq!(title(linux[2]), "Jamstik");
        assert_eq!(title(linux[1]), "Launchkey 49");
        // Plugged in again, and remembered by the name from before.
        let again = [
            "Jamstik:Jamstik MIDI 1 28:0",
            "Launchkey 49:Launchkey 49 MIDI 1 32:0",
        ];
        assert_eq!(pick(&again, Some(linux[1])), [again[1]]);

        let mac = ["Jamstik Port 1", "Jamstik Port 2", "IAC Driver Bus 1"];
        assert_eq!(pick(&mac, None), mac[..2]);
        assert_eq!(title(mac[0]), "Jamstik");
        assert_eq!(
            title("Launchkey Mini MK3 MIDI Port"),
            "Launchkey Mini MK3 MIDI Port"
        );
        assert_eq!(
            title("Take 5: live"),
            "Take 5: live",
            "a colon alone means nothing"
        );
    }

    #[test]
    fn falls_back_to_any_input() {
        assert_eq!(pick(&["Launchkey 49", "Other"], None), ["Launchkey 49"]);
        assert!(pick(&[], None).is_empty());
        assert!(pick(&[], Some("Jamstik 1")).is_empty());
    }

    #[test]
    fn the_users_choice_wins_even_in_another_socket() {
        let ports = ["Jamstik MIDI OUT", "2- Launchkey 49"];
        assert_eq!(pick(&ports, Some("2- Launchkey 49")), ["2- Launchkey 49"]);
        assert_eq!(pick(&ports, Some("Launchkey 49")), ["2- Launchkey 49"]);
        assert_eq!(pick(&ports, Some("Unplugged")), ["Jamstik MIDI OUT"]);
    }

    #[test]
    fn names_are_shown_the_way_the_maker_wrote_them() {
        assert_eq!(title("3- Jamstik MIDI OUT"), "Jamstik MIDI OUT");
        assert_eq!(title("Mk- 2"), "Mk- 2");
        assert_eq!(title("MIDIIN2 (Jamstik)"), "Jamstik");
        assert_eq!(title("MIDIIN2 (3- Jamstik)"), "Jamstik");
        assert_eq!(
            connected("Jamstik 1"),
            GuitarLink::Connected {
                name: "Jamstik 1".into(),
                is_jamstik: true
            }
        );
    }

    #[test]
    fn a_busy_guitar_names_the_likely_culprits() {
        let message = busy_message("Jamstik 1");
        for culprit in ["LOON", "Jamstik Creator", "web app"] {
            assert!(message.contains(culprit), "{message}");
        }
    }
}
