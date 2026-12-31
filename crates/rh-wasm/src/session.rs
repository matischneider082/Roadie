//! The document layer, called from the page.
//!
//! Functions documented as "session reply" leave two things: the changed parts of the view in the
//! output buffer (see [`crate::delta`]; empty when nothing changed), and commands for the engine,
//! as a JSON array ready for [`rh_engine_commands`](crate::engine::rh_engine_commands).

use crate::delta::ViewTracker;
use crate::engine::read_status;
use crate::io::{json_input, reply, text, with_commands, with_input, BAD_HANDLE};
use crate::Slab;
use rh_model::{Action, EngineCmd, EngineEvent, Patch};
use rh_session::{Made, Session, TrackFiles};
use std::cell::RefCell;

struct SessionHost {
    session: Session,
    tracker: ViewTracker,
    /// The export of separate tracks under way.
    tracks: Option<TrackFiles>,
}

thread_local! {
    static SESSIONS: RefCell<Slab<SessionHost>> = const { RefCell::new(Slab::new()) };
}

fn with_session<R>(
    handle: u32,
    f: impl FnOnce(&mut SessionHost) -> Result<R, String>,
) -> Result<R, String> {
    SESSIONS.with_borrow_mut(|sessions| {
        sessions
            .get(handle)
            .ok_or(BAD_HANDLE.to_string())
            .and_then(f)
    })
}

/// Run `f`, then write its commands and whatever it changed in the view.
fn session_reply(
    handle: u32,
    f: impl FnOnce(&mut Session) -> Result<Vec<EngineCmd>, String>,
) -> i32 {
    with_commands(|commands| {
        reply(|out| {
            with_session(handle, |host| {
                let cmds = f(&mut host.session)?;
                if !cmds.is_empty() {
                    serde_json::to_writer(commands, &cmds).map_err(text)?;
                }
                host.tracker
                    .write_changes(host.session.view(), out)
                    .map_err(text)?;
                Ok(())
            })
        })
    })
}

/// Returns a handle.
#[no_mangle]
pub extern "C" fn rh_session_new() -> u32 {
    let host = SessionHost {
        session: Session::new(),
        tracker: ViewTracker::default(),
        tracks: None,
    };
    SESSIONS.with_borrow_mut(|sessions| sessions.insert(host))
}
#[no_mangle]
pub extern "C" fn rh_session_free(handle: u32) {
    SESSIONS.with_borrow_mut(|sessions| sessions.remove(handle));
}

/// Input: JSON `Action`. Session reply.
#[no_mangle]
pub extern "C" fn rh_session_dispatch(handle: u32, len: usize) -> i32 {
    session_reply(handle, |session| {
        let action: Action = json_input(len)?;
        Ok(session.dispatch(action))
    })
}

/// Run local tools through the document, batching their engine commands and view delta just
/// like a regular dispatch. Returning the events with the delta keeps them in the same run.
#[no_mangle]
pub extern "C" fn rh_session_roadie(
    handle: u32,
    number: u32,
    audio_ready: bool,
    len: usize,
) -> i32 {
    struct Desk<'a> {
        session: &'a mut Session,
        cmds: Vec<EngineCmd>,
    }
    impl rh_ai::roadie::Workstation for Desk<'_> {
        fn session(&self) -> &Session {
            self.session
        }
        fn dispatch(&mut self, action: Action) {
            self.cmds.extend(self.session.dispatch(action));
        }
    }
    with_commands(|commands| {
        reply(|out| {
            let input: String = json_input(len)?;
            with_session(handle, |host| {
                let mut desk = Desk {
                    session: &mut host.session,
                    cmds: vec![],
                };
                let events = rh_ai::roadie::run(&mut desk, number, &input, audio_ready);
                if !desk.cmds.is_empty() {
                    serde_json::to_writer(commands, &desk.cmds).map_err(text)?;
                }
                out.push(b'[');
                serde_json::to_writer(&mut *out, &events).map_err(text)?;
                out.push(b',');
                if !host
                    .tracker
                    .write_changes(host.session.view(), out)
                    .map_err(text)?
                {
                    out.extend_from_slice(b"null");
                }
                out.push(b']');
                Ok(())
            })
        })
    })
}

