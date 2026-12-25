//! Chord names for the shapes guitarists and keyboard players use.

use rh_guitar::chord_name;

const OPEN: [u8; 6] = [40, 45, 50, 55, 59, 64];

/// Keys of a shape written the usual way, low E first: `x32010`, or with dots for high frets,
/// `10.12.12.10.x.x`.
fn keys(shape: &str) -> Vec<u8> {
    let frets: Vec<&str> = if shape.contains('.') {
        shape.split('.').collect()
    } else {
        shape.split("").filter(|fret| !fret.is_empty()).collect()
    };
    assert_eq!(frets.len(), 6, "{shape}");
    frets
        .iter()
        .zip(OPEN)
        .filter(|(fret, _)| **fret != "x")
        .map(|(fret, open)| open + fret.parse::<u8>().unwrap())
        .collect()
}

/// Shape, name. From the first chords anyone learns to the ones soul players live on.
const SHAPES: [(&str, &str); 98] = [
    // Open chords
    ("022100", "E"),
    ("022000", "Em"),
    ("020100", "E7"),
    ("022030", "Em7"),
    ("020000", "Em7"),
    ("021100", "Emaj7"),
    ("022200", "Esus4"),
    ("020200", "E7sus4"),
    ("x02220", "A"),
    ("x02210", "Am"),
    ("x02020", "A7"),
    ("x02010", "Am7"),
    ("x02120", "Amaj7"),
    ("x02200", "Asus2"),
    ("x02230", "Asus4"),
    ("x02110", "AmMaj7"),
    ("x02212", "Am6"),
    ("x02222", "A6"),
    ("xx0232", "D"),
    ("xx0231", "Dm"),
    ("xx0212", "D7"),
    ("xx0211", "Dm7"),
    ("xx0222", "Dmaj7"),
    ("xx0230", "Dsus2"),
    ("xx0233", "Dsus4"),
    ("xx0202", "D6"),
    ("xx0201", "Dm6"),
    ("xx0112", "D7b5"),
    ("xx0111", "Dm7b5"),
    ("xx0101", "Ddim7"),
    ("x32010", "C"),
    ("x32310", "C7"),
    ("x32000", "Cmaj7"),
    ("x32030", "Cadd9"),
    ("x32213", "C6"),
    ("320003", "G"),
    ("320001", "G7"),
    ("320002", "Gmaj7"),
    ("320000", "G6"),
    ("x21202", "B7"),
    ("xx3211", "F"),
    ("xx3210", "Fmaj7"),
    ("000000", "Em11"),
    // Another note in the bass
    ("200232", "D/F#"),
    ("x00232", "D/A"),
    ("x20033", "G/B"),
    ("032010", "C/E"),
    ("xx2010", "C/E"),
    ("332010", "C/G"),
    ("402220", "A/G#"),
    ("302210", "Am/G"),
    ("422100", "E/G#"),
    ("3x0232", "D/G"),
    // Barre and movable shapes
    ("133211", "F"),
    ("133111", "Fm"),
    ("131211", "F7"),
    ("131111", "Fm7"),
    ("244322", "F#"),
    ("244222", "F#m"),
    ("355433", "G"),
    ("466544", "Ab"),
    ("466444", "G#m"),
    ("577655", "A"),
    ("577555", "Am"),
    ("575555", "Am7"),
    ("x13331", "Bb"),
    ("x13321", "Bbm"),
    ("x13131", "Bb7"),
    ("x13121", "Bbm7"),
    ("x13231", "Bbmaj7"),
    ("x24442", "B"),
    ("x24432", "Bm"),
    ("x46664", "C#"),
    ("x46654", "C#m"),
    ("x68886", "Eb"),
    ("x68876", "Ebm"),
    ("x2323x", "Bm7b5"),
    ("x3424x", "Cdim7"),
    ("4x343x", "G#dim7"),
    ("x3211x", "Caug"),
    // Jazz and soul voicings, mostly without the fifth
    ("x3233x", "C9"),
    ("x32333", "C9"),
    ("x3133x", "Cm9"),
    ("x3243x", "Cmaj9"),
    ("x3223x", "C6/9"),
    ("x3234x", "C7#9"),
    ("x3232x", "C7b9"),
    ("x35363", "C7sus4"),
    ("x33333", "C11"),
    ("5x5533", "Am11"),
    ("3x3455", "G13"),
    ("8.x.8.9.10.x", "C13"),
    ("8x899x", "C7#5"),
    ("3x443x", "Gmaj7"),
    ("3x333x", "Gm7"),
    // Power chords
    ("022xxx", "E5"),
    ("x355xx", "C5"),
    ("33xxxx", "C5/G"),
];

