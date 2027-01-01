//! The tuner: opens and closes the ear, and has a [`Reading`] ready for every frame.
//!
//! Whether it is open belongs to the session, because a pedal or the frets can open it too. While it is open
//! playing is shown but not heard. The pitch comes from the guitar's own messages, or from a microphone when
//! the player has chosen that; the microphone is only on while the tuner is open.

use super::Studio;
use crate::{
    host::ear::{self, Ear, Input, Report, Trouble},
    theme,
};
use rh_model::Action;
use rh_tuner::{Choice, Reading, Source, Tuner, TunerConfig, SWEETENED};
use std::time::Instant;

/// State of the tuner. Everything the interface needs is on [`Studio`].
pub(super) struct TunerDesk {
    tuner: Tuner,
    /// The tuner counts seconds from here.
    began: Instant,
    reading: Option<Reading>,
    ear: Option<Ear>,
    inputs: Vec<Input>,
    listening: Option<Input>,
    silent: bool,
    trouble: Option<Trouble>,
    /// What it listens to for now instead of what was chosen. See [`Studio::turn_tuner_to`].
    turned: Option<Listening>,
}

/// What the tuner listens to, and which of the audio inputs it would use.
pub type Listening = (Source, Option<String>);

impl Default for TunerDesk {
    fn default() -> Self {
        Self {
            tuner: Tuner::default(),
            began: Instant::now(),
            reading: None,
            ear: None,
            inputs: Vec::new(),
            listening: None,
            silent: false,
            trouble: None,
            turned: None,
        }
    }
}

impl TunerDesk {
    /// Closing an input takes a moment, so it happens elsewhere.
    fn close_ear(&mut self) {
        if let Some(ear) = self.ear.take() {
            let _ = std::thread::Builder::new()
                .name("close-microphone".into())
                .spawn(move || drop(ear));
        }
        (self.listening, self.silent, self.trouble) = (None, false, None);
    }

    fn hear_from_ear(&mut self) {
        let Some(ear) = &mut self.ear else {
            return;
        };
        while let Some(report) = ear.next_report() {
            match report {
                Report::Inputs(inputs) => self.inputs = inputs,
                Report::Listening(input) => {
                    (self.listening, self.trouble) = (Some(input), None);
                }
                Report::Silent(silent) => self.silent = silent,
                Report::Failed(trouble) => {
                    (self.listening, self.trouble) = (None, Some(trouble));
                }
            }
        }
        while let Some((heard, at)) = ear.next_heard() {
            let now = at.saturating_duration_since(self.began).as_secs_f64();
            self.tuner.hear_sound(&heard, now);
        }
    }
}

impl Studio {
    pub fn tuner_is_open(&self) -> bool {
        self.view().tuner
    }

    /// Show the tuner. Playing is not heard until it is closed.
    pub fn open_tuner(&mut self) {
        self.dispatch(Action::SetTuner { open: true });
    }

    pub fn close_tuner(&mut self) {
        self.dispatch(Action::SetTuner { open: false });
    }

    /// What to draw, fresh for this frame. `None` while the tuner is closed.
    pub fn tuner_reading(&self) -> Option<&Reading> {
        self.tuner.reading.as_ref()
    }

    /// Which string to listen for. A string is held until the tuner is closed, and [`Choice::Chromatic`] stays until
    /// it is switched off.
    pub fn tuner_choice(&self) -> Choice {
        self.tuner.tuner.config().choice
    }

    pub fn set_tuner_choice(&mut self, choice: Choice) {
        self.configure_tuner(choice);
    }

    /// What A4 is tuned to, in hertz.
    pub fn tuner_reference(&self) -> f32 {
        self.disk.settings.tuner.reference
    }

    /// Remembered. Brought into [`rh_tuner::REFERENCE_RANGE`].
    pub fn set_tuner_reference(&mut self, hz: f32) {
        let (low, high) = rh_tuner::REFERENCE_RANGE.into_inner();
        if hz.is_finite() {
            self.disk.settings.tuner.reference = hz.clamp(low, high);
        }
    }

    /// Whether some strings are tuned a touch low, so that open chords sound smoother.
    pub fn tuner_is_sweetened(&self) -> bool {
        self.disk.settings.tuner.sweetened
    }

    pub fn set_tuner_sweetened(&mut self, on: bool) {
        self.disk.settings.tuner.sweetened = on;
    }

    /// Where the pitch comes from. What was chosen is remembered, and the guitar at first.
    pub fn tuner_source(&self) -> Source {
        match &self.tuner.turned {
            Some((source, _)) => *source,
            None if self.disk.settings.tuner.microphone => Source::Microphone,
            None => Source::Guitar,
        }
    }

    pub fn set_tuner_source(&mut self, source: Source) {
        if source != self.tuner_source() {
            self.tuner.turned = None;
            self.disk.settings.tuner.microphone = source == Source::Microphone;
            self.tuner.tuner.forget();
        }
    }

    /// Listen to something for now, or to what was chosen again. That one stays what is remembered, also when the app is
    /// closed meanwhile.
    pub fn turn_tuner_to(&mut self, listening: Option<Listening>) {
        if listening != self.tuner.turned {
            self.tuner.turned = listening;
            self.tuner.close_ear();
            self.tuner.tuner.forget();
        }
    }

    // ------------------------------------------------------------ the microphone

    /// Every microphone and audio input. Known once the tuner has listened to one.
    pub fn microphones(&self) -> &[Input] {
        &self.tuner.inputs
    }

    /// The one that is open now.
    pub fn microphone(&self) -> Option<&Input> {
        self.tuner.listening.as_ref()
    }

