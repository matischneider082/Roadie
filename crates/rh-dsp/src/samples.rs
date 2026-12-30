//! The sample library: recordings of real instruments, shared by every voice that plays them.
//!
//! The apps read `assets/instruments/<id>.rhpack` files ([`read_pack`]) on a background thread and
//! [`install`] them. A sound that names an instrument finds it here when it is built. Before that, the
//! modelled voice that comes closest plays instead.
//!
//! ```text
//! bytes --Pack::open--> header --Pack::decode, zone by zone--> SampleSet --install--> the shelf
//! ```
//!
//! # The file
//!
//! | bytes | |
//! |---|---|
//! | 4 | `CMPK` |
//! | 4 | format version, little-endian; this program reads [`VERSION`] |
//! | 4 | length of the header, little-endian |
//! | … | the header as JSON: the instrument, its habits, and one entry per recording |
//! | … | the recordings, each a FLAC stream, at the places the header names |
//!
//! `rh-pack` writes these files. Recordings are 16-bit; a FLAC stream with fewer bits holds only the
//! upper ones, which makes long, quiet tails smaller.

use crate::fx::parts::{OnePole, Svf};
use rh_model::{InstrumentInfo, Patch, VoiceParams};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    io::Cursor,
    ops::Range,
    sync::{Arc, OnceLock, PoisonError, RwLock},
};

const MAGIC: &[u8; 4] = b"CMPK";
pub const VERSION: u32 = 1;
const FIXED_BYTES: usize = 12;
/// More than any real recording; protects against damaged files.
const MAX_FRAMES: u32 = 48_000 * 600;
/// Recordings in one pack. A piano with every key at sixteen strengths has under 2000.
const MAX_ZONES: usize = 4000;
/// Memory all recordings of one pack may take once they are decoded.
const MAX_DECODED: u64 = 1 << 30;
/// Longest header worth reading: 4000 recordings take about a quarter of it.
const MAX_HEADER: usize = 8 << 20;
/// A FLAC block holds at most this many frames and takes at least this many bytes, so a stream cannot
/// be longer than its size allows, whatever it claims.
const FLAC_BLOCK: (u64, u64) = (65_535, 8);
/// Shorter loops than this buzz, and the reader's window would not fit.
const MIN_LOOP: u32 = 64;

/// One recording and where on the keyboard it belongs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Zone {
    /// Keys and velocities (0..=127) it is played for, both ends included.
    pub keys: [u8; 2],
    pub vels: [u8; 2],
    /// Its measured pitch as a fractional MIDI key.
    pub root: f32,
    /// Recordings that differ only in this take turns.
    pub round: u8,
    pub part: Part,
    /// Linear.
    pub gain: f32,
    pub sample_rate: f32,
    /// 1 or 2.
    pub channels: u8,
    /// All of the left side, then all of the right.
    #[serde(skip)]
    pub frames: Box<[i16]>,
    /// Loop start and end in frames, already prepared so that the seam cannot be heard.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub looped: Option<[u32; 2]>,
    /// How fast the loop fades, in dB per second: a plucked string rings on in its loop. 0 for
    /// instruments that hold a note.
    pub fall: f32,
    /// See [`Zone::measure`].
    pub loudness: f32,
    pub brightness: f32,
}

