//! Making any sound safe to play, wherever it came from: a slider, a language model, a file.
//!
//! Every number is brought into the range its documentation in `rh_model::patch` promises. Sounds
//! that keep those promises, all factory sounds among them, come back exactly as they were.

use crate::{repair, sounds};
use rh_model::*;

const MAX_BLURB: usize = 160;
const MAX_ID: usize = 64;

/// Bring a sound into the format's ranges. A recorded instrument this version does not know is
/// kept: the closest modelled voice plays until its recordings turn up.
pub fn sanitize(mut patch: Patch) -> Patch {
    patch.id = id(&patch.id);
    patch.name = repair::name(&patch.name, "New sound");
    patch.blurb = repair::line(&patch.blurb, MAX_BLURB);
    patch.layers.truncate(2);
    if patch.layers.is_empty() {
        patch.layers = sounds::pick(patch.category, &[]).layers;
    }
    patch.layers.iter_mut().for_each(layer);
    let is_kit = |l: &Layer| matches!(l.voice, VoiceParams::Drums(_));
    if patch.layers.iter().all(is_kit) {
        // Elsewhere its keys would be transposed like notes.
        patch.category = Category::Drums;
    }
    unit(&mut patch.dirt.amount, Dirt::default().amount);
    unit(&mut patch.dirt.tone, Dirt::default().tone);
    shape(&mut patch.shape);
    for (value, neutral) in patch.macros.iter_mut().zip(NEUTRAL_MACROS) {
        unit(value, neutral);
    }
    play(&mut patch.play);
    fit(&mut patch.gain_db, -60.0, 24.0, 0.0);
    patch
}

/// `value` within `lo..=hi`. What is not a number says nothing, so it becomes `usual`.
fn fit(value: &mut f32, lo: f32, hi: f32, usual: f32) {
    *value = if value.is_finite() {
        value.clamp(lo, hi)
    } else {
        usual
    };
}

fn unit(value: &mut f32, usual: f32) {
    fit(value, 0.0, 1.0, usual);
}

/// Ids are slugs. Anything else is made into one, since ids also become file names.
fn id(text: &str) -> String {
    let fine = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    if text.len() <= MAX_ID && text.chars().all(fine) {
        text.to_owned()
    } else {
        slug(text)
    }
}

/// Lower-case words joined by hyphens, or nothing if there are no letters or digits in `text`.
pub fn slug(text: &str) -> String {
    let words = text
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty());
    let mut out = String::new();
    for word in words {
        if out.len() + word.len() >= MAX_ID {
            break;
        }
        if !out.is_empty() {
            out.push('-');
        }
        out.push_str(&word.to_ascii_lowercase());
    }
    out
}

fn layer(layer: &mut Layer) {
    unit(&mut layer.level, 1.0);
    fit(&mut layer.pan, -1.0, 1.0, 0.0);
    layer.transpose = layer.transpose.clamp(-36, 36);
    voice(&mut layer.voice);
}

/// Confine imported board controls to their playable ranges without changing the selected models.
fn shape(s: &mut Shape) {
    // Recover each invalid value independently so a bad control leaves the rest intact.
    let usual = Shape::default();
    for (value, usual) in [
        (&mut s.low, usual.low),
        (&mut s.mid, usual.mid),
        (&mut s.high, usual.high),
    ] {
        fit(value, -1.0, 1.0, usual);
    }
    fit(&mut s.mid_hz, 200.0, 5000.0, usual.mid_hz);
    // Keep the input threshold finite even for externally supplied projects.
    unit(&mut s.gate, usual.gate);
    unit(&mut s.squash, usual.squash);
    unit(&mut s.room, usual.room);
    unit(&mut s.width, usual.width);
}

fn play(p: &mut PlayStyle) {
    let usual = PlayStyle::default();
    fit(&mut p.glide_ms, 0.0, 2000.0, usual.glide_ms);
    fit(&mut p.velocity_curve, 0.2, 3.0, usual.velocity_curve);
    unit(&mut p.expression, usual.expression);
}

