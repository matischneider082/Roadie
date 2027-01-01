//! The first page: what is plugged in and whether it arrives, how its notes come in, and an ordinary electric guitar.

use super::{drawings, set, GuitarSheet, Kind};
use crate::{
    studio::{GuitarLink, Studio},
    theme::{self, size},
    ui::{
        frame::{mode_name, Pretend},
        widgets::{form, line, menu, paint::lamp, Button, Choice, Icon, Item},
    },
};
use eframe::egui::{
    accesskit::Role, pos2, vec2, Align2, Pos2, Rect, Response, Sense, Ui, WidgetInfo,
};
use rh_model::{GuitarMode, ModeSetting};

impl GuitarSheet {
    /// Whether something is connected and arrives, the MIDI mode, a real guitar, and the way to the tuner.
    pub(super) fn setup(
        &mut self,
        ui: &mut Ui,
        studio: &mut Studio,
        pretend: &Pretend,
        kind: Option<Kind>,
    ) {
        self.controller(ui, studio, &pretend.link(studio), kind);
        // It comes first for whoever plays it, and for whoever may have nothing else.
        let first = kind.is_none() || super::live::is_armed(studio);
        if first {
            self.live.show(ui, studio);
        }
        match kind {
            Some(Kind::Guitar) => drawings::string_meters(ui, studio),
            Some(Kind::Keyboard) => drawings::key_meters(ui, studio),
            Some(Kind::Unknown) => drawings::plain_meter(ui, studio),
            None => {}
        }
        mode(ui, studio, kind);
        if !first {
            ui.add_space(20.0);
            self.live.show(ui, studio);
        }
        ui.add_space(6.0);
        let row = form::row(ui, 52.0);
        if tuner_button(ui, row.left_center(), Align2::LEFT_CENTER) {
            self.to_tuner = true;
        }
    }

    /// What is plugged in, and the list of what else there is.
    fn controller(
        &mut self,
        ui: &mut Ui,
        studio: &mut Studio,
        link: &GuitarLink,
        kind: Option<Kind>,
    ) {
        let called = |name: &str, is_jamstik: bool| match is_jamstik {
            true => "Jamstik".to_string(),
            false => name.to_string(),
        };
        let (on, title, about) = match link {
            GuitarLink::None => (
                false,
                "No MIDI controller yet".to_string(),
                "Connect a MIDI keyboard or guitar. It is found automatically.".to_string(),
            ),
            GuitarLink::Connected { name, is_jamstik } => {
                let about = match kind {
                    Some(Kind::Unknown) => "Play a note to see that it arrives.",
                    _ => "Play a note to see it move below.",
                };
                let title = format!("{} is connected", called(name, *is_jamstik));
                (true, title, about.into())
            }
            GuitarLink::Busy { name, message } => {
                let name = called(name, name.to_lowercase().contains("jamstik"));
                (false, format!("{name} is busy"), message.clone())
            }
        };
        let button = way(ui, on, &title, &about, Button::new("Choose input").opens());
        if button.clicked() {
            self.choosing_port = true;
        }
        if self.choosing_port {
            self.port_menu(ui, studio, button.rect);
        }
    }

    /// Show the dropdown menu for choosing a specific MIDI input port or automatic detection.
    fn port_menu(&mut self, ui: &Ui, studio: &mut Studio, anchor: Rect) {
        let ports = studio.ports().to_vec();
        let chosen = studio.chosen_port();
        let mut items = vec![Item::new("Automatic")
            .detail("Finds a MIDI keyboard or guitar automatically")
            .checked(chosen.is_none())];
        items.extend(
            ports
                .iter()
                .map(|p| Item::new(p).checked(chosen == Some(p))),
        );
        // The one that was picked may be unplugged right now.
        let missing = chosen
            .filter(|c| !ports.iter().any(|p| p == c))
            .map(String::from);
        if let Some(name) = &missing {
            items.push(
                Item::new(name)
                    .detail("Not plugged in")
                    .checked(true)
                    .enabled(false),
            );
        } else if ports.is_empty() {
            let nothing = Item::new("Nothing found")
                .detail("Check the cable, and that the device is switched on.");
            items.push(nothing.enabled(false));
        }
        match menu(ui.ctx(), "ports", anchor, &items) {
            Choice::Open => return,
            Choice::Closed => {}
            Choice::Picked(0) => studio.choose_port(None),
            Choice::Picked(i) => studio.choose_port(ports.get(i - 1).cloned()),
        }
        self.choosing_port = false;
    }
}