#[test]
fn guitar_shapes() {
    for (shape, expected) in SHAPES {
        assert_eq!(
            chord_name(&keys(shape)).as_deref(),
            Some(expected),
            "{shape}"
        );
    }
}

#[test]
fn the_bass_note_decides_between_names_for_the_same_notes() {
    for (keys, expected) in [
        ([48, 52, 55, 57], "C6"),
        ([45, 48, 52, 55], "Am7"),
        ([50, 53, 57, 59], "Dm6"),
        ([47, 50, 53, 57], "Bm7b5"),
        ([52, 55, 57, 60], "Am7/E"),
        ([48, 50, 55, 67], "Csus2"),
        ([43, 48, 50, 55], "Gsus4"),
        ([48, 52, 56, 60], "Caug"),
        ([52, 56, 60, 64], "Eaug"),
    ] {
        assert_eq!(chord_name(&keys).as_deref(), Some(expected), "{keys:?}");
    }
}

#[test]
fn keyboard_voicings_over_a_bass() {
    for (keys, expected) in [
        (&[36, 58, 62, 65, 69][..], "Bbmaj7/C"),
        (&[43, 60, 65, 69], "F/G"),
        (&[41, 57, 60, 64, 67], "Fmaj9"),
        (&[38, 60, 65, 69, 76], "Dm9"),
        (&[36, 55, 58, 62, 64, 69], "C13"),
        (&[41, 56, 60, 63, 67], "Fm9"),
        (&[43, 58, 62, 65, 69, 72], "Gm11"),
        (&[48, 50, 52, 55], "Cadd9"),
        (&[48, 50, 51, 55], "Cmadd9"),
        (&[48, 52, 54, 55, 59], "Cmaj7#11"),
    ] {
        assert_eq!(chord_name(keys).as_deref(), Some(expected), "{keys:?}");
    }
}

#[test]
fn bass_notes_are_spelled_to_fit_the_chord() {
    for (keys, expected) in [
        ([44, 49, 52], "C#m/G#"),
        ([51, 54, 59], "B/D#"),
        ([46, 49, 54], "F#/A#"),
        ([49, 52, 57], "A/C#"),
        ([44, 48, 53], "Fm/Ab"),
        ([48, 51, 56], "Ab/C"),
        ([51, 55, 60], "Cm/Eb"),
        ([50, 53, 58], "Bb/D"),
    ] {
        assert_eq!(chord_name(&keys).as_deref(), Some(expected), "{keys:?}");
    }
    assert_eq!(chord_name(&[46, 48, 52, 55]).as_deref(), Some("C/Bb"));
    assert_eq!(chord_name(&[51, 53, 57, 60]).as_deref(), Some("F/Eb"));
}

#[test]
fn order_and_doublings_do_not_matter() {
    let shape = keys("x32010");
    let mut shuffled = shape.clone();
    shuffled.reverse();
    shuffled.extend(shape.iter().map(|key| key + 12));
    assert_eq!(chord_name(&shuffled).as_deref(), Some("C"));
}

#[test]
fn not_everything_is_a_chord() {
    for keys in [
        &[][..],
        &[60],
        &[48, 60, 72],
        &[60, 61],
        &[60, 66],
        &[60, 61, 62, 63, 64, 65],
    ] {
        assert_eq!(chord_name(keys), None, "{keys:?}");
    }
    let everything: Vec<u8> = (0..=255).collect();
    assert_eq!(chord_name(&everything), None);
}