impl Default for Zone {
    fn default() -> Self {
        Self {
            keys: [0, 127],
            vels: [0, 127],
            root: 60.0,
            round: 0,
            part: Part::Note,
            gain: 1.0,
            sample_rate: 48_000.0,
            channels: 1,
            frames: Box::default(),
            looped: None,
            fall: 0.0,
            loudness: 0.0,
            brightness: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Part {
    /// From the attack on.
    #[default]
    Note,
    /// Played when the key is let go: dampers, key noise, the room.
    Release,
    /// Mechanical noise under the attack, mixed by `SampledParams::noise`.
    Noise,
}

/// How an instrument behaves beyond its recordings.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Habits {
    /// Seconds for a note to fall 60 dB once let go, at Sustain 0.5. `None` leaves it to the kind of
    /// instrument.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub release_secs: Option<f32>,
    /// From this key up the strings have no dampers and ring on, as at the top of a piano.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub undamped_from: Option<u8>,
    /// Keys that cut each other off, such as closed and open hi-hat.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub chokes: Vec<Vec<u8>>,
    /// Brings the whole instrument to the loudness of the modelled ones.
    pub gain_db: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SampleSet {
    pub info: InstrumentInfo,
    pub habits: Habits,
    pub zones: Vec<Zone>,
}

impl SampleSet {
    /// False for a pack that holds no notes.
    pub fn playable(&self) -> bool {
        let note = |z: &Zone| z.part == Part::Note && !z.is_empty();
        self.zones.iter().any(note)
    }

    /// Memory the recordings take.
    pub fn bytes(&self) -> usize {
        self.zones.iter().map(|z| z.frames.len() * 2).sum()
    }
}

// ------------------------------------------------------------------------------------------ zones

/// Where the tilt filter of the sampled voice turns, for a note of this pitch. Shared with
/// [`Zone::measure`], so that the voice corrects exactly what was measured.
pub(crate) fn pivot_hz(key: f32) -> f32 {
    (4.0 * crate::bank::key_hz(key)).clamp(700.0, 3500.0)
}

/// A sound with less above the pivot than this has nothing there but noise.
const DULLEST_DB: f32 = -42.0;
const BRIGHTEST_DB: f32 = 15.0;

/// One side of a recording while it is being measured.
struct Ear {
    rumble: OnePole,
    split: [Svf; 2],
}

impl Zone {
    /// Frames, not samples.
    pub fn len(&self) -> usize {
        self.frames.len() / self.channels.max(1) as usize
    }
    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }
    /// Left, and right if there is one.
    pub fn sides(&self) -> impl Iterator<Item = &[i16]> {
        self.frames.chunks_exact(self.len().max(1))
    }

    /// Listen to the loudest moment of the first second and note down
    ///
    /// * `loudness`: its level in dB with `gain` applied, deep bass counting for less as it does
    ///   for the ear,
    /// * `brightness`: how much lies above the pitch-dependent pivot of the voice's tilt filter, compared
    ///   to what lies below, in dB.
    ///
    /// The voice uses both to move smoothly from one recording to the next.
    pub fn measure(&mut self) {
        let sr = self.sample_rate;
        let pivot = pivot_hz(self.root);
        // Steep enough to keep the fundamental out: a fourth-order Butterworth.
        let ear = || Ear {
            rumble: OnePole::default(),
            split: [0.541, 1.307].map(|q| Svf::new(sr, pivot, q)),
        };
        let deep = OnePole::coef(sr, 120.0);
        let window = ((sr * 0.15) as usize).max(1);
        let channels = self.channels.max(1) as usize;
        let count = self.len().min(sr as usize);
        let mut ears = [ear(), ear()];
        // Power of everything, and of the highs.
        let mut windows = vec![[0.0f64; 2]; count.div_ceil(window).max(1)];
        for (side, ear) in self.sides().zip(&mut ears) {
            for (i, x) in side.iter().take(count).enumerate() {
                let sums = &mut windows[i / window];
                let x = *x as f32 / 32768.0;
                let high = ear.split.iter_mut().fold(x, |x, split| split.split(x).1);
                sums[0] += (ear.rumble.high(x, deep) as f64).powi(2);
                sums[1] += (high as f64).powi(2);
            }
        }
        let loudest = windows
            .iter()
            .max_by(|a, b| a[0].total_cmp(&b[0]))
            .copied()
            .unwrap_or_default();
        let frames = (window.min(count.max(1)) * channels) as f64;
        let db = |power: f64| 10.0 * power.max(1e-12).log10() as f32;
        self.loudness = db(loudest[0] / frames) + 20.0 * self.gain.max(1e-6).log10();
        let rest = (loudest[0] - loudest[1]).max(0.0);
        self.brightness =
            (db(loudest[1] / frames) - db(rest / frames)).clamp(DULLEST_DB, BRIGHTEST_DB);
    }

    /// Bring everything into a range the voice can rely on.
    fn repaired(mut self) -> Self {
        let number = |x: f32, low: f32, high: f32, otherwise: f32| {
            if x.is_finite() {
                x.clamp(low, high)
            } else {
                otherwise
            }
        };
        for pair in [&mut self.keys, &mut self.vels] {
            let (a, b) = (pair[0].min(127), pair[1].min(127));
            *pair = [a.min(b), a.max(b)];
        }
        self.channels = self.channels.clamp(1, 2);
        self.root = number(self.root, 0.0, 135.0, 60.0);
        self.gain = number(self.gain, 0.0, 100.0, 1.0);
        self.sample_rate = number(self.sample_rate, 4_000.0, 192_000.0, 48_000.0);
        self.fall = number(self.fall, 0.0, 200.0, 0.0);
        self.loudness = number(self.loudness, -120.0, 40.0, -20.0);
        self.brightness = number(self.brightness, DULLEST_DB, BRIGHTEST_DB, -20.0);
        let len = self.len() as u32;
        self.looped = self
            .looped
            .filter(|[start, end]| *end <= len && start.saturating_add(MIN_LOOP) <= *end);
        self
    }
}

// ------------------------------------------------------------------------------------------- packs

#[derive(Serialize, Deserialize)]
struct Header {
    info: InstrumentInfo,
    habits: Habits,
    zones: Vec<Entry>,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    #[serde(flatten)]
    zone: Zone,
    /// Length of the recording.
    count: u32,
    /// Where its FLAC stream starts, counted from the end of the header, and how long it is.
    data: [u64; 2],
}

const DAMAGED: &str = "the pack's header is damaged";
const CUT_SHORT: &str = "the instrument pack is cut short";

impl Entry {
    /// Samples, not frames.
    fn samples(&self) -> usize {
        self.count as usize * self.zone.channels as usize
    }
}

impl Header {
    /// Everything that is allocated later goes by the numbers in here, so none may be out of
    /// proportion.
    fn check(&self) -> Result<(), String> {
        if self.zones.len() > MAX_ZONES {
            return Err(format!("this pack has more than {MAX_ZONES} recordings"));
        }
        for Entry { zone, count, .. } in &self.zones {
            if *count > MAX_FRAMES || !(1..=2).contains(&zone.channels) {
                return Err(DAMAGED.into());
            }
        }
        if self.decoded_bytes() > MAX_DECODED {
            return Err("this instrument takes more than 1 GB of memory".into());
        }
        Ok(())
    }

    /// The recordings lie side by side within `room` bytes, each long enough for what it claims to
    /// hold.
    fn check_places(&self, room: u64) -> Result<(), String> {
        let mut places = Vec::with_capacity(self.zones.len());
        for Entry { count, data, .. } in &self.zones {
            let [at, len] = *data;
            let end = at.checked_add(len).filter(|end| *end <= room);
            places.push((at, end.ok_or(CUT_SHORT)?));
            let (frames, bytes) = FLAC_BLOCK;
            if *count as u64 > (len / bytes).saturating_mul(frames) {
                return Err(DAMAGED.into());
            }
        }
        places.retain(|(at, end)| at < end);
        places.sort_unstable();
        if places.windows(2).any(|two| two[1].0 < two[0].1) {
            return Err(DAMAGED.into());
        }
        Ok(())
    }

    fn decoded_bytes(&self) -> u64 {
        self.zones.iter().map(|e| 2 * e.samples() as u64).sum()
    }
}

/// An open pack whose recordings are decoded one at a time.
pub struct Pack<B> {
    header: Header,
    bytes: B,
    body: usize,
}

impl<B: AsRef<[u8]>> Pack<B> {
    /// Read the header and check that the file is complete, and that its recordings are neither too
    /// many nor too long to be true.
    pub fn open(bytes: B) -> Result<Self, String> {
        let file = bytes.as_ref();
        let word = |at: usize| -> Option<u32> {
            Some(u32::from_le_bytes(file.get(at..at + 4)?.try_into().ok()?))
        };
        if file.get(..4) != Some(MAGIC) {
            return Err("this is not an instrument pack".into());
        }
        match word(4) {
            Some(VERSION) => {}
            Some(v) if v > VERSION => {
                return Err("this instrument was made for a newer version of the app".into())
            }
            _ => return Err("this instrument pack is too old".into()),
        }
        let header_len = word(8).ok_or(CUT_SHORT)? as usize;
        if header_len > MAX_HEADER {
            return Err(DAMAGED.into());
        }
        let body = FIXED_BYTES + header_len;
        let json = file.get(FIXED_BYTES..body).ok_or(CUT_SHORT)?;
        let header: Header = serde_json::from_slice(json).map_err(|e| format!("{DAMAGED}: {e}"))?;
        header.check()?;
        header.check_places((file.len() - body) as u64)?;
        Ok(Self {
            header,
            bytes,
            body,
        })
    }

    pub fn info(&self) -> &InstrumentInfo {
        &self.header.info
    }

    /// How many recordings there are.
    pub fn zones(&self) -> usize {
        self.header.zones.len()
    }

    /// Memory the recordings will take.
    pub fn decoded_bytes(&self) -> usize {
        self.header.decoded_bytes() as usize
    }

    /// The header as JSON, for [`Delivery::new`].
    pub fn header_json(&self) -> &[u8] {
        &self.bytes.as_ref()[FIXED_BYTES..self.body]
    }

    /// Decode one recording, laid out as in [`Zone::frames`], replacing what is in `out`.
    pub fn decode(&self, index: usize, out: &mut Vec<i16>) -> Result<(), String> {
        let entry = &self.header.zones[index];
        let start = self.body + entry.data[0] as usize;
        let stream = &self.bytes.as_ref()[start..start + entry.data[1] as usize];
        out.clear();
        out.resize(entry.samples(), 0);
        decode_flac(stream, entry.zone.channels, out)
            .map_err(|e| format!("recording {} is damaged: {e}", index + 1))
    }

    /// Decode everything.
    pub fn read(self) -> Result<SampleSet, String> {
        let decode = |i| {
            let mut frames = Vec::new();
            self.decode(i, &mut frames).map(|()| frames)
        };
        let recordings = (0..self.zones()).map(decode).collect::<Result<_, _>>()?;
        self.assemble(recordings)
    }

    /// Put recordings that were decoded one by one, perhaps on several threads, back together.
    pub fn assemble(self, recordings: Vec<Vec<i16>>) -> Result<SampleSet, String> {
        if recordings.len() != self.zones() {
            return Err("some recordings are missing".into());
        }
        Ok(assemble(self.header, recordings))
    }
}

fn assemble(header: Header, recordings: Vec<Vec<i16>>) -> SampleSet {
    let fill = |(entry, frames): (Entry, Vec<i16>)| {
        let frames = frames.into_boxed_slice();
        Zone {
            frames,
            ..entry.zone
        }
        .repaired()
    };
    SampleSet {
        info: header.info,
        habits: header.habits,
        zones: header.zones.into_iter().zip(recordings).map(fill).collect(),
    }
}

fn decode_flac(stream: &[u8], channels: u8, out: &mut [i16]) -> Result<(), String> {
    let mut reader = claxon::FlacReader::new(Cursor::new(stream)).map_err(|e| e.to_string())?;
    let about = reader.streaminfo();
    if about.channels != channels as u32 || about.bits_per_sample > 16 {
        return Err("it is not in the expected format".into());
    }
    let shift = 16 - about.bits_per_sample;
    let count = out.len() / channels as usize;
    let mut at = 0;
    let mut blocks = reader.blocks();
    let mut buffer = Vec::new();
    while let Some(block) = blocks.read_next_or_eof(buffer).map_err(|e| e.to_string())? {
        // Every frame says for itself how many channels it has.
        if block.channels() != channels as u32 {
            return Err("it is not in the expected format".into());
        }
        let end = at + block.duration() as usize;
        if end > count {
            return Err("it is longer than expected".into());
        }
        for (side, half) in out.chunks_exact_mut(count).enumerate() {
            for (to, from) in half[at..end].iter_mut().zip(block.channel(side as u32)) {
                *to = (from << shift) as i16;
            }
        }
        at = end;
        buffer = block.into_buffer();
    }
    if at < count {
        return Err("it is incomplete".into());
    }
    Ok(())
}

/// Decode a `.rhpack` file. Slow; call it on a background thread.
pub fn read_pack(bytes: &[u8]) -> Result<SampleSet, String> {
    Pack::open(bytes)?.read()
}

/// Lay out a `.rhpack` file. `streams` holds the zones' recordings as FLAC, in the same order.
pub fn write_pack(set: &SampleSet, streams: &[Vec<u8>]) -> Result<Vec<u8>, String> {
    if streams.len() != set.zones.len() {
        return Err("there has to be one stream per recording".into());
    }
    let mut at = 0;
    let entry = |(zone, stream): (&Zone, &Vec<u8>)| {
        let data = [at, stream.len() as u64];
        at += data[1];
        Entry {
            count: zone.len() as u32,
            zone: Zone {
                frames: Box::default(),
                ..*zone
            },
            data,
        }
    };
    let header = Header {
        info: set.info.clone(),
        habits: set.habits.clone(),
        zones: set.zones.iter().zip(streams).map(entry).collect(),
    };
    let json = serde_json::to_vec(&header).map_err(|e| e.to_string())?;
    let mut file = Vec::with_capacity(FIXED_BYTES + json.len() + at as usize);
    file.extend(MAGIC);
    file.extend(VERSION.to_le_bytes());
    file.extend((json.len() as u32).to_le_bytes());
    file.extend(json);
    streams.iter().for_each(|s| file.extend(s));
    Ok(file)
}

/// An instrument that arrives already decoded, in small pieces.
///
/// The browser's audio thread cannot decode a pack, or even copy a whole one, without missing its
/// deadline. A worker decodes it and passes on the header and then the samples of all recordings, one
/// after the other, cut wherever it likes. [`Delivery::add`] costs no more than copying the piece.
pub struct Delivery {
    header: Header,
    done: Vec<Vec<i16>>,
    /// The recording being filled.
    current: Vec<i16>,
}

impl Delivery {
    /// `header` comes from [`Pack::header_json`].
    pub fn new(header: &[u8]) -> Result<Self, String> {
        let header: Header = serde_json::from_slice(header).map_err(|e| e.to_string())?;
        header.check()?;
        let mut it = Self {
            done: Vec::with_capacity(header.zones.len()),
            current: Vec::new(),
            header,
        };
        it.begin();
        Ok(it)
    }

    /// Make room for the next recording.
    fn begin(&mut self) {
        while let Some(left) = self.expected() {
            self.current = Vec::with_capacity(left);
            if left > 0 {
                break;
            }
            self.done.push(std::mem::take(&mut self.current));
        }
    }

    /// Samples in the recording being filled, or `None` when all are there.
    fn expected(&self) -> Option<usize> {
        self.header.zones.get(self.done.len()).map(Entry::samples)
    }

    /// The next samples, little-endian. Each piece must hold whole samples.
    pub fn add(&mut self, mut piece: &[u8]) -> Result<(), String> {
        while !piece.is_empty() {
            let expected = self.expected().ok_or("more samples than expected")?;
            let take = (2 * (expected - self.current.len())).min(piece.len()) & !1;
            if take == 0 {
                return Err("half a sample arrived".into());
            }
            let (now, later) = piece.split_at(take);
            let samples = now.as_chunks().0.iter().map(|b| i16::from_le_bytes(*b));
            self.current.extend(samples);
            piece = later;
            if self.current.len() == expected {
                self.done.push(std::mem::take(&mut self.current));
                self.begin();
            }
        }
        Ok(())
    }

    pub fn finish(self) -> Result<SampleSet, String> {
        if self.expected().is_some() {
            return Err("some recordings did not arrive".into());
        }
        Ok(assemble(self.header, self.done))
    }
}

// ----------------------------------------------------------------------------------------- library

type Shelf = RwLock<BTreeMap<String, Arc<SampleSet>>>;

fn shelf() -> &'static Shelf {
    static SHELF: OnceLock<Shelf> = OnceLock::new();
    SHELF.get_or_init(Shelf::default)
}

/// Every instrument the library offers, installed or not.
pub fn library() -> &'static [InstrumentInfo] {
    static ALL: OnceLock<Vec<InstrumentInfo>> = OnceLock::new();
    ALL.get_or_init(|| {
        serde_json::from_str(include_str!("../presets/instruments.json"))
            .unwrap_or_else(|e| panic!("presets/instruments.json: {e}"))
    })
}