/// One way to make music here: its lamp, what it is, what to do about it, and a button at the end of the row, which is
/// as high as the words need.
pub(super) fn way(ui: &mut Ui, on: bool, title: &str, about: &str, button: Button) -> Response {
    /// From the top of the row to the middle of the title, and to what there is to say about it.
    const TITLE: f32 = 20.0;
    const ABOUT: f32 = 38.0;
    let wide = button.size(ui).x;
    let room = ui.available_width() + Button::AIR - wide - 20.0;
    let font = theme::text(size::BODY);
    let words = ui.painter().layout(about.into(), font, theme::QUIET, room);
    let row = form::row(ui, (ABOUT + words.size().y + 12.0).max(76.0));
    let corner = pos2(row.right() + Button::AIR - wide, row.top() + 12.0);
    let button = button.at(ui, Rect::from_min_size(corner, vec2(wide, 52.0)));
    let painter = ui.painter();
    let y = row.top() + TITLE;
    lamp(painter, pos2(row.left() - 14.0, y), on, 1.0);
    let (font, left) = (theme::medium(size::TITLE), Align2::LEFT_CENTER);
    let at = pos2(row.left(), y);
    line(painter, at, left, title, &font, theme::IVORY, room);
    painter.galley(pos2(row.left(), row.top() + ABOUT), words, theme::QUIET);
    let said = ui.interact(
        row.with_max_x(row.left() + room),
        button.id.with("words"),
        Sense::hover(),
    );
    said.widget_info(|| WidgetInfo::labeled(Role::Label, true, format!("{title}. {about}")));
    button
}

/// Leads to the tuner. It begins or, with `RIGHT_CENTER`, ends at this place at the text edge. True when tapped.
pub(super) fn tuner_button(ui: &Ui, at: Pos2, side: Align2) -> bool {
    let button = Button::new("Open the tuner").icon(Icon::Fork);
    let size = button.size(ui);
    let words = side.anchor_size(at, size - vec2(2.0 * Button::AIR, 0.0));
    let place = words.expand2(vec2(Button::AIR, 0.0));
    button.at(ui, place).clicked()
}

/// On which channels the notes come in.
fn mode(ui: &mut Ui, studio: &mut Studio, kind: Option<Kind>) {
    form::heading(ui, "MIDI mode", false);
    let mode = studio.view().input.mode;
    let status = studio.status();
    let found = status.mode_known.then_some(status.mode);
    if let Some(mode) = drawings::mode_switch(ui, mode, found) {
        set(studio, |c| c.mode = mode);
    }
    form::note(ui, &about_mode(mode, found, kind));
}

/// The names of the modes, and what a guitar or a keyboard has to do with them. The same words as in the browser.
fn about_mode(mode: ModeSetting, found: Option<GuitarMode>, kind: Option<Kind>) -> String {
    match (mode, found) {
        (ModeSetting::Auto, Some(found)) => {
            let channels = match found {
                GuitarMode::Single => "all on one channel",
                GuitarMode::Multi => "one channel per string",
                GuitarMode::Mpe => "one channel per note",
            };
            // The numbers are those on the switch of a guitar.
            let there = match kind {
                Some(Kind::Guitar) => format!(", which is {} on the guitar", mode_name(found)),
                _ => String::new(),
            };
            format!("Found: {channels}{there}.")
        }
        (ModeSetting::Auto, None) => "Finds out as you play.".into(),
        (ModeSetting::Single, _) => {
            "Usual for keyboards, and for a guitar switched to I. A bend moves every note.".into()
        }
        (ModeSetting::Multi, _) => {
            "For a guitar switched to II. Each string bends on its own.".into()
        }
        (ModeSetting::Mpe, _) => {
            "For MPE keyboards, and a guitar switched to III. Each note bends and swells on its own."
                .into()
        }
    }
}
