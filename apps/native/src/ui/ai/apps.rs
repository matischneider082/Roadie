//! AI apps that change sounds by themselves: the switch, who is here, and how to set each one up.

use super::{
    parts::{hint, paragraph, say, title, trouble, Chips},
    seen::{Deed, Seen},
    AskPanel,
};
use crate::{
    host::agent::SWITCH,
    studio::{agents::SetUp, Studio},
    theme::{self, size},
    ui::{
        songs::ago,
        widgets::{line, paint::lamp, switch, Button, Icon},
    },
};
use eframe::egui::{pos2, text::LayoutJob, vec2, Align2, FontFamily, FontId, Rect, Ui};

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
    /// Result of the last 1-click automatic MCP JSON merge.
    pub(super) connected: Option<Result<String, String>>,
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
                     sounds. You are told about every change.";
        if let Some(on) = switch(ui, SWITCH, about, apps.allowed) {
            deeds.push(Deed::Allow(on));
        }
        if let Some(why) = apps.failed {
            ui.add_space(12.0);
            trouble(ui, why);
        }
        if apps.allowed {
            ui.add_space(16.0);
            who_is_here(ui, seen);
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
        for (i, words) in set_up.steps.iter().enumerate() {
            step(ui, i + 1, words);
            if words.starts_with("Paste this") {
                let there = guide.there.0;
                copy_buttons(ui, set_up, there, &mut guide.copied, deeds);
                if let Some(outcome) = &guide.connected {
                    ui.add_space(6.0);
                    match outcome {
                        Ok(msg) => {
                            hint(ui, msg);
                        }
                        Err(err) => trouble(ui, err),
                    }
                }
                copy_text(ui, &set_up.copy);
            }
            ui.add_space(12.0);
        }
    }
}

fn who_is_here(ui: &mut Ui, seen: &Seen) {
    // The minutes go on.
    ui.ctx().request_repaint_after_secs(20.0);
    title(ui, "Connected now");
    ui.add_space(4.0);
    if seen.apps.visitors.is_empty() {
        hint(
            ui,
            "Nobody yet. Set up your AI app as shown below, then ask it for a sound.",
        );
    }
    for (name, time) in &seen.apps.visitors {
        fact(ui, name, &since(*time));
    }
    if let Some((text, time)) = seen.apps.last {
        ui.add_space(12.0);
        title(ui, "Last change");
        ui.add_space(4.0);
        say(ui, text, theme::text(size::LABEL), theme::IVORY);
        hint(ui, &ago(time));
    }
}

fn since(time: std::time::Duration) -> String {
    match time.as_secs() / 60 {
        0 => "just came".into(),
        1 => "for a minute".into(),
        n @ 2..=59 => format!("for {n} minutes"),
        n if n < 120 => "for an hour".into(),
        n => format!("for {} hours", n / 60),
    }
}

/// A lamp, a name, and a word at the end.
fn fact(ui: &mut Ui, name: &str, word: &str) {
    let (_, row) = ui.allocate_space(vec2(ui.available_width(), 34.0));
    let painter = ui.painter();
    let y = row.center().y;
    lamp(painter, pos2(row.left() - 13.0, y), true, 1.0);
    let end = line(
        painter,
        row.right_center(),
        Align2::RIGHT_CENTER,
        word,
        &theme::text(size::BODY),
        theme::QUIET,
        180.0,
    );
    let left = row.left();
    line(
        painter,
        pos2(left, y),
        Align2::LEFT_CENTER,
        name,
        &theme::medium(size::LABEL),
        theme::IVORY,
        end.left() - left - 12.0,
    );
}

/// From the number of a step to its words.
const INDENT: f32 = 26.0;

/// A numbered step. Paths have no spaces to break at, so they break anywhere.
fn step(ui: &mut Ui, number: usize, words: &str) {
    let width = ui.available_width();
    let galley = paragraph(
        ui,
        words,
        theme::text(size::LABEL),
        theme::IVORY,
        width - INDENT,
    );
    let (_, rect) = ui.allocate_space(vec2(width, galley.size().y));
    let first = galley.rows.first().map_or(23.0, |r| r.height());
    line(
        ui.painter(),
        pos2(rect.left(), rect.top() + first / 2.0),
        Align2::LEFT_CENTER,
        &number.to_string(),
        &theme::label(size::LABEL),
        theme::QUIET,
        INDENT,
    );
    ui.painter()
        .galley(rect.min + vec2(INDENT, 0.0), galley, theme::IVORY);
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

/// Above the text, so that nobody has to look for them. `there`: the settings file exists.
fn copy_buttons(
    ui: &mut Ui,
    set_up: &SetUp,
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
    } else {
        Button::new("Copy").answer()
    };
    let at = Rect::from_min_size(row.min, vec2(116.0, 52.0));
    if button.at(ui, at).clicked() {
        ui.ctx().copy_text(set_up.copy.clone());
        *copied = Some(now);
    }
    if let Some(file) = &set_up.file {
        let connect = Button::new("Connect automatically").answer();
        let next_at = Rect::from_min_size(
            pos2(at.right() + size::GAP, row.top()),
            vec2(connect.size(ui).x, 52.0),
        );
        if connect.at(ui, next_at).clicked() {
            deeds.push(Deed::ConnectMcp(file.clone(), set_up.copy.clone()));
        }
        if there {
            let button = Button::new("Show the file").icon(Icon::Folder);
            let show_at = Rect::from_min_size(
                pos2(next_at.right() + size::GAP, row.top()),
                vec2(button.size(ui).x, 52.0),
            );
            if show_at.right() <= row.right() && button.at(ui, show_at).clicked() {
                deeds.push(Deed::ShowFile(file.clone()));
            }
        }
    }
}