/// Make an instrument available to sounds built from now on.
pub fn install(set: SampleSet) {
    let set = SampleSet {
        zones: set.zones.into_iter().map(Zone::repaired).collect(),
        ..set
    };
    let old = shelf()
        .write()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(set.info.id.clone(), Arc::new(set));
    // Freeing a large instrument takes a moment; the shelf is not locked meanwhile.
    drop(old);
}

/// Forget an instrument. Sounds that already use it keep it until they are replaced.
pub fn uninstall(id: &str) {
    let old = shelf()
        .write()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(id);
    drop(old);
}

pub fn installed(id: &str) -> Option<Arc<SampleSet>> {
    shelf()
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .get(id)
        .cloned()
}

/// The instruments a sound needs, for the app to load.
pub fn needed_by(patch: &Patch) -> impl Iterator<Item = &str> {
    patch.layers.iter().filter_map(|layer| match &layer.voice {
        VoiceParams::Sampled(p) => Some(p.instrument.as_str()),
        _ => None,
    })
}

/// How many bytes of a pack to look at to be sure of having its whole header, given its first
/// [`FIXED_BYTES`]. For listing packs without reading them whole.
pub fn header_range(start: &[u8]) -> Option<Range<usize>> {
    let len = u32::from_le_bytes(start.get(8..FIXED_BYTES)?.try_into().ok()?) as usize;
    let fine = start.get(..4) == Some(MAGIC) && len <= MAX_HEADER;
    fine.then_some(0..FIXED_BYTES + len)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rh_model::Category;

    /// `(count, start, length)` of recordings that are nothing but a claim.
    fn header(zones: &[(u32, u64, u64)]) -> Vec<u8> {
        let entry = |&(count, at, len): &(u32, u64, u64)| Entry {
            zone: Zone::default(),
            count,
            data: [at, len],
        };
        let header = Header {
            info: InstrumentInfo {
                id: "hostile".into(),
                name: "Hostile".into(),
                category: Category::Keys,
                blurb: String::new(),
                low_key: 0,
                high_key: 127,
                size_mb: 0.0,
                credit: String::new(),
            },
            habits: Habits::default(),
            zones: zones.iter().map(entry).collect(),
        };
        serde_json::to_vec(&header).unwrap()
    }

    fn pack(zones: &[(u32, u64, u64)], room: usize) -> Vec<u8> {
        let json = header(zones);
        let mut file = MAGIC.to_vec();
        file.extend(VERSION.to_le_bytes());
        file.extend((json.len() as u32).to_le_bytes());
        file.extend(json);
        file.resize(file.len() + room, 0);
        file
    }

    fn refusal(zones: &[(u32, u64, u64)], room: usize) -> String {
        Pack::open(pack(zones, room))
            .err()
            .unwrap_or_else(|| panic!("accepted {:?}", &zones[..zones.len().min(4)]))
    }

    #[test]
    fn packs_that_claim_too_much_are_refused_before_anything_is_allocated() {
        let started = std::time::Instant::now();
        assert!(Pack::open(pack(&[(9, 0, 50), (9, 50, 50)], 100)).is_ok());
        // Ten minutes in fifty bytes, and more than there can be.
        assert!(refusal(&[(MAX_FRAMES, 0, 50)], 50).contains("damaged"));
        assert!(refusal(&[(u32::MAX, 0, 50)], 50).contains("damaged"));
        // Each believable, all together two gigabytes.
        let long: Vec<_> = (0..20).map(|i| (MAX_FRAMES, i * 8000, 8000)).collect();
        assert!(refusal(&long, 160_000).contains("1 GB"));
        assert!(Pack::open(pack(&long[..9], 160_000)).is_ok());
        let many: Vec<_> = (0..4001).map(|i| (1, i * 8, 8)).collect();
        assert!(refusal(&many, 40_000).contains("4000 recordings"));
        assert!(Pack::open(pack(&many[1..], 40_000)).is_ok());
        assert!(started.elapsed().as_secs() < 5);
    }

    #[test]
    fn recordings_lie_side_by_side_inside_the_file() {
        for (zones, room) in [
            (vec![(9, 0, 50), (9, 51, 50)], 100),
            (vec![(9, 0, 101)], 100),
            (vec![(9, u64::MAX, 2)], 100),
            (vec![(9, u64::MAX - 1, 1)], 100),
        ] {
            assert!(refusal(&zones, room).contains("cut short"), "{zones:?}");
        }
        for zones in [
            [(9, 0, 50), (9, 49, 50)],
            [(9, 50, 50), (9, 0, 51)],
            [(9, 0, 90), (9, 20, 10)],
            [(9, 10, 50), (9, 10, 50)],
        ] {
            assert!(refusal(&zones, 100).contains("damaged"), "{zones:?}");
        }
    }

    #[test]
    fn a_header_on_its_own_is_checked_too() {
        assert!(Delivery::new(&header(&[(u32::MAX, 0, 9)])).is_err());
        let long = vec![(MAX_FRAMES, 0, 0); 20];
        assert!(Delivery::new(&header(&long)).is_err());
        assert!(Delivery::new(&header(&[(100, 0, 9)])).is_ok());
        let mut huge = pack(&[], 0);
        huge[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(header_range(&huge), None);
        assert!(Pack::open(huge).is_err());
    }

    /// Run explicitly with the downloaded packs before distribution.
    #[test]
    #[ignore]
    fn the_projects_own_packs_are_within_the_limits() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/instruments");
        let mut checked = 0;
        for file in std::fs::read_dir(folder).unwrap() {
            let path = file.unwrap().path();
            if path.extension().is_some_and(|e| e == "rhpack") {
                let pack = Pack::open(std::fs::read(&path).unwrap());
                let pack = pack.unwrap_or_else(|e| panic!("{}: {e}", path.display()));
                assert!(pack.zones() > 0 && pack.decoded_bytes() > 0);
                // Check the FLAC payloads without retaining a whole decoded instrument.
                let mut pcm = Vec::new();
                for index in 0..pack.zones() {
                    pack.decode(index, &mut pcm)
                        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
                }
                checked += 1;
                let mb = pack.decoded_bytes() >> 20;
                println!("{}: {} recordings, {mb} MiB", path.display(), pack.zones());
            }
        }
        assert!(checked > 0, "no instrument packs found in {folder}");
    }
}