fn voice(voice: &mut VoiceParams) {
    match voice {
        VoiceParams::Live(p) => {
            let usual = LiveParams::default();
            fit(&mut p.gain_db, -24.0, 36.0, usual.gain_db);
            unit(&mut p.gate, usual.gate);
        }
        VoiceParams::Sampled(p) => {
            let usual = SampledParams::default();
            p.instrument = id(&p.instrument);
            unit(&mut p.softness, usual.softness);
            unit(&mut p.swell, usual.swell);
            unit(&mut p.noise, usual.noise);
            unit(&mut p.size, usual.size);
        }
        VoiceParams::Electric(p) => {
            let usual = ElectricParams::default();
            unit(&mut p.bell, usual.bell);
            unit(&mut p.bark, usual.bark);
            unit(&mut p.offset, usual.offset);
            unit(&mut p.felt, usual.felt);
            unit(&mut p.reed, usual.reed);
            seconds(&mut p.decay_secs, usual.decay_secs);
        }
        VoiceParams::Grand(p) => {
            let usual = GrandParams::default();
            unit(&mut p.felt, usual.felt);
            unit(&mut p.noise, usual.noise);
            unit(&mut p.shimmer, usual.shimmer);
            unit(&mut p.width, usual.width);
            seconds(&mut p.decay_secs, usual.decay_secs);
        }
        VoiceParams::Organ(p) => {
            let usual = OrganParams::default();
            p.drawbars = p.drawbars.map(|bar| bar.min(8));
            unit(&mut p.percussion, usual.percussion);
            unit(&mut p.click, usual.click);
            fit(&mut p.attack_ms, 0.0, 4000.0, usual.attack_ms);
        }
        VoiceParams::Plucked(p) => {
            let usual = PluckedParams::default();
            unit(&mut p.pick_position, usual.pick_position);
            unit(&mut p.body, usual.body);
            unit(&mut p.attack, usual.attack);
            // Clamp palm mute to 0..=1 and reset NaN/Inf to 0.
            unit(&mut p.palm_mute, usual.palm_mute);
            seconds(&mut p.decay_secs, usual.decay_secs);
        }
        VoiceParams::Synth(p) => synth(p),
        VoiceParams::Drums(p) => {
            let usual = DrumParams::default();
            unit(&mut p.tune, usual.tune);
            unit(&mut p.damp, usual.damp);
        }
    }
}

fn seconds(value: &mut f32, usual: f32) {
    fit(value, 0.1, 60.0, usual);
}

