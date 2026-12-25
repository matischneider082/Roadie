//! The tuner's switch. Listening and drawing happen in `rh-tuner` and the apps.
//!
//! While it is open the engine shows what is played but neither sounds nor reports it. It closes by
//! itself when a recording starts or another song is opened, so that nobody plays into silence.

use crate::Session;
use rh_model::*;

impl Session {
    pub(crate) fn set_tuner(&mut self, open: bool) -> Vec<EngineCmd> {
        if open && self.transport.recording() {
            // It would leave a hole in the take.
            self.view.notice = Some("Finish recording before tuning.".into());
            return vec![];
        }
        if self.view.tuner == open {
            return vec![];
        }
        self.view.tuner = open;
        vec![EngineCmd::SetTuner { on: open }]
    }

    pub(crate) fn close_tuner(&mut self) -> Option<EngineCmd> {
        std::mem::take(&mut self.view.tuner).then_some(EngineCmd::SetTuner { on: false })
    }
}
