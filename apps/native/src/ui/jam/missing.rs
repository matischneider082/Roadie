//! Cloudflare's program is not on this computer, and Roadie does not fetch it on this system: three steps to it for
//! somebody who has never opened a terminal.

use super::{invite::answers, seen::Deed, SessionPanel};
use crate::{
    studio::jam::{LinkKind, Trouble},
    theme::{self, size},
    ui::{
        ai::parts::{hint, paragraph, trouble},
        widgets::{line, Button},
    },
};
use eframe::egui::{vec2, Align2, OpenUrl, Rect, Ui};

/// What the host says when it is missing. Its advice is for people who install programs by typing.
pub(super) const TEXT: &str = "Cloudflare's program is not on this computer.";

/// A file from Cloudflare that installs the program when it is opened.
pub(super) struct Way {
    pub file: &'static str,
    then: &'static str,
    /// What somebody does for whom it is not, or empty.
    others: &'static str,
}

const PACKAGE: &str = "Open the file, then choose Install.";
const INSTALLER: &str = "Open the file and follow its steps.";
const OTHER_LINUX: &str =
    "The file is for Ubuntu, Debian and Mint. Elsewhere, install cloudflared like your other programs.";

pub(super) static WAYS: [Way; 4] = [
    Way {
        file: "https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-linux-amd64.deb",
        then: PACKAGE,
        others: OTHER_LINUX,
    },
    Way {
        file: "https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-linux-arm64.deb",
        then: PACKAGE,
        others: OTHER_LINUX,
    },
    Way {
        file: "https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-amd64.pkg",
        then: INSTALLER,
        others: "",
    },
    Way {
        file: "https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-arm64.pkg",
        then: INSTALLER,
        others: "",
    },
];

impl Way {
    /// For this computer.
    fn here() -> &'static Self {
        let mac = 2 * usize::from(cfg!(target_os = "macos"));
        &WAYS[mac + usize::from(cfg!(target_arch = "aarch64"))]
    }
}

/// Whether this is what is wrong.
pub(super) fn is(why: &Trouble) -> bool {
    why.text == TEXT
}

impl SessionPanel {
    /// Shown in place of the trouble. `ends` as in [`SessionPanel::link`].
    pub(super) fn missing(
        &mut self,
        ui: &mut Ui,
        kind: LinkKind,
        ends: bool,
        deeds: &mut Vec<Deed>,
    ) {
        let way = Way::here();
        trouble(ui, TEXT);
        ui.add_space(8.0);
        hint(ui, "The Same Wi-Fi link works without it.");
        ui.add_space(12.0);
        // What comes next is filled: the file first, then another try.
        let filled = |button: Button<'static>, next: bool| {
            if next {
                button.answer()
            } else {
                button.second()
            }
        };
        let get = filled(Button::new("Download the program"), !self.downloaded);
        let size = get.size(ui);
        let place = step(ui, "1", size.y);
        if get.at(ui, Rect::from_min_size(place.min, size)).clicked() {
            ui.ctx().open_url(OpenUrl::new_tab(way.file));
            self.downloaded = true;
        }
        ui.add_space(8.0);
        for (number, words) in [("2", way.then), ("3", "Come back and tap Try again.")] {
            let place = step(ui, number, 28.0);
            let font = theme::text(size::DENSE);
            let words = paragraph(ui, words, font, theme::IVORY, place.width());
            let corner = place.left_center() - vec2(0.0, words.size().y / 2.0);
            ui.painter().galley(corner, words, theme::IVORY);
        }
        ui.add_space(14.0);
        let no = (!ends).then_some("Cancel");
        match answers(ui, no, filled(Button::new("Try again"), self.downloaded)) {
            Some(true) => deeds.push(Deed::Help(kind)),
            Some(false) => deeds.push(Deed::Stop(kind)),
            None => {}
        }
        if !way.others.is_empty() {
            ui.add_space(12.0);
            hint(ui, way.others);
        }
    }
}

/// A numbered line. Returns the place after the number.
fn step(ui: &mut Ui, number: &str, height: f32) -> Rect {
    const INDENT: f32 = 28.0;
    let (_, row) = ui.allocate_space(vec2(ui.available_width(), height));
    let font = theme::label(size::LABEL);
    let at = row.left_center();
    let left = Align2::LEFT_CENTER;
    line(ui.painter(), at, left, number, &font, theme::QUIET, INDENT);
    row.with_min_x(row.left() + INDENT)
}
