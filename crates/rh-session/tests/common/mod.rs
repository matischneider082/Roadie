//! Tools shared by the tests: a player, an engine that only keeps books, and the promises every
//! project has to keep.
#![allow(dead_code)]

use rh_model::*;
use rh_session::{sanitize, Session, MAX_TICK};
use std::collections::{HashMap, HashSet};

pub const BAR: Tick = PPQ * 4;

/// A small seeded random number generator.
pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
    pub fn range(&mut self, lo: i64, hi: i64) -> i64 {
        lo + self.below((hi - lo) as u64) as i64
    }
    pub fn chance(&mut self, one_in: u64) -> bool {
        self.below(one_in) == 0
    }
    pub fn unit(&mut self) -> f32 {
        self.below(10_001) as f32 / 10_000.0
    }
    pub fn pick<T: Clone>(&mut self, items: &[T]) -> Option<T> {
        (!items.is_empty()).then(|| items[self.below(items.len() as u64) as usize].clone())
    }
}

/// Applies commands to an [`EngineProject`] the way a real engine would, without making a sound.
pub struct Books {
    pub state: EngineProject,
    pub tuner: bool,
}

impl Books {
    pub fn new(session: &Session) -> Self {
        Self {
            state: loaded(session),
            tuner: session.view().tuner,
        }
    }

    pub fn apply(&mut self, cmds: &[EngineCmd]) {
        for cmd in cmds {
            self.apply_one(cmd.clone());
        }
    }

    fn track(&mut self, id: TrackId) -> &mut EngineTrack {
        let track = self.state.tracks.iter_mut().find(|t| t.id == id);
        track.unwrap_or_else(|| panic!("command for a track the engine does not have: {id}"))
    }

    fn apply_one(&mut self, cmd: EngineCmd) {
        match cmd {
            EngineCmd::Load { project } => self.state = project,
            EngineCmd::PutTrack { track } => {
                self.state.tracks.retain(|t| t.id != track.id);
                self.state.tracks.push(track);
                assert!(self.state.tracks.len() <= MAX_TRACKS);
            }
            EngineCmd::RemoveTrack { id } => {
                self.track(id);
                self.state.tracks.retain(|t| t.id != id);
            }
            EngineCmd::SetPatch { id, patch } => self.track(id).patch = patch,
            EngineCmd::SetEvents { id, events } => self.track(id).events = events,
            EngineCmd::SetMix { id, mix } => self.track(id).mix = mix,
            EngineCmd::SetMacro { id, index, value } => {
                self.track(id).patch.macros[index as usize] = value;
            }
            EngineCmd::SetTempo { bpm } => self.state.tempo = bpm,
            EngineCmd::SetTimeSig { sig } => self.state.time_sig = sig,
            EngineCmd::SetCycle { cycle } => self.state.cycle = cycle,
            EngineCmd::SetMetronome { metronome } => self.state.metronome = metronome,
            EngineCmd::SetMaster { volume } => self.state.master_volume = volume,
            EngineCmd::SetArmed { id } => self.state.armed = id,
            EngineCmd::SetInput { config } => self.state.input = config,
            EngineCmd::SetTuner { on } => {
                assert_ne!(self.tuner, on, "told twice");
                self.tuner = on;
            }
            _ => {}
        }
    }

    /// The engine has everything it would get from a fresh start.
    pub fn check(&self, session: &Session) {
        let by_id = |mut p: EngineProject| {
            p.tracks.sort_by_key(|t| t.id);
            p.tracks.iter_mut().for_each(|t| unlabel(&mut t.patch));
            p
        };
        assert_eq!(self.tuner, session.view().tuner);
        let (have, want) = (by_id(self.state.clone()), by_id(loaded(session)));
        if have != want {
            for (a, b) in have.tracks.iter().zip(&want.tracks) {
                assert_eq!(a.events.len(), b.events.len(), "events of track {}", b.id);
            }
            assert_eq!(have, want);
        }
    }
}