/// Expected transport state includes commands that have not reached the worklet yet.
#[no_mangle]
pub extern "C" fn rh_session_transport(handle: u32) -> i32 {
    reply(|out| {
        with_session(handle, |host| {
            let session = &host.session;
            serde_json::to_writer(out, &(session.transport_position(), session.is_recording()))
                .map_err(text)
        })
    })
}

/// Validate a single live tool operation against this tab, without changing its document.
#[no_mangle]
pub extern "C" fn rh_session_live_plan(handle: u32, len: usize) -> i32 {
    reply(|out| {
        let op = json_input(len)?;
        with_session(handle, |host| {
            let plan = rh_ai::arrange::plan(&host.session, op)?;
            serde_json::to_writer(out, &plan).map_err(text)
        })
    })
}

/// Apply the edits produced by live_plan, after the page has measured any new sound.
#[no_mangle]
pub extern "C" fn rh_session_live_apply(handle: u32, len: usize) -> i32 {
    session_reply(handle, |session| {
        Ok(session.apply_edits("MCP", json_input(len)?))
    })
}

/// Input: JSON array of `EngineEvent`, as written by `rh_engine_events`. Session reply.
#[no_mangle]
pub extern "C" fn rh_session_events(handle: u32, len: usize) -> i32 {
    session_reply(handle, |session| {
        let events: Vec<EngineEvent> = json_input(len)?;
        Ok(events
            .into_iter()
            .flat_map(|event| session.on_event(event))
            .collect())
    })
}

/// Input: a status block, as written by `rh_engine_status`. Session reply.
#[no_mangle]
pub extern "C" fn rh_session_status(handle: u32, len: usize) -> i32 {
    session_reply(handle, |session| {
        let status = with_input(len, read_status).ok_or("not a status block")?;
        session.on_status(&status);
        Ok(vec![])
    })
}

/// Commands that bring a new engine up to date. Session reply; the first one holds the whole view.
#[no_mangle]
pub extern "C" fn rh_session_full_sync(handle: u32) -> i32 {
    session_reply(handle, |session| Ok(session.full_sync()))
}

/// Input: JSON from [`rh_session_settings`]. Session reply.
#[no_mangle]
pub extern "C" fn rh_session_load_settings(handle: u32, len: usize) -> i32 {
    session_reply(handle, |session| {
        with_input(len, |json| {
            std::str::from_utf8(json).map(|json| session.load_settings(json))
        })
        .map_err(text)
    })
}

/// Input: the id of a recorded instrument that the engine has just been given. Session reply; the
/// commands build the sounds that use it again.
#[no_mangle]
pub extern "C" fn rh_session_refresh_instrument(handle: u32, len: usize) -> i32 {
    session_reply(handle, |session| {
        with_input(len, |id| {
            std::str::from_utf8(id).map(|id| session.refresh_instrument(id))
        })
        .map_err(text)
    })
}
/// Output: a JSON array with the ids of the recorded instruments the song uses, most urgent first.
#[no_mangle]
pub extern "C" fn rh_session_instruments_needed(handle: u32) -> i32 {
    write_bytes(handle, |session| {
        serde_json::to_vec(&session.instruments_needed()).unwrap_or_default()
    })
}

/// Output: input settings, learned controls and own sounds, which belong to the device rather than
/// the song.
#[no_mangle]
pub extern "C" fn rh_session_settings(handle: u32) -> i32 {
    write_bytes(handle, |session| session.settings_json().into_bytes())
}
/// Output: `.roadie.json` text.
#[no_mangle]
pub extern "C" fn rh_session_project_json(handle: u32) -> i32 {
    write_bytes(handle, |session| session.to_json().into_bytes())
}
/// Input: a JSON array with ids of own sounds, empty for all. Output: `.rhsound.json` text.
#[no_mangle]
pub extern "C" fn rh_session_export_sounds(handle: u32, len: usize) -> i32 {
    reply(|out| {
        let ids: Vec<String> = json_input(len)?;
        with_session(handle, |host| {
            *out = host.session.sounds_json(&ids).into_bytes();
            Ok(())
        })
    })
}
/// Output: a Standard MIDI File.
#[no_mangle]
pub extern "C" fn rh_session_export_midi(handle: u32) -> i32 {
    write_bytes(handle, |session| session.export_midi())
}
/// Output: a WAV file of the whole song, or nothing if the song is empty. Slow; run it in a worker.
#[no_mangle]
pub extern "C" fn rh_session_export_wav(handle: u32, sample_rate: u32) -> i32 {
    write_bytes(handle, |session| session.export_wav(sample_rate))
}

