use super::*;
use rh_model::{MotionKind, Shape, SynthParams, VoiceParams};

fn factory(id: &str) -> Patch {
    rh_dsp::find_patch(id).unwrap().clone()
}

/// A plain synth note without room, to change one thing at a time.
fn plain(change: impl FnOnce(&mut SynthParams)) -> Patch {
    let mut p = factory("warm-analog-pad");
    let mut voice = SynthParams {
        spread: 0.0,
        sub: 0.0,
        attack_ms: 5.0,
        sustain: 1.0,
        release_ms: 60.0,
        ..Default::default()
    };
    change(&mut voice);
    p.layers.truncate(1);
    p.layers[0].voice = VoiceParams::Synth(voice);
    p.shape = Shape::default();
    p.motion = MotionKind::None;
    p.macros = [0.5, 0.0, 0.0, 0.0, 0.0, 0.5];
    p
}

#[test]
fn hears_the_shape_of_a_note() {
    let quick = hear(&plain(|_| {}));
    let slow = hear(&plain(|v| v.attack_ms = 600.0));
    assert!(
        quick.attack_ms < 25.0 && slow.attack_ms > 200.0,
        "{quick:?} {slow:?}"
    );
    let plucked = hear(&plain(|v| (v.sustain, v.decay_ms) = (0.0, 300.0)));
    assert!(
        quick.decay_secs > 15.0 && plucked.decay_secs < 1.0,
        "{} {}",
        quick.decay_secs,
        plucked.decay_secs
    );
    let lingering = hear(&plain(|v| v.release_ms = 1500.0));
    assert!(
        quick.release_secs < 0.3 && lingering.release_secs > 0.5,
        "{} {}",
        quick.release_secs,
        lingering.release_secs
    );
}

#[test]
fn hears_colour() {
    let dark = hear(&plain(|v| v.cutoff = 0.3));
    let bright = hear(&plain(|v| v.cutoff = 0.8));
    assert!(dark.brightness_hz * 1.5 < bright.brightness_hz);
    let breath = hear(&plain(|v| v.noise = 0.8));
    assert!(
        breath.noise > bright.noise + 20.0,
        "{} {}",
        breath.noise,
        bright.noise
    );
    let deep = hear(&factory("deep-sub-bass"));
    assert!(deep.low_end > 60.0);
}

#[test]
fn hears_width_and_movement() {
    let still = hear(&plain(|_| {}));
    assert!(still.width < 3.0 && still.movement_db == 0.0, "{still:?}");
    let mut p = plain(|_| {});
    p.motion = MotionKind::Tremolo;
    p.macros[2] = 0.7;
    let pulsing = hear(&p);
    assert!(
        pulsing.movement_db > 2.0 && (2.0..9.0).contains(&pulsing.movement_hz),
        "{pulsing:?}"
    );
    let wide = hear(&plain(|v| v.spread = 0.8));
    assert!(wide.width > 10.0, "{wide:?}");
}

#[test]
fn says_what_changed() {
    let base = hear(&plain(|_| {}));
    assert_eq!(
        (compare(&base, &base).as_str(), audible(&base, &base)),
        ("about the same", false)
    );
    let mut darker = plain(|v| (v.cutoff, v.attack_ms) = (0.3, 400.0));
    darker.gain_db += 0.3;
    let said = compare(&base, &hear(&darker));
    assert!(
        said.contains("darker") && said.contains("slower attack"),
        "{said}"
    );
    let back = compare(&hear(&darker), &base);
    assert!(
        back.contains("brighter") && back.contains("quicker attack"),
        "{back}"
    );
    // A hair's breadth is nothing to report.
    assert!(!audible(&base, &hear(&plain(|v| v.cutoff = 0.555))));
    assert!(compare(
        &base,
        &Heard {
            peak_db: -90.0,
            ..Heard::default()
        }
    )
    .contains("silent"));
}

#[test]
fn describes_in_plain_words() {
    for p in rh_dsp::factory_patches() {
        let text = hear(p).describe();
        assert!(
            text.ends_with('.') && !text.contains("NaN") && !text.contains("  "),
            "{text}"
        );
        assert!(text.len() < 420, "{} is long: {text}", text.len());
    }
}

#[test]
fn new_sounds_are_as_loud_as_the_others() {
    let house = house_loudness(Category::Keys);
    for (id, gain) in [
        ("velvet-room", -12.0),
        ("open-grand", 12.0),
        ("suitcase-soul", f32::NAN),
        ("sunday-organ", 40.0),
    ] {
        let mut p = factory(id);
        p.gain_db = gain;
        // Saturation gives back less than is put in, which levelling has to notice.
        p.macros[1] = 0.6;
        level(&mut p).unwrap();
        let heard = loudness_and_peak(&p);
        let peaks = heard.peak_db > PEAK_LIMIT_DB - 0.6;
        assert!(
            (heard.loudness - house).abs() < 1.5 || peaks,
            "{id}: {heard:?} against {house}"
        );
        assert!(heard.peak_db < 0.0, "{id}: {}", heard.peak_db);
        assert!(p.gain_db.is_finite() && p.gain_db.abs() < 25.0);
    }
    let mut silent = factory("velvet-room");
    silent.layers.iter_mut().for_each(|l| l.level = 0.0);
    assert!(level(&mut silent).unwrap_err().contains("silent"));
}

#[test]
fn measuring_is_repeatable() {
    let p = factory("velvet-strings");
    assert_eq!(hear(&p), hear(&p));
}

#[test]
fn picture_is_small_and_whole() {
    let png = spectrogram(&phrase(&factory("suitcase-soul")));
    assert_eq!(png[..8], [0x89, b'P', b'N', b'G', 13, 10, 26, 10]);
    assert!(
        png.ends_with(&[0xae, 0x42, 0x60, 0x82]),
        "the end mark has a well-known checksum"
    );
    assert!(png.len() < 100_000, "{} bytes", png.len());
    // Width and height.
    assert_eq!(png[16..24], [0, 0, 2, 118, 0, 0, 1, 44]);
}

/// Ears are slow, but nobody should wait for them. Only meaningful with `--release`.
#[test]
fn listening_is_quick() {
    let start = std::time::Instant::now();
    let runs = 4;
    for _ in 0..runs {
        hear(&factory("velvet-room"));
    }
    println!("{:?} per sound", start.elapsed() / runs);
}