/// What a sound is called is not worth a command.
fn unlabel(patch: &mut Patch) {
    patch.id.clear();
    patch.name.clear();
    patch.blurb.clear();
    patch.category = Category::Keys;
}

pub fn loaded(session: &Session) -> EngineProject {
    match session.full_sync().into_iter().next() {
        Some(EngineCmd::Load { project }) => project,
        other => panic!("expected a Load, got {other:?}"),
    }
}

/// Every promise the documentation of [`Project`] makes.
pub fn check_project(p: &Project) {
    assert!((30.0..=300.0).contains(&p.tempo));
    assert!((0.0..=1.0).contains(&p.master_volume));
    assert!(
        p.cycle.start >= 0 && p.cycle.end > p.cycle.start,
        "{:?}",
        p.cycle
    );
    assert!([2, 4, 8].contains(&p.time_sig.den) && p.time_sig.num > 0);
    assert!(p.tracks.len() <= MAX_TRACKS);
    let mut ids = HashSet::new();
    let mut unique = |id: u32| {
        assert!(id != 0 && id < p.next_id, "id {id} of {}", p.next_id);
        assert!(ids.insert(id), "id {id} is used twice");
    };
    for t in &p.tracks {
        unique(t.id);
        assert!(!t.name.is_empty());
        assert!((0.0..=1.0).contains(&t.mix.volume) && (-1.0..=1.0).contains(&t.mix.pan));
        assert_eq!(sanitize(t.patch.clone()), t.patch);
        let mut free_from = 0;
        for r in &t.regions {
            unique(r.id);
            assert!(r.len > 0 && r.content_len > 0);
            assert!(r.start >= free_from, "regions overlap on {}", t.name);
            free_from = r.start + r.len;
            assert!((0.0..=1.0).contains(&r.quantize.strength));
            let order: Vec<_> = r.notes.iter().map(|n| (n.start, n.key)).collect();
            assert!(order.is_sorted(), "notes out of order");
            for n in &r.notes {
                unique(n.id);
                assert!((0..r.content_len).contains(&n.start) && n.len > 0);
                assert!(n.key < 128 && (1..128).contains(&n.vel) && n.string <= 6);
                assert!(n.bends.windows(2).all(|w| w[0].at < w[1].at));
            }
        }
    }
    assert!(p.sections.len() <= MAX_SECTIONS);
    assert!(p.sections.windows(2).all(|w| w[0].start < w[1].start));
    for s in &p.sections {
        unique(s.id);
        assert!((0..MAX_TICK).contains(&s.start), "{s:?}");
        assert!(!s.name.chars().any(char::is_control) && s.name.trim() == s.name);
    }
}

/// What the view adds to the project belongs to that project.
pub fn check_view(view: &SessionView) {
    let p = &view.project;
    let bar = p.time_sig.bar_ticks();
    for (i, s) in view.sections.iter().enumerate() {
        assert!(s.start % bar == 0 && s.end % bar == 0 && s.start < s.end);
        let next = view.sections.get(i + 1);
        assert!(next.is_none_or(|n| n.start == s.end), "{:?}", view.sections);
        let mark = p.sections.iter().find(|m| m.id == s.id).expect("a mark");
        assert_eq!(mark.name, s.name);
        assert!(2 * (mark.start - s.start).abs() <= bar || s.start + 2 * bar > MAX_TICK);
    }
    assert_eq!(view.sections.is_empty(), p.sections.is_empty());
    if let Some(clip) = &view.clip {
        assert!(clip.len > 0 && clip.len % bar == 0);
        assert!(clip.section || clip.regions > 0);
    }
    let regions = || p.tracks.iter().flat_map(|t| &t.regions);
    match &view.made {
        None => {}
        Some(Chosen::Regions { ids }) => {
            assert!(!ids.is_empty());
            assert!(ids.iter().all(|id| regions().any(|r| r.id == *id)));
        }
        Some(Chosen::Section { id }) => assert!(view.sections.iter().any(|s| s.id == *id)),
    }
}

