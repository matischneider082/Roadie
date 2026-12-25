//! Naming chords. Runs on the UI thread and may allocate.
//!
//! Every pitch class played is tried as the root against a table of chord shapes. Each candidate
//! has a cost: plain chords are cheap, colourful ones dearer, and a bass note other than the root
//! costs extra. The cheapest name wins, so C E G A is `C6` over a C but `Am7` over an A.

/// A chord quality: its suffix, its intervals above the root, and how far-fetched it is.
struct Quality {
    suffix: &'static str,
    intervals: u16,
    cost: u32,
}

/// Bit set of semitones above the root.
const fn set(intervals: &[u8]) -> u16 {
    let mut bits = 1;
    let mut i = 0;
    while i < intervals.len() {
        bits |= 1 << intervals[i];
        i += 1;
    }
    bits
}

const fn quality(suffix: &'static str, intervals: &[u8], cost: u32) -> Quality {
    Quality {
        suffix,
        intervals: set(intervals),
        cost,
    }
}

/// The chord is not in root position.
const INVERTED: u32 = 4;
/// The bass note is not part of the chord above it, as in `C/D`.
const FOREIGN_BASS: u32 = 5;

/// Shapes with the fifth (and in tall chords the ninth) left out are listed too: guitarists and
/// keyboard players leave them out all the time.
const QUALITIES: [Quality; 62] = [
    quality("5", &[7], 0),
    quality("", &[4, 7], 0),
    quality("m", &[3, 7], 0),
    quality("", &[4], 3),
    quality("m", &[3], 3),
    quality("dim", &[3, 6], 2),
    quality("aug", &[4, 8], 2),
    quality("sus2", &[2, 7], 2),
    quality("sus4", &[5, 7], 2),
    quality("7", &[4, 7, 10], 2),
    quality("7", &[4, 10], 3),
    quality("m7", &[3, 7, 10], 2),
    quality("m7", &[3, 10], 3),
    quality("maj7", &[4, 7, 11], 2),
    quality("maj7", &[4, 11], 3),
    quality("6", &[4, 7, 9], 3),
    quality("m6", &[3, 7, 9], 3),
    quality("mMaj7", &[3, 7, 11], 3),
    quality("mMaj7", &[3, 11], 4),
    quality("m7b5", &[3, 6, 10], 3),
    quality("dim7", &[3, 6, 9], 3),
    quality("add9", &[2, 4, 7], 3),
    quality("add9", &[2, 4], 4),
    quality("madd9", &[2, 3, 7], 3),
    quality("7sus4", &[5, 7, 10], 4),
    quality("7sus4", &[5, 10], 5),
    quality("9", &[2, 4, 7, 10], 4),
    quality("9", &[2, 4, 10], 5),
    quality("m9", &[2, 3, 7, 10], 4),
    quality("m9", &[2, 3, 10], 5),
    quality("maj9", &[2, 4, 7, 11], 4),
    quality("maj9", &[2, 4, 11], 5),
    quality("mMaj9", &[2, 3, 7, 11], 5),
    quality("6/9", &[2, 4, 7, 9], 5),
    quality("6/9", &[2, 4, 9], 6),
    quality("m6/9", &[2, 3, 7, 9], 6),
    quality("add11", &[4, 5, 7], 5),
    quality("madd11", &[3, 5, 7], 5),
    quality("7(no3)", &[7, 10], 5),
    quality("maj7(no3)", &[7, 11], 5),
    quality("7b5", &[4, 6, 10], 5),
    quality("7#5", &[4, 8, 10], 5),
    quality("maj7#5", &[4, 8, 11], 5),
    quality("m11", &[3, 5, 7, 10], 6),
    quality("m11", &[3, 5, 10], 6),
    quality("m11", &[2, 3, 5, 7, 10], 6),
    quality("m11", &[2, 3, 5, 10], 6),
    quality("11", &[2, 5, 7, 10], 6),
    quality("13", &[4, 7, 9, 10], 6),
    quality("13", &[4, 9, 10], 6),
    quality("13", &[2, 4, 7, 9, 10], 6),
    quality("13", &[2, 4, 9, 10], 6),
    quality("m13", &[2, 3, 7, 9, 10], 6),
    quality("maj13", &[2, 4, 7, 9, 11], 6),
    quality("maj13", &[4, 7, 9, 11], 6),
    quality("7b9", &[1, 4, 7, 10], 6),
    quality("7b9", &[1, 4, 10], 7),
    quality("7#9", &[3, 4, 7, 10], 6),
    quality("7#9", &[3, 4, 10], 6),
    quality("7#11", &[4, 6, 7, 10], 6),
    quality("maj7#11", &[4, 6, 7, 11], 6),
    quality("maj7#11", &[4, 6, 11], 6),
];

