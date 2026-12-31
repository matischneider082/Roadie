//! AI apps that change sounds by themselves: the switch, who is here, what they did, and how to set each one up.

use super::{
    parts::{aloud, hint, say, say_as, step, takes_over, title, trouble, Chips, INDENT},
    seen::{Change, Deed, Seen},
    AskPanel,
};
use crate::{
    host::agent::SWITCH,
    studio::{agents::SetUp, Studio},
    theme::{self, size},
    ui::{
        songs::ago,
        widgets::{form, line, paint::lamp, switch, Button, Icon},
    },
};
use eframe::egui::{
    accesskit::Role, pos2, text::LayoutJob, vec2, Align2, FontFamily, FontId, Rect, Response, Ui,
};
use std::{path::Path, time::Duration};

/// What this page remembers.
#[derive(Default)]
pub(super) struct Guide {
    /// Read from the disk once each time the page is shown.
    pub(super) set_ups: Vec<SetUp>,
    pub(super) app: usize,
    /// When something was copied, to say so for a moment.
    copied: Option<f64>,
    /// Whether the settings file of the chosen app exists, and when to look again.
    there: (bool, f64),
    /// Whether the settings of the chosen app could be changed, once that was asked for.
    pub(super) connected: Option<bool>,
    /// An app that tried to get in while the switch was off.
    pub(super) knocked: Option<String>,
}

impl AskPanel {
    pub(super) fn apps_page(
        &mut self,
        ui: &mut Ui,
        seen: &Seen,
        studio: &Studio,
        deeds: &mut Vec<Deed>,
    ) {
        if self.guide.set_ups.is_empty() {
            self.guide.set_ups = studio.agent_set_ups();
        }
        let apps = &seen.apps;
        if apps.allowed {
            self.guide.knocked = None;
        }
        if let Some(name) = &self.guide.knocked {
            trouble(
                ui,
                &format!("{name} wants to connect. Switch this on to let it in."),
            );
            ui.add_space(12.0);
        }
        // As much as the AI apps really can do; see `Desk::run` in studio/agents.rs.
        let about = "While you talk to them, they can change sounds, tempo and drummers here, read and change your \
                     notes, write parts on new tracks, start the song, and keep, rename or delete your own \
                     sounds. You are told about every change and can take back the last one here.";
        if let Some(on) = switch(ui, SWITCH, about, apps.allowed) {
            deeds.push(Deed::Allow(on));
        }
        if let Some(why) = apps.failed {
            ui.add_space(12.0);
            trouble(ui, why);
        }
        if apps.allowed {
            ui.add_space(16.0);
            who_is_here(ui, seen, deeds);
            changes(ui, &seen.apps.changes, deeds);
        }
        ui.add_space(20.0);
        self.steps(ui, deeds);
    }

    fn steps(&mut self, ui: &mut Ui, deeds: &mut Vec<Deed>) {
        title(ui, "Set up your AI app");
        ui.add_space(size::GAP);
        let guide = &mut self.guide;
        let names: Vec<&str> = guide.set_ups.iter().map(|s| s.app).collect();
        let chips = Chips::new(ui, &names, ui.cursor().min, ui.available_width());
        ui.allocate_space(vec2(ui.available_width(), chips.height));
        for (i, (name, place)) in names.iter().zip(&chips.places).enumerate() {
            let button = Button::new(name).open(i == guide.app);
            if button.at(ui, *place).clicked() {
                (guide.app, guide.copied, guide.there, guide.connected) =
                    (i, None, (false, 0.0), None);
            }
        }
        let Some(set_up) = guide.set_ups.get(guide.app) else {
            return;
        };
        let now = ui.input(|i| i.time);
        if now >= guide.there.1 {
            // The player may be making it right now.
            let there = set_up.file.as_ref().is_some_and(|f| f.is_file());
            guide.there = (there, now + 2.0);
        }
        ui.add_space(14.0);
        if let Some(file) = &set_up.file {
            automatically(ui, set_up, file, guide.connected, deeds);
            if guide.connected == Some(true) {
                return;
            }
            ui.add_space(20.0);
            title(ui, "Or by hand");
            ui.add_space(size::GAP);
        }
        for (i, words) in set_up.steps.iter().enumerate() {
            step(ui, &(i + 1).to_string(), words, theme::text(size::LABEL));
            if words.starts_with("Paste this") {
                // The page waits for this wherever a button cannot do it.
                let waits = set_up.file.is_none() || guide.connected == Some(false);
                copy_buttons(ui, set_up, waits, guide.there.0, &mut guide.copied, deeds);
                copy_text(ui, &set_up.copy);
            }
            ui.add_space(12.0);
        }
    }
}

