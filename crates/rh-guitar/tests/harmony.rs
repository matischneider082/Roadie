use rh_guitar::harmony::{feedback, lesson, Kind, Lesson, Link, Selection};

const STANDARD: [u8; 6] = [64, 59, 55, 50, 45, 40];

#[test]
fn every_recommended_grip_has_all_the_right_notes_and_a_reachable_fingering() {
    for root in 0..12 {
        for index in 0..lesson(Selection::default(), STANDARD, 0).options.len() {
            let study = Selection {
                root,
                index,
                ..Selection::default()
            };
            let chord = lesson(study, STANDARD, 0);
            assert!(!chord.links.is_empty());
            assert!(!chord.shapes.is_empty(), "{}", chord.title);
            for inversion in 0..chord.tones.len() {
                let study = Selection { inversion, ..study };
                let chord = lesson(study, STANDARD, 0);
                for (shape, grip) in chord.shapes.iter().enumerate() {
                    // When a shape reaches past fret 12 the displayed window follows it.
                    let selected = lesson(Selection { shape, ..study }, STANDARD, 0);
                    let mut keys = Vec::new();
                    let mut fingers = [None; 4];
                    for (string, fret) in grip.frets.iter().enumerate() {
                        let finger = grip.fingers[string];
                        if let Some(fret) = fret {
                            assert!(selected.frets.contains(fret));
                            keys.push(STANDARD[string] + fret);
                        }
                        if fret.unwrap_or(0) == 0 {
                            assert_eq!(finger, 0);
                        } else {
                            assert!((1..=4).contains(&finger));
                            let at = &mut fingers[usize::from(finger - 1)];
                            assert!(at.is_none() || at == fret);
                            *at = *fret;
                        }
                    }
                    assert!(
                        feedback(study, &keys, 0).contains("match"),
                        "{} {grip:?}",
                        chord.title
                    );
                    keys.sort_unstable();
                    assert_eq!(keys, selected.preview);
                    let mut fretted = fingers.into_iter().flatten();
                    if let (Some(low), Some(high)) = (fretted.next(), fretted.next_back()) {
                        assert!(high - low <= 3);
                    }
                }
            }
        }
    }
}

#[test]
fn live_guidance_checks_the_bass_after_transposing_and_allows_doubled_notes() {
    let study = Selection {
        inversion: 1,
        ..Selection::default()
    };
    assert_eq!(feedback(study, &[], 2), "");
    assert!(feedback(study, &[50, 53, 58, 62], 2).contains("match"));
    assert!(feedback(study, &[46, 50, 53], 2).contains("E in the bass"));
    assert!(feedback(study, &[50, 58], 2).contains("G"));
    assert!(feedback(study, &[50, 51, 58], 2).contains("Mute F"));
    let study = Selection {
        kind: Kind::Mode,
        index: 1,
        ..Selection::default()
    };
    assert!(feedback(study, &[63], 0).contains("Eb · degree b3"));
    assert!(feedback(study, &[64], 0).contains("outside"));
}

#[test]
fn every_scale_and_mode_has_a_singable_octave_and_compatible_chords() {
    for kind in [Kind::Mode, Kind::Scale] {
        let mut study = Selection {
            kind,
            ..Selection::default()
        };
        let count = lesson(study, STANDARD, 0).options.len();
        for index in 0..count {
            study.index = index;
            for root in 0..12 {
                study.root = root;
                let scale = lesson(study, STANDARD, 0);
                assert_eq!(scale.preview.first(), Some(&(48 + root)));
                assert_eq!(scale.preview.last(), Some(&(60 + root)));
                assert!(scale.preview.windows(2).all(|pair| pair[0] < pair[1]));
                assert!(!scale.links.is_empty());
                if kind == Kind::Mode {
                    assert_eq!(scale.links.len(), 7);
                }
                for link in scale.links {
                    let chord = lesson(link.target, STANDARD, 0);
                    for tone in chord.tones {
                        assert!(scale.tones.iter().any(|n| n.pitch == tone.pitch));
                    }
                }
            }
        }
    }
}

#[test]
fn spelling_and_substitution_follow_the_interval() {
    let read = |root, index| {
        lesson(
            Selection {
                root,
                index,
                ..Selection::default()
            },
            STANDARD,
            0,
        )
    };
    let dominant = read(7, 2);
    assert_eq!(dominant.title, "G7");
    let substitute = &dominant.links[0];
    assert_eq!(substitute.label, "Db7");
    assert_eq!(lesson(substitute.target, STANDARD, 0).title, "Db7");
    let sharp = read(6, 3);
    assert_eq!(sharp.tones[3].name, "E#");
    assert_eq!(read(0, 13).tones[3].name, "Bbb");
}