/// Name the chord these MIDI keys form, e.g. `Am7`, `Cmaj9`, `D/F#`. `None` for fewer than two
/// distinct pitch classes or nothing recognisable.
pub fn chord_name(keys: &[u8]) -> Option<String> {
    let bass = keys.iter().min()? % 12;
    let played = keys.iter().fold(0, |set, key| set | 1 << (key % 12));
    let above_bass = played & !(1 << bass);

    let whole = candidates(played).map(|(root, quality)| {
        let inverted = if root == bass { 0 } else { INVERTED };
        (quality.cost + inverted, root, quality)
    });
    let over_foreign_bass =
        candidates(above_bass).map(|(root, quality)| (quality.cost + FOREIGN_BASS, root, quality));
    let (_, root, quality) = whole
        .chain(over_foreign_bass)
        .min_by_key(|(cost, root, _)| (*cost, (12 + root - bass) % 12))?;

    let name = root_name(root, quality.suffix);
    let mut chord = format!("{name}{}", quality.suffix);
    if root != bass {
        chord.push('/');
        chord.push_str(&bass_name(name, bass));
    }
    Some(chord)
}

/// Every root and quality that is exactly this set of pitch classes.
fn candidates(played: u16) -> impl Iterator<Item = (u8, &'static Quality)> {
    (0..12)
        .filter(move |root| played & (1 << root) != 0)
        .flat_map(move |root| {
            let from_root = (played >> root | played << (12 - root)) & 0xFFF;
            QUALITIES
                .iter()
                .filter(move |quality| quality.intervals == from_root)
                .map(move |quality| (root, quality))
        })
}

/// The usual spelling of a root. Musicians write G#m and G#dim, but Ab.
fn root_name(root: u8, suffix: &str) -> &'static str {
    let minor = suffix.starts_with("dim") || (suffix.starts_with('m') && !suffix.starts_with("ma"));
    if root == 8 && minor {
        return "G#";
    }
    plain_name(root)
}

fn plain_name(pitch: u8) -> &'static str {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B",
    ];
    NAMES[usize::from(pitch % 12)]
}

/// Spell a bass note as a step of the root's scale, so that E has a G# in the bass and C# a G#,
/// while F keeps its Ab. Falls back to the usual name where that would need Cb, E# or worse.
fn bass_name(root: &str, bass: u8) -> String {
    const LETTERS: [(char, u8); 7] = [
        ('C', 0),
        ('D', 2),
        ('E', 4),
        ('F', 5),
        ('G', 7),
        ('A', 9),
        ('B', 11),
    ];
    /// Letters above the root for each interval in semitones.
    const STEPS: [usize; 12] = [0, 1, 1, 2, 2, 3, 4, 4, 5, 5, 6, 6];

    let usual = || plain_name(bass).to_string();
    let Some(root_letter) = LETTERS.iter().position(|(name, _)| root.starts_with(*name)) else {
        return usual();
    };
    let root_pitch = match root.as_bytes().get(1) {
        Some(b'#') => LETTERS[root_letter].1 + 1,
        Some(b'b') => LETTERS[root_letter].1 + 11,
        _ => LETTERS[root_letter].1,
    };
    let interval = usize::from((bass + 24 - root_pitch) % 12);
    let (letter, natural) = LETTERS[(root_letter + STEPS[interval]) % 7];
    let is_natural = LETTERS.iter().any(|(_, pitch)| *pitch == bass);
    match (bass + 12 - natural) % 12 {
        0 => letter.to_string(),
        1 if !is_natural => format!("{letter}#"),
        11 if !is_natural => format!("{letter}b"),
        _ => usual(),
    }
}