/// Everything with one button, and how that went.
fn automatically(
    ui: &mut Ui,
    set_up: &SetUp,
    file: &Path,
    connected: Option<bool>,
    deeds: &mut Vec<Deed>,
) {
    let button = Button::new("Connect automatically");
    let button = match connected {
        None => button.answer(),
        Some(_) => button,
    };
    if button.under(ui).clicked() {
        deeds.push(Deed::ConnectMcp(file.to_owned(), set_up.copy.clone()));
    }
    ui.add_space(size::GAP);
    let app = set_up.app;
    match connected {
        None => {
            hint(ui, &format!("Roadie adds itself to the settings of {app}."));
        }
        Some(true) => {
            let last = set_up.steps.last().map_or("", String::as_str);
            let words = format!("Roadie is in the settings of {app} now. {last}");
            say_as(
                ui,
                Role::Status,
                &words,
                theme::text(size::LABEL),
                theme::IVORY,
            );
        }
        Some(false) => trouble(
            ui,
            "Roadie could not change the settings of that app. Follow the steps below instead.",
        ),
    }
}

fn who_is_here(ui: &mut Ui, seen: &Seen, deeds: &mut Vec<Deed>) {
    // The minutes go on.
    ui.ctx().request_repaint_after_secs(20.0);
    title(ui, "Connected now");
    ui.add_space(4.0);
    if seen.apps.here.is_empty() {
        hint(
            ui,
            "Nobody yet. Set up your AI app as shown below, then ask it for a sound.",
        );
    }
    for (name, time) in &seen.apps.here {
        if somebody(ui, name, *time) {
            deeds.push(match time {
                Some(_) => Deed::SendAway((*name).into()),
                None => Deed::LetInAgain((*name).into()),
            });
        }
    }
}

fn since(time: Duration) -> String {
    match time.as_secs() / 60 {
        0 => "Just came".into(),
        1 => "For a minute".into(),
        n @ 2..=59 => format!("For {n} minutes"),
        n if n < 120 => "For an hour".into(),
        n => format!("For {} hours", n / 60),
    }
}

/// An AI app, with a lamp while it can do something here, and the button that changes that. `time`: how long it has been
/// connected, or `None` when it was sent away. Returns whether the button was tapped.
fn somebody(ui: &mut Ui, name: &str, time: Option<Duration>) -> bool {
    let row = form::row(ui, 56.0);
    let (word, ink, label, says) = match time {
        Some(time) => (
            since(time),
            theme::IVORY,
            "Send away",
            format!("Send {name} away"),
        ),
        None => (
            "Sent away".into(),
            theme::QUIET,
            "Let in again",
            format!("Let {name} in again"),
        ),
    };
    let button = Button::new(label).says(&says).tag(name);
    let button = at_the_end(ui, row, button);
    takes_over(ui, &format!("AI app {name}"), &button);
    let painter = ui.painter();
    let (left, y, side) = (row.left(), row.center().y, Align2::LEFT_CENTER);
    let room = button.rect.left() - left;
    let above = pos2(left, y - 11.0);
    lamp(painter, above - vec2(13.0, 0.0), time.is_some(), 1.0);
    let font = theme::medium(size::LABEL);
    let who = line(painter, above, side, name, &font, ink, room);
    let (below, font) = (pos2(left, y + 11.0), theme::text(size::BODY));
    let how = line(painter, below, side, &word, &font, theme::QUIET, room);
    let (place, words) = (who.union(how), format!("{name}. {word}"));
    aloud(ui, place, name, Role::Label, &words);
    button.clicked()
}