/// Begin to make one WAV file for each track that can be heard, of the song as it is now. Output: JSON,
/// `{"folder", "names", "fileBytes"}` or `{"refused"}` with a reason to show the player.
///
/// Then, until `rh_session_track_now` says `null`, call `rh_session_track_make`. See
/// [`rh_session::TrackFiles`].
#[no_mangle]
pub extern "C" fn rh_session_track_files(handle: u32, sample_rate: u32) -> i32 {
    #[derive(serde::Serialize)]
    #[serde(untagged, rename_all_fields = "camelCase")]
    enum Begun<'a> {
        Files {
            folder: &'a str,
            names: Vec<&'a str>,
            file_bytes: u64,
        },
        Not {
            refused: &'a str,
        },
    }
    reply(|out| {
        with_session(handle, |host| {
            host.tracks = None;
            let begun = match host.session.track_files(sample_rate) {
                Ok(files) => {
                    let files = &*host.tracks.insert(files);
                    Begun::Files {
                        folder: files.folder(),
                        names: files.names().collect(),
                        file_bytes: files.file_bytes(),
                    }
                }
                Err(refused) => Begun::Not { refused },
            };
            serde_json::to_writer(out, &begun).map_err(text)
        })
    })
}

/// Output: JSON `TrackNow` about the file that is made next, or `null` when there are no more.
#[no_mangle]
pub extern "C" fn rh_session_track_now(handle: u32) -> i32 {
    reply(|out| {
        with_session(handle, |host| {
            let now = host.tracks.as_ref().and_then(TrackFiles::now);
            serde_json::to_writer(out, &now).map_err(text)
        })
    })
}

/// Output: the next WAV file. Nothing means that a track is too loud and that none of the files so far can
/// be used. Slow; run it in a worker.
#[no_mangle]
pub extern "C" fn rh_session_track_make(handle: u32) -> i32 {
    reply(|out| {
        with_session(handle, |host| {
            let files = host.tracks.as_mut().ok_or("no export has begun")?;
            match files.make(out, || true) {
                Made::File | Made::TooLoud => Ok(()),
                Made::Stopped => Err("every file is made".into()),
            }
        })
    })
}

/// Output: what to tell the player when all files are made.
#[no_mangle]
pub extern "C" fn rh_session_track_summary(handle: u32) -> i32 {
    reply(|out| {
        with_session(handle, |host| {
            let files = host.tracks.take().ok_or("no export has begun")?;
            out.extend_from_slice(files.summary().as_bytes());
            Ok(())
        })
    })
}

fn write_bytes(handle: u32, f: impl FnOnce(&Session) -> Vec<u8>) -> i32 {
    reply(|out| {
        with_session(handle, |host| {
            *out = f(&host.session);
            Ok(())
        })
    })
}

/// Output: the complete `SessionView` as JSON, for tests and debugging.
#[no_mangle]
pub extern "C" fn rh_session_full_view(handle: u32) -> i32 {
    reply(|out| {
        with_session(handle, |host| {
            serde_json::to_writer(out, host.session.view()).map_err(text)
        })
    })
}

/// Output: JSON `Catalog`.
#[no_mangle]
pub extern "C" fn rh_catalog() -> i32 {
    reply(|out| serde_json::to_writer(out, &rh_session::catalog()).map_err(text))
}

/// Input: sound id in UTF-8. Output: JSON `Patch`, or `null` when no factory or song sound matches.
#[no_mangle]
pub extern "C" fn rh_sound(len: usize) -> i32 {
    reply(|out| {
        let patch = with_input(len, |bytes| {
            let id = std::str::from_utf8(bytes).ok()?;
            rh_session::sounds::find(&[], id)
        });
        serde_json::to_writer(out, &patch).map_err(text)
    })
}

/// Input: JSON `Patch`. Output: the same sound with every number in range.
#[no_mangle]
pub extern "C" fn rh_sanitize_sound(len: usize) -> i32 {
    reply(|out| {
        let patch: Patch = json_input(len)?;
        serde_json::to_writer(out, &rh_session::sanitize(patch)).map_err(text)
    })
}