/// Every promise about the player's own sounds.
pub fn check_my_sounds(mine: &[Patch]) {
    assert!(mine.len() <= 500);
    let (mut ids, mut names) = (HashSet::new(), HashSet::new());
    for sound in mine {
        assert!(
            sound.id.starts_with("my-") && ids.insert(&sound.id),
            "{}",
            sound.id
        );
        assert!(
            names.insert(sound.name.to_lowercase()),
            "{} twice",
            sound.name
        );
        assert_eq!(&sanitize(sound.clone()), sound);
    }
}

/// Every event list sorted, every note started once and ended once.
pub fn check_events(events: &[SeqEvent]) {
    let mut sounding: HashMap<NoteId, Tick> = HashMap::new();
    let mut seen = HashSet::new();
    let mut last = (0, 0);
    for e in events {
        let place = (
            e.tick,
            if matches!(e.ev, PerfEvent::Off { .. }) {
                0
            } else {
                1
            },
        );
        assert!(place >= last, "out of order at {}", e.tick);
        last = place;
        match e.ev {
            PerfEvent::On { note, .. } => {
                assert!(
                    note < 0x4000_0000 && seen.insert(note),
                    "note id {note} reused"
                );
                sounding.insert(note, e.tick);
            }
            PerfEvent::Off { note } => {
                let from = sounding.remove(&note).expect("an end without a start");
                assert!(e.tick > from);
            }
            PerfEvent::Bend { note, .. } | PerfEvent::Expr { note, .. } => {
                assert!(sounding.contains_key(&note), "expression without a note");
            }
        }
    }
    assert!(sounding.is_empty(), "notes left hanging");
}

/// `(start, end, key)` of every note the engine would play on a track.
pub fn played(session: &Session, track: TrackId) -> Vec<(Tick, Tick, u8)> {
    let project = loaded(session);
    let events = &project
        .tracks
        .iter()
        .find(|t| t.id == track)
        .expect("track")
        .events;
    check_events(events);
    let mut on = HashMap::new();
    let mut notes = vec![];
    for e in events {
        match e.ev {
            PerfEvent::On { note, key, .. } => {
                on.insert(note, (e.tick, key));
            }
            PerfEvent::Off { note } => {
                let (start, key) = on[&note];
                notes.push((start, e.tick, key));
            }
            _ => {}
        }
    }
    notes.sort_unstable();
    notes
}

/// Someone playing guitar into a [`Session`], with a clock and a playhead.
pub struct Player {
    pub s: Session,
    pub books: Books,
    pub time: f64,
    next: NoteId,
}

impl Player {
    pub fn new(template: Template) -> Self {
        let mut s = Session::new();
        s.dispatch(Action::NewProject { template });
        Self {
            books: Books::new(&s),
            s,
            time: 10.0,
            next: 0x4000_0000,
        }
    }

    pub fn act(&mut self, action: Action) -> Vec<EngineCmd> {
        let cmds = self.s.dispatch(action);
        self.settle(&cmds);
        cmds
    }

    pub fn event(&mut self, event: EngineEvent) -> Vec<EngineCmd> {
        let cmds = self.s.on_event(event);
        self.settle(&cmds);
        cmds
    }

    fn settle(&mut self, cmds: &[EngineCmd]) {
        self.books.apply(cmds);
        self.books.check(&self.s);
        check_project(&self.s.view().project);
        check_view(self.s.view());
    }

    pub fn status(&mut self, state: TransportState, tick: f64) {
        self.s.on_status(&EngineStatus {
            state,
            tick,
            ..Default::default()
        });
    }

    pub fn perform(&mut self, tick: Tick, recording: bool, ev: PerfEvent) {
        self.event(EngineEvent::Performed {
            time: self.time,
            tick: tick as f64,
            recording,
            ev,
        });
    }