#[test]
fn inversion_and_preview_agree_even_when_the_guitar_cannot_play_it() {
    for index in 0..lesson(Selection::default(), STANDARD, 0).options.len() {
        let study = Selection {
            index,
            ..Selection::default()
        };
        for inversion in 0..lesson(study, STANDARD, 0).tones.len() {
            for tuning in [STANDARD, [127; 6]] {
                let chord = lesson(Selection { inversion, ..study }, tuning, 0);
                let bass = chord.tones[inversion].pitch;
                assert_eq!(chord.preview[0] % 12, bass, "{}", chord.title);
                assert!(chord.shapes.iter().all(|s| s.bass == bass));
                for tone in chord.tones {
                    assert!(chord.preview.iter().any(|k| k % 12 == tone.pitch));
                }
            }
        }
    }
}

/// All that there is to learn about, on C.
fn every_lesson() -> Vec<Lesson> {
    let mut all = vec![];
    for kind in [Kind::Chord, Kind::Scale, Kind::Mode] {
        let study = Selection {
            kind,
            ..Selection::default()
        };
        for index in 0..lesson(study, STANDARD, 0).options.len() {
            all.push(lesson(Selection { index, ..study }, STANDARD, 0));
        }
    }
    all
}

#[test]
fn every_chord_to_try_says_what_it_does_first_in_plain_words_and_then_in_a_sentence() {
    const TERMS: [&str; 9] = [
        "triad",
        "tritone",
        "leading",
        "extension",
        "dominant",
        "relative",
        "suspend",
        "resolve",
        "third",
    ];
    for study in every_lesson() {
        for Link { why, about, .. } in &study.links {
            let small = why.to_lowercase();
            assert!(TERMS.iter().all(|term| !small.contains(term)), "{why}");
            // Three of them stand side by side where there is the least room for a lesson.
            assert!(why.len() <= 19 && !why.ends_with('.'), "{why}");
            assert!(about.ends_with('.') && about.len() > why.len(), "{about}");
        }
    }
    let about = |kind, index, link: usize| {
        let study = Selection {
            kind,
            index,
            ..Selection::default()
        };
        let Link { why, about, .. } = &lesson(study, STANDARD, 0).links[link];
        (why.clone(), about.clone())
    };
    let (why, sentence) = about(Kind::Chord, 0, 0);
    assert_eq!(why, "Close, but sadder");
    assert_eq!(
        sentence,
        "The relative minor shares two of the three notes and sounds darker."
    );
    let (why, sentence) = about(Kind::Mode, 5, 2);
    assert_eq!(why, "Degree b3");
    assert_eq!(
        sentence,
        "This chord stands on the flat 3rd of the scale and uses only its notes."
    );
}

#[test]
fn one_hand_plays_a_chord_from_its_lowest_note_whatever_the_strings_are_tuned_to() {
    for root in 0..12 {
        for index in 0..lesson(Selection::default(), STANDARD, 0).options.len() {
            for inversion in 0..5 {
                let study = Selection {
                    root,
                    index,
                    inversion,
                    ..Selection::default()
                };
                let chord = lesson(study, STANDARD, 0);
                let (keys, tones) = (&chord.hand, &chord.tones);
                let what = format!("{}: {keys:?}", chord.title);
                assert_eq!(keys.len(), tones.len(), "{what}");
                assert!(keys.windows(2).all(|pair| pair[0] < pair[1]), "{what}");
                assert!(keys[keys.len() - 1] - keys[0] < 12, "{what}");
                let bass = tones.get(inversion).unwrap_or(&tones[0]);
                assert_eq!(keys[0] % 12, bass.pitch, "{what}");
                assert_eq!(lesson(study, [60; 6], 3).hand, *keys);
            }
        }
    }
    // And a scale is the octave that one hears.
    for study in every_lesson()
        .iter()
        .filter(|study| study.shapes.is_empty())
    {
        assert_eq!(study.hand, study.preview, "{}", study.title);
    }
}

#[test]
fn a_lesson_is_called_as_one_writes_it() {
    let name = |kind, root, index| {
        let study = Selection {
            kind,
            root,
            index,
            ..Selection::default()
        };
        lesson(study, STANDARD, 0).title
    };
    assert_eq!(name(Kind::Chord, 9, 4), "Am7");
    assert_eq!(name(Kind::Scale, 6, 3), "F# minor pentatonic");
    assert_eq!(name(Kind::Scale, 0, 0), "C major");
    // Modes are names.
    assert_eq!(name(Kind::Mode, 10, 1), "Bb Dorian");
}

#[test]
fn lessons_measure_steps_as_the_rest_of_roadie_does() {
    for study in every_lesson() {
        let tip = &study.tip;
        assert!(
            !tip.contains("half step") && !tip.contains("whole step"),
            "{tip}"
        );
    }
}