/// A button whose words end where the lines of the page do.
fn at_the_end(ui: &Ui, row: Rect, button: Button) -> Response {
    let corner = pos2(row.right() + Button::AIR, row.center().y);
    let place = Align2::RIGHT_CENTER.anchor_size(corner, button.size(ui));
    button.at(ui, place)
}

fn changes(ui: &mut Ui, all: &[Change], deeds: &mut Vec<Deed>) {
    if all.is_empty() {
        return;
    }
    ui.add_space(12.0);
    title(
        ui,
        match all.len() {
            1 => "Last change",
            _ => "Last changes",
        },
    );
    for (i, change) in all.iter().enumerate() {
        ui.add_space(4.0);
        say(ui, change.text, theme::text(size::LABEL), theme::IVORY);
        let when = ago(change.ago);
        let Some(place) = change.back else {
            hint(ui, &when);
            ui.add_space(size::GAP);
            continue;
        };
        let row = form::row(ui, size::TOUCH);
        let says = format!("Take it back: {}", change.text);
        let button = Button::new("Take it back").icon(Icon::Undo).icon_size(20.0);
        let button = at_the_end(ui, row, button.says(&says).tag(place));
        takes_over(ui, &format!("change {i}"), &button);
        if button.clicked() {
            deeds.push(Deed::TakeBack(place));
        }
        let (at, side) = (row.left_center(), Align2::LEFT_CENTER);
        let (font, room) = (theme::text(size::BODY), button.rect.left() - row.left());
        let said = line(ui.painter(), at, side, &when, &font, theme::QUIET, room);
        aloud(ui, said, &says, Role::Label, &when);
    }
}

/// Exactly what has to be pasted, in the letters of a terminal and as far in as the words of the step.
fn copy_text(ui: &mut Ui, text: &str) {
    ui.add_space(size::GAP);
    let width = ui.available_width();
    let font = FontId::new(size::SMALL, FontFamily::Monospace);
    let job = LayoutJob::simple(text.into(), font, theme::QUIET, width - INDENT);
    let galley = ui.painter().layout_job(job);
    let (_, rect) = ui.allocate_space(vec2(width, galley.size().y + 6.0));
    ui.painter()
        .galley(rect.min + vec2(INDENT, 3.0), galley, theme::QUIET);
}

/// Above the text, so that nobody has to look for them. `waits`: this is what the page waits for. `there`: the settings
/// file exists.
fn copy_buttons(
    ui: &mut Ui,
    set_up: &SetUp,
    waits: bool,
    there: bool,
    copied: &mut Option<f64>,
    deeds: &mut Vec<Deed>,
) {
    /// Long enough to notice, short enough to copy again.
    const SAID: f64 = 2.5;
    ui.add_space(size::GAP);
    let now = ui.input(|i| i.time);
    let said = copied.is_some_and(|at| now - at < SAID);
    let row = ui.allocate_space(vec2(ui.available_width(), 52.0)).1;
    let row = row.with_min_x(row.left() + INDENT);
    let button = if said {
        ui.ctx().request_repaint_after_secs(0.3);
        Button::new("Copied").icon(Icon::Check).icon_size(18.0)
    } else if waits {
        Button::new("Copy").answer()
    } else {
        Button::new("Copy").icon(Icon::Duplicate).icon_size(18.0)
    };
    let mut at = Rect::from_min_size(row.min, vec2(116.0, 52.0));
    if !waits {
        // Its glyph stands below the first letter of the step.
        at = Rect::from_min_size(row.min - vec2(Button::AIR, 0.0), button.size(ui))
            .with_max_y(row.bottom());
    }
    let button = button.at(ui, at);
    takes_over(ui, "copy", &button);
    if button.clicked() {
        ui.ctx().copy_text(set_up.copy.clone());
        *copied = Some(now);
    }
    if let Some(file) = set_up.file.as_ref().filter(|_| there) {
        let button = Button::new("Show the file").icon(Icon::Folder);
        let show_at = Rect::from_min_size(
            pos2(at.right() + size::GAP, row.top()),
            vec2(button.size(ui).x, 52.0),
        );
        if show_at.right() <= row.right() + Button::AIR && button.at(ui, show_at).clicked() {
            deeds.push(Deed::ShowFile(file.clone()));
        }
    }
}