fn synth(p: &mut SynthParams) {
    let usual = SynthParams::default();
    unit(&mut p.shape, usual.shape);
    unit(&mut p.spread, usual.spread);
    unit(&mut p.sub, usual.sub);
    unit(&mut p.noise, usual.noise);
    unit(&mut p.cutoff, usual.cutoff);
    unit(&mut p.resonance, usual.resonance);
    unit(&mut p.env_amount, usual.env_amount);
    unit(&mut p.sustain, usual.sustain);
    unit(&mut p.vibrato, usual.vibrato);
    fit(&mut p.attack_ms, 0.0, 20_000.0, usual.attack_ms);
    fit(&mut p.decay_ms, 0.0, 20_000.0, usual.decay_ms);
    fit(&mut p.release_ms, 0.0, 20_000.0, usual.release_ms);
    unit(&mut p.drop, usual.drop);
    fit(&mut p.drop_ms, 5.0, 400.0, usual.drop_ms);
    unit(&mut p.glass, usual.glass);
    fit(&mut p.glass_ratio, 0.5, 9.0, usual.glass_ratio);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wrecked(voice: VoiceParams) -> Patch {
        Patch {
            id: "../../Secret File".into(),
            name: " \n".into(),
            category: Category::Keys,
            blurb: "a\nb".into(),
            layers: vec![
                Layer {
                    voice,
                    level: f32::NAN,
                    transpose: 127,
                    pan: -9.0,
                };
                5
            ],
            dirt: Dirt {
                kind: DirtKind::Fuzz,
                amount: 3.0,
                tone: f32::NAN,
            },
            bypass: Default::default(),
            shape: Shape {
                amp: AmpKind::Tape,
                low: 7.0,
                mid: f32::NEG_INFINITY,
                mid_hz: 1.0,
                high: -7.0,
                gate: 2.0,
                squash: 2.0,
                room: -1.0,
                width: f32::NAN,
                ..Shape::default()
            },
            motion: MotionKind::None,
            macros: [2.0, -1.0, f32::NAN, 0.4, 1e30, f32::INFINITY],
            play: PlayStyle {
                mono: true,
                glide_ms: -5.0,
                velocity_curve: 90.0,
                expression: f32::NAN,
            },
            gain_db: 1e9,
        }
    }

    #[test]
    fn factory_sounds_come_back_untouched() {
        for patch in rh_dsp::factory_patches() {
            assert_eq!(&sanitize(patch.clone()), patch);
        }
    }

    #[test]
    fn nonsense_is_brought_into_range() {
        let p = sanitize(wrecked(VoiceParams::Sampled(SampledParams {
            instrument: "Not Yet/Known".into(),
            softness: 3.0,
            swell: f32::NAN,
            noise: f32::NAN,
            size: -1.0,
        })));
        assert_eq!(
            (p.id.as_str(), p.name.as_str()),
            ("secret-file", "New sound")
        );
        assert_eq!(p.blurb, "a b");
        assert_eq!(p.layers.len(), 2);
        let l = &p.layers[0];
        assert_eq!((l.level, l.transpose, l.pan), (1.0, 36, -1.0));
        let VoiceParams::Sampled(s) = &l.voice else {
            panic!("the voice stays what it was")
        };
        assert_eq!(s.instrument, "not-yet-known");
        assert_eq!((s.softness, s.swell, s.noise, s.size), (1.0, 0.0, 0.5, 0.0));
        let shape = Shape {
            amp: AmpKind::Tape,
            low: 1.0,
            mid: 0.0,
            mid_hz: 200.0,
            high: -1.0,
            gate: 1.0,
            squash: 1.0,
            room: 0.0,
            width: 0.5,
            ..Shape::default()
        };
        assert_eq!(p.shape, shape);
        assert_eq!((p.dirt.amount, p.dirt.tone), (1.0, 0.5));
        assert_eq!(p.macros, [1.0, 0.0, 0.3, 0.4, 1.0, 0.5]);
        assert_eq!((p.play.glide_ms, p.play.velocity_curve), (0.0, 3.0));
        assert_eq!((p.play.expression, p.gain_db), (0.0, 24.0));
        assert_eq!(sanitize(p.clone()), p, "once is enough");
    }

    /// Set every number in a sound, however deep, to `value`.
    fn flood(json: &mut serde_json::Value, value: f64) {
        match json {
            serde_json::Value::Number(n) if n.is_f64() => *json = value.into(),
            serde_json::Value::Array(items) => items.iter_mut().for_each(|v| flood(v, value)),
            serde_json::Value::Object(fields) => fields.values_mut().for_each(|v| flood(v, value)),
            _ => {}
        }
    }

    #[test]
    fn no_number_of_any_voice_is_forgotten() {
        let voices = [
            VoiceParams::Sampled(Default::default()),
            VoiceParams::Electric(Default::default()),
            VoiceParams::Grand(Default::default()),
            VoiceParams::Organ(Default::default()),
            VoiceParams::Plucked(Default::default()),
            VoiceParams::Synth(Default::default()),
            VoiceParams::Drums(Default::default()),
            VoiceParams::Live(Default::default()),
        ];
        for voice in voices {
            let healthy = sanitize(wrecked(voice.clone()));
            let mut json = serde_json::to_value(&healthy).unwrap();
            // Far outside every documented range, so a number that survives was never looked at.
            for extreme in [1e7, -1e7] {
                flood(&mut json, extreme);
                let patch: Patch = serde_json::from_value(json.clone()).unwrap();
                let out = serde_json::to_string(&sanitize(patch)).unwrap();
                assert!(!out.contains("10000000"), "{voice:?} kept {extreme}: {out}");
            }
        }
    }

    #[test]
    fn pedals_and_footswitches_stay_as_they_were_set() {
        let mut p = sanitize(wrecked(VoiceParams::Live(LiveParams::default())));
        p.dirt.kind = DirtKind::Distortion;
        p.shape.amp = AmpKind::Modern;
        p.motion = MotionKind::Wah;
        p.bypass = Bypass {
            leveler: true,
            motion: true,
            ..Bypass::default()
        };
        assert_eq!(sanitize(p.clone()), p);
    }

    #[test]
    fn a_drum_kit_is_filed_under_drums() {
        let kit = VoiceParams::Drums(DrumParams::default());
        assert_eq!(sanitize(wrecked(kit)).category, Category::Drums);
        let mut nothing = wrecked(VoiceParams::Grand(GrandParams::default()));
        nothing.layers.clear();
        assert!(!sanitize(nothing).layers.is_empty());
    }

    #[test]
    fn slugs() {
        assert_eq!(slug("Dusty  Tape, take 2!"), "dusty-tape-take-2");
        assert_eq!(slug("\u{1F3B8} \u{96E8}"), "");
        assert!(slug(&"word ".repeat(100)).len() <= MAX_ID);
    }

    // Verify palm_mute boundary clamping and NaN/Inf resets match Section 1.
    #[test]
    fn palm_mute_boundaries_and_nonfinite_reset() {
        let cases = [
            (-0.2, 0.0),
            (0.0, 0.0),
            (0.4, 0.4),
            (1.0, 1.0),
            (1.2, 1.0),
            (f32::NAN, 0.0),
            (f32::INFINITY, 0.0),
            (f32::NEG_INFINITY, 0.0),
        ];
        for (given, expected) in cases {
            let mut p = wrecked(VoiceParams::Plucked(PluckedParams {
                palm_mute: given,
                pickup: PickupKind::HumbuckerBridge,
                ..PluckedParams::default()
            }));
            p.shape.amp = AmpKind::Plexi;
            p.shape.cab = CabKind::Cab4x12Vintage;
            p.shape.mic = MicKind::Ribbon121;
            let clean = sanitize(p);
            let VoiceParams::Plucked(plucked) = clean.layers[0].voice else {
                panic!("expected plucked voice");
            };
            assert_eq!(plucked.palm_mute, expected, "input {given}");
            assert_eq!(plucked.pickup, PickupKind::HumbuckerBridge);
            assert_eq!(
                (clean.shape.amp, clean.shape.cab, clean.shape.mic),
                (AmpKind::Plexi, CabKind::Cab4x12Vintage, MicKind::Ribbon121)
            );
        }
    }

    // Verify pre-change projects load with defaults, Matched stays Matched, and hidden mics survive Direct/bypass/undo.
    #[test]
    fn cab_mic_and_legacy_project_compatibility() {
        let mut session = crate::Session::new();
        let track = session.view().armed.unwrap();
        let mut original = session.view().project.tracks[0].patch.clone();
        original.layers[0].voice = VoiceParams::Plucked(PluckedParams::default());

        // Simulate a pre-change project JSON lacking cab, mic, pickup, and palmMute.
        let mut project_json = serde_json::to_value(&session.view().project).unwrap();
        let shape_obj = project_json["tracks"][0]["patch"]["shape"]
            .as_object_mut()
            .unwrap();
        shape_obj.remove("cab");
        shape_obj.remove("mic");
        let voice_obj = project_json["tracks"][0]["patch"]["layers"][0]["voice"]
            .as_object_mut()
            .unwrap();
        voice_obj.remove("pickup");
        voice_obj.remove("palmMute");
        let loaded: Project = serde_json::from_value(project_json).unwrap();
        assert_eq!(loaded.tracks[0].patch.shape.cab, CabKind::Matched);
        assert_eq!(loaded.tracks[0].patch.shape.mic, MicKind::Dynamic57);

        // Switching heads while Matched must retain the literal Matched selection.
        let mut switched = original.clone();
        switched.shape.amp = AmpKind::California;
        switched.shape.cab = CabKind::Matched;
        let _ = session.dispatch(Action::SetSound {
            track,
            patch: switched.clone(),
        });
        let _ = session.dispatch(Action::EndGesture);
        assert_eq!(
            session.view().project.tracks[0].patch.shape.cab,
            CabKind::Matched
        );

        // Explicit cab and hidden mic survive Direct, amp bypass, and undo.
        let mut with_mic = switched.clone();
        with_mic.shape.cab = CabKind::Cab4x12Green;
        with_mic.shape.mic = MicKind::RoomMic;
        let _ = session.dispatch(Action::SetSound {
            track,
            patch: with_mic.clone(),
        });
        let _ = session.dispatch(Action::EndGesture);

        let mut direct = with_mic.clone();
        direct.shape.cab = CabKind::Direct;
        direct.bypass.amp = true;
        let _ = session.dispatch(Action::SetSound {
            track,
            patch: direct.clone(),
        });
        let _ = session.dispatch(Action::EndGesture);
        let now = &session.view().project.tracks[0].patch;
        assert_eq!(
            (now.shape.cab, now.shape.mic, now.bypass.amp),
            (CabKind::Direct, MicKind::RoomMic, true)
        );

        let _ = session.dispatch(Action::Undo);
        let undone = &session.view().project.tracks[0].patch;
        assert_eq!(
            (undone.shape.cab, undone.shape.mic, undone.bypass.amp),
            (CabKind::Cab4x12Green, MicKind::RoomMic, false)
        );
    }
}