/// See [`rh_session::PREVIEW_TOUCH`].
#[no_mangle]
pub extern "C" fn rh_preview_touch() -> u32 {
    rh_session::PREVIEW_TOUCH
}

/// Input: MIDI keys, one byte each. Output: the chord's name, or nothing.
#[no_mangle]
pub extern "C" fn rh_chord_name(len: usize) -> i32 {
    reply(|out| {
        if let Some(name) = with_input(len, rh_guitar::chord_name) {
            out.extend_from_slice(name.as_bytes());
        }
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn rh_practice(len: usize) -> i32 {
    reply(|out| {
        let (selection, keys, transpose): (_, Vec<u8>, _) = json_input(len)?;
        out.extend_from_slice(rh_guitar::harmony::feedback(selection, &keys, transpose).as_bytes());
        Ok(())
    })
}

/// Output: JSON list of `StyleInfo`, for the Create view.
#[no_mangle]
pub extern "C" fn rh_styles() -> i32 {
    reply(|out| serde_json::to_writer(out, &rh_session::styles()).map_err(text))
}

/// Input: a description in UTF-8. Output: JSON `Understood`.
#[no_mangle]
pub extern "C" fn rh_understand(len: usize) -> i32 {
    reply(|out| {
        let told = with_input(len, |bytes| {
            rh_session::understand(&String::from_utf8_lossy(bytes))
        });
        serde_json::to_writer(out, &told).map_err(text)
    })
}

/// Input: JSON `Brief`. Output: a whole song as JSON `Project`, which `loadProject` opens.
#[no_mangle]
pub extern "C" fn rh_compose(len: usize) -> i32 {
    reply(|out| {
        let brief = json_input(len)?;
        serde_json::to_writer(out, &rh_session::compose(&brief)).map_err(text)
    })
}

/// Reference material is computed on the page, never on the render thread.
#[no_mangle]
pub extern "C" fn rh_lesson(len: usize) -> i32 {
    reply(|out| {
        let (selection, tuning, transpose) = json_input(len)?;
        let lesson = rh_guitar::harmony::lesson(selection, tuning, transpose);
        serde_json::to_writer(out, &lesson).map_err(text)
    })
}

/// Where a key is best played with the current tuning: `string * 256 + fret`, or 0 if nowhere.
#[no_mangle]
pub extern "C" fn rh_place_on_neck(handle: u32, key: u8, near_fret: u8) -> u32 {
    with_session(handle, |host| Ok(host.session.view().input.tuning))
        .ok()
        .and_then(|tuning| rh_guitar::place_on_neck(key, &tuning, near_fret))
        .map_or(0, |(string, fret)| string as u32 * 256 + fret as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::{rh_alloc, rh_commands_len, rh_out_len, rh_out_ptr, FAILED, OK};

    #[test]
    fn unknown_handles_and_bad_json_are_reported_not_fatal() {
        assert_eq!(rh_session_dispatch(99, 0), FAILED);
        assert!(rh_out_len() > 0);
        let handle = rh_session_new();
        assert_eq!(rh_session_dispatch(handle, 0), FAILED);
        assert_eq!(rh_session_status(handle, 3), FAILED);
        assert_eq!(rh_session_full_sync(handle), OK);
    }

    /// Put text into the input buffer and return its length.
    fn input(text: &str) -> usize {
        let at = rh_alloc(text.len());
        // SAFETY: `rh_alloc` made room for this many bytes, and nothing else touches them.
        unsafe { std::ptr::copy_nonoverlapping(text.as_ptr(), at, text.len()) };
        text.len()
    }

    fn output() -> String {
        // SAFETY: the pair describes the output buffer, which stays until the next call.
        let bytes = unsafe { std::slice::from_raw_parts(rh_out_ptr(), rh_out_len()) };
        String::from_utf8(bytes.to_vec()).unwrap()
    }

    #[test]
    fn own_sounds_travel_as_files() {
        let from = rh_session_new();
        let mut patch = rh_session::catalog().patches[0].clone();
        patch.name = "Attic".into();
        patch.gain_db = 99.0;
        let json = serde_json::to_string(&patch).unwrap();
        assert_eq!(rh_sanitize_sound(input(&json)), OK);
        assert!(output().contains("\"gainDb\":24.0"), "{}", output());
        let save = serde_json::to_string(&Action::SaveSound { patch }).unwrap();
        assert_eq!(rh_session_dispatch(from, input(&save)), OK);
        assert!(output().contains("\"mySounds\":[{\"id\":\"my-attic-"));
        assert_eq!(rh_session_export_sounds(from, input("[]")), OK);
        let import = serde_json::to_string(&Action::ImportSounds { json: output() }).unwrap();
        let to = rh_session_new();
        assert_eq!(rh_session_dispatch(to, input(&import)), OK);
        assert!(output().contains("Attic is now in My sounds."));
    }

    #[test]
    fn instruments_are_named_and_refreshed() {
        let handle = rh_session_new();
        let set = r#"{"type":"setSound","track":1,"patch":{"id":"","name":"X","category":"keys",
            "blurb":"","layers":[{"voice":{"type":"sampled","instrument":"grand"},"level":1,
            "transpose":0,"pan":0}],"motion":"none","macros":[0,0,0,0,0,0],"play":{},"gainDb":0}}"#;
        assert_eq!(rh_session_dispatch(handle, input(set)), OK, "{}", output());
        assert_eq!(rh_session_instruments_needed(handle), OK);
        assert_eq!(output(), r#"["grand"]"#);
        assert_eq!(rh_session_refresh_instrument(handle, input("harp")), OK);
        assert_eq!(rh_commands_len(), 0);
        assert_eq!(rh_session_refresh_instrument(handle, input("grand")), OK);
        assert!(rh_commands_len() > 0);
    }

    #[test]
    fn tracks_become_files_one_after_the_other() {
        let handle = rh_session_new();
        assert_eq!(rh_session_track_make(handle), FAILED);
        assert_eq!(rh_session_track_files(handle, 8_000), OK);
        let refused = r#"{"refused":"There is nothing in this song to export yet."}"#;
        assert_eq!(output(), refused);
        assert_eq!(rh_session_track_now(handle), OK);
        assert_eq!(output(), "null");

        let song = r#"{"type":"newProject","template":"slowSoul"}"#;
        assert_eq!(rh_session_dispatch(handle, input(song)), OK);
        assert_eq!(rh_session_track_files(handle, 8_000), OK);
        let begun: serde_json::Value = serde_json::from_str(&output()).unwrap();
        assert_eq!(begun["folder"], "Slow soul tracks");
        let names = begun["names"].as_array().unwrap().clone();
        for (i, name) in names.iter().enumerate() {
            assert_eq!(rh_session_track_now(handle), OK);
            let now: serde_json::Value = serde_json::from_str(&output()).unwrap();
            assert_eq!((&now["number"], &now["file"]), (&(i + 1).into(), name));
            assert!(now["words"].as_str().unwrap().starts_with("Track "));
            assert_eq!(rh_session_track_make(handle), OK);
            assert_eq!(rh_out_len() as u64, begun["fileBytes"].as_u64().unwrap());
        }
        assert_eq!(rh_session_track_now(handle), OK);
        assert_eq!(output(), "null");
        assert_eq!(rh_session_track_summary(handle), OK);
        assert!(output().starts_with(&format!("Made {} audio files.", names.len())));
        assert_eq!(rh_session_track_summary(handle), FAILED, "that was all");
    }

    #[test]
    fn freed_handles_are_reused_and_stale_ones_refused() {
        let first = rh_session_new();
        rh_session_free(first);
        assert_eq!(rh_session_full_sync(first), FAILED);
        assert_eq!(rh_session_new(), first);
    }

    #[test]
    fn sound_lookup_resolves_factory_and_song_tones() {
        assert_eq!(rh_sound(input("soft-electric")), OK);
        let factory: Patch = serde_json::from_str(&output()).unwrap();
        assert_eq!(factory.id, "soft-electric");

        assert_eq!(rh_sound(input("song-001-1")), OK);
        let tone: Patch = serde_json::from_str(&output()).unwrap();
        assert_eq!(tone.id, "song-001-1");
        assert_eq!(tone, *rh_session::songs::tone("song-001-1").unwrap());

        assert_eq!(rh_sound(input("no-such-sound")), OK);
        assert_eq!(output(), "null");
    }
}