    pub fn on(&mut self, tick: Tick, recording: bool, key: u8, vel: u8) -> NoteId {
        self.next += 1;
        self.perform(
            tick,
            recording,
            PerfEvent::On {
                note: self.next,
                key,
                vel,
                string: 2,
            },
        );
        self.next
    }

    pub fn off(&mut self, tick: Tick, recording: bool, note: NoteId) {
        self.perform(tick, recording, PerfEvent::Off { note });
    }

    /// Player `player` in a live session did something on `track`, which they heard at `tick`. The
    /// engine counts it as part of the recording.
    pub fn guest(&mut self, player: u8, track: TrackId, tick: Tick, ev: PerfEvent) {
        self.event(EngineEvent::Guest {
            player,
            track,
            tick: tick as f64,
            recording: true,
            ev,
        });
    }

    pub fn guest_on(&mut self, player: u8, track: TrackId, tick: Tick, note: NoteId, key: u8) {
        let ev = PerfEvent::On {
            note,
            key,
            vel: 90,
            string: 0,
        };
        self.guest(player, track, tick, ev);
    }

    pub fn guest_off(&mut self, player: u8, track: TrackId, tick: Tick, note: NoteId) {
        self.guest(player, track, tick, PerfEvent::Off { note });
    }

    /// `(start, len, key)` of every note on a track, in absolute time.
    pub fn notes_on(&self, track: TrackId) -> Vec<(Tick, Tick, u8)> {
        let track = self.project().tracks.iter().find(|t| t.id == track);
        let regions = track.into_iter().flat_map(|t| &t.regions);
        regions
            .flat_map(|r| r.notes.iter().map(|n| (r.start + n.start, n.len, n.key)))
            .collect()
    }

    /// Record one note while the playhead moves from `start` on.
    pub fn note(&mut self, start: Tick, len: Tick, key: u8) {
        let id = self.on(start, true, key, 90);
        self.time += ticks_to_secs(len as f64, self.tempo());
        self.off(start + len, true, id);
    }

    /// Play a note with the song stopped.
    pub fn free_note(&mut self, secs: f64, key: u8, vel: u8) {
        let id = self.on(0, false, key, vel);
        self.time += secs;
        self.off(0, false, id);
    }

    pub fn tempo(&self) -> f32 {
        self.s.view().project.tempo
    }

    pub fn start_recording(&mut self, tick: Tick) {
        self.act(Action::ToggleRecord);
        self.status(TransportState::CountIn, tick as f64);
        self.event(EngineEvent::RecordStarted { tick });
        self.status(TransportState::Recording, tick as f64);
    }

    pub fn stop_recording(&mut self, tick: Tick) {
        self.status(TransportState::Recording, tick as f64);
        self.act(Action::ToggleRecord);
        self.event(EngineEvent::RecordStopped { tick });
    }

    pub fn project(&self) -> &Project {
        &self.s.view().project
    }

    pub fn armed(&self) -> TrackId {
        self.s.view().armed.expect("an armed track")
    }

    pub fn regions(&self) -> &[Region] {
        let armed = self.armed();
        &self
            .project()
            .tracks
            .iter()
            .find(|t| t.id == armed)
            .expect("track")
            .regions
    }

    /// `(first bar, bar after the last, notes)` of every region on the armed track.
    pub fn spans(&self) -> Vec<(Tick, Tick, usize)> {
        let span = |r: &Region| (r.start / BAR, (r.start + r.len) / BAR, r.notes.len());
        self.regions().iter().map(span).collect()
    }

    /// `(start, len, key)` of every note on the armed track, in absolute time.
    pub fn notes(&self) -> Vec<(Tick, Tick, u8)> {
        let regions = self.regions().iter();
        regions
            .flat_map(|r| r.notes.iter().map(|n| (r.start + n.start, n.len, n.key)))
            .collect()
    }