    /// The [`Input::id`] the player picked, or `None` for the one the system uses.
    pub fn chosen_microphone(&self) -> Option<&str> {
        match &self.tuner.turned {
            Some((_, input)) => input.as_deref(),
            None => self.disk.settings.tuner.input.as_deref(),
        }
    }

    pub fn choose_microphone(&mut self, id: Option<String>) {
        if id.as_deref() != self.chosen_microphone() {
            // Whoever picks another input than the one it has turned to wants it to go on with that.
            if let Some((source, _)) = self.tuner.turned.take() {
                self.disk.settings.tuner.microphone = source == Source::Microphone;
            }
            self.disk.settings.tuner.input = id;
            // The next frame opens the other one.
            self.tuner.close_ear();
        }
    }

    /// Why nothing is heard, ready to show; `None` when all is well.
    pub fn microphone_problem(&self) -> Option<String> {
        let trouble = self.tuner.trouble.map(Trouble::explain);
        trouble.or_else(|| self.tuner.silent.then(|| ear::SILENT.into()))
    }

    /// Whether to offer [`Studio::open_microphone_settings`] next to the problem.
    pub fn microphone_needs_permission(&self) -> bool {
        self.tuner.trouble.is_some_and(Trouble::is_privacy)
    }

    pub fn open_microphone_settings(&mut self) {
        if ear::open_privacy_settings().is_err() {
            self.notify(ear::PRIVACY_PAGE);
        }
    }

    pub fn retry_microphone(&mut self) {
        if let Some(ear) = &self.tuner.ear {
            ear.retry();
        }
    }

    // ------------------------------------------------------------ every frame

    pub(super) fn tune(&mut self) {
        if !self.tuner_is_open() {
            if self.tuner.reading.take().is_some() {
                self.tuner.close_ear();
                if self.tuner_choice() != Choice::Chromatic {
                    self.configure_tuner(Choice::Auto);
                }
            }
            return;
        }
        if self.tuner.reading.is_none() {
            // Another guitar may be in the player's hands since last time.
            self.tuner.tuner.forget();
        }
        self.configure_tuner(self.tuner_choice());
        let microphone = self.tuner_source() == Source::Microphone;
        if microphone && self.tuner.ear.is_none() {
            let wanted = self.chosen_microphone().map(Into::into);
            let ear = Ear::open(wanted, self._wake.waker());
            let (low, high) = self.tuner.tuner.range();
            ear.listen_between(low, high);
            self.tuner.ear = Some(ear);
        } else if !microphone && self.tuner.ear.is_some() {
            self.tuner.close_ear();
        }
        self.tuner.hear_from_ear();
        let now = self.tuner.began.elapsed().as_secs_f64();
        if !microphone {
            self.tuner.tuner.hear_guitar(&self.status, now);
        }
        self.tuner.reading = Some(self.tuner.tuner.reading(now));
        theme::keep_moving(&self.ctx);
    }

    fn configure_tuner(&mut self, choice: Choice) {
        let settings = &self.disk.settings.tuner;
        let config = TunerConfig {
            tuning: self.session.view().input.tuning,
            reference: settings.reference,
            offsets: if settings.sweetened {
                SWEETENED
            } else {
                Default::default()
            },
            choice,
        };
        if config == *self.tuner.tuner.config() {
            return;
        }
        self.tuner.tuner.configure(config);
        if let Some(ear) = &self.tuner.ear {
            let (low, high) = self.tuner.tuner.range();
            ear.listen_between(low, high);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::studio::tests::Bench;
    use rh_model::{EngineStatus, GuitarMode, StringLive};
    use rh_tuner::State;

    #[test]
    fn a_flat_string_is_shown_while_the_tuner_is_open() {
        let mut b = Bench::new("tuner");
        assert!(b.studio().tuner_reading().is_none());
        b.studio().open_tuner();
        b.run(1);
        assert!(b.studio().tuner_is_open());
        assert_eq!(b.studio().tuner_reading().unwrap().state, State::Waiting);
        let mut status = EngineStatus {
            mode: GuitarMode::Mpe,
            mode_known: true,
            ..EngineStatus::default()
        };
        status.strings[4] = StringLive {
            on: true,
            key: 45,
            fret: 0,
            vel: 80,
            bend: -0.2,
            level: 1.0,
        };
        for _ in 0..120 {
            b.studio().status = status;
            b.studio().tune();
            std::thread::sleep(std::time::Duration::from_millis(4));
        }
        let reading = *b.studio().tuner_reading().unwrap();
        assert_eq!((reading.string, reading.state), (5, State::Off));
        assert!(
            (reading.cents + 20.0).abs() < 4.0,
            "{} cents",
            reading.cents
        );
        b.studio().close_tuner();
        b.run(1);
        assert!(b.studio().tuner_reading().is_none());
    }

    #[test]
    fn how_to_tune_is_remembered_but_the_microphone_stays_off() {
        let mut b = Bench::new("tuner-settings");
        b.studio().set_tuner_reference(442.0);
        b.studio().set_tuner_sweetened(true);
        b.studio().set_tuner_source(Source::Microphone);
        b.studio().choose_microphone(Some("no-such-input".into()));
        b.run(3);
        assert!(
            b.studio().tuner.ear.is_none(),
            "only while the tuner is open"
        );
        b.restart();
        assert_eq!(b.studio().tuner_reference(), 442.0);
        assert!(b.studio().tuner_is_sweetened());
        assert_eq!(b.studio().tuner_source(), Source::Microphone);
        assert_eq!(b.studio().chosen_microphone(), Some("no-such-input"));
        b.studio().set_tuner_reference(9000.0);
        assert_eq!(
            b.studio().tuner_reference(),
            *rh_tuner::REFERENCE_RANGE.end()
        );
    }
}