    pub fn notice(&self) -> &str {
        self.s.view().notice.as_deref().unwrap_or("")
    }
}

pub fn new_note(start: Tick, len: Tick, key: u8) -> NewNote {
    NewNote {
        start,
        len,
        key,
        vel: 90,
        string: 0,
    }
}

/// Like `assert_eq!`, but points at the first difference instead of printing two whole songs.
pub fn assert_same(a: &Project, b: &Project) {
    for (t, u) in a.tracks.iter().zip(&b.tracks) {
        for (r, q) in t.regions.iter().zip(&u.regions) {
            for (n, m) in r.notes.iter().zip(&q.notes) {
                assert_eq!(n, m, "note in region {}", r.id);
            }
            assert!(
                r == q,
                "region {}: {} and {} notes",
                r.id,
                r.notes.len(),
                q.notes.len()
            );
        }
        assert_eq!(t.patch, u.patch);
        assert!(t == u, "track {}", t.id);
    }
    assert_eq!(a.tracks.len(), b.tracks.len());
    let bare = |p: &Project| Project {
        name: p.name.clone(),
        tracks: vec![],
        sections: p.sections.clone(),
        ..*p
    };
    assert_eq!(bare(a), bare(b));
}

/// An empty region. Its content is as long as it is.
pub fn region(id: RegionId, start: Tick, len: Tick) -> Region {
    Region {
        id,
        start,
        len,
        content_len: len,
        name: format!("Block {id}"),
        muted: false,
        quantize: Quantize::default(),
        transpose: 0,
        notes: vec![],
    }
}

pub fn note(id: NoteId, start: Tick, len: Tick, key: u8) -> Note {
    Note {
        id,
        start,
        len,
        key,
        vel: 90,
        string: 0,
        bends: vec![],
        expr: vec![],
    }
}

/// A song with these tracks: the first one is drums, the others are not.
pub fn song(tracks: Vec<Vec<Region>>) -> Project {
    let sounds = rh_session::catalog().patches;
    let is_drums = |p: &&Patch| p.category == Category::Drums;
    let drums = sounds.iter().find(is_drums).expect("drums");
    let others = sounds.iter().filter(|p| !is_drums(p)).cycle();
    let sounds = std::iter::once(drums).chain(others);
    let mut song = Session::new().view().project.clone();
    song.tracks = (1..)
        .zip(tracks.into_iter().zip(sounds))
        .map(|(id, (regions, sound))| Track {
            id,
            name: format!("Track {id}"),
            patch: sound.clone(),
            mix: Mix::default(),
            regions,
        })
        .collect();
    song.next_id = 1_000_000;
    song
}

/// Open a song the way a file is opened. It has to be a healthy one.
pub fn open(song: &Project) -> Player {
    let mut p = Player::new(Template::Empty);
    let json = serde_json::to_string(song).unwrap();
    p.act(Action::LoadProject { json });
    assert_eq!(p.notice(), "");
    assert_same(p.project(), song);
    p
}

/// Mark sections, each with the bar line where it begins.
pub fn mark(p: &mut Player, sections: &[(Tick, &str)]) {
    for (at, name) in sections {
        let name = (*name).to_owned();
        p.act(Action::AddSection { at: *at, name });
    }
}

/// `(name, first bar, bar after the last)`, counted from 0 in bars of the song.
pub fn sections(p: &Player) -> Vec<(String, Tick, Tick)> {
    let bar = p.project().time_sig.bar_ticks();
    let spans = p.s.view().sections.iter();
    spans
        .map(|s| (s.name.clone(), s.start / bar, s.end / bar))
        .collect()
}

pub fn section(p: &Player, name: &str) -> Chosen {
    let mut spans = p.s.view().sections.iter();
    let span = spans.find(|s| s.name == name).expect("a section");
    Chosen::Section { id: span.id }
}
