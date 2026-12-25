//! Connected or not, what every string does, the mode switch and the input port.

use super::{drawings, set, GuitarSheet};
use crate::{
    studio::{GuitarLink, Studio},
    theme::{self, size},
    ui::{
        frame::{mode_name, Pretend},
        widgets::{form, line, menu, paint::lamp, Button, Choice, Icon, Item},
    },
};
use eframe::egui::{pos2, vec2, Align2, Pos2, Rect, Ui};
use rh_model::ModeSetting;

impl GuitarSheet {
    pub(super) fn setup(&mut self, ui: &mut Ui, studio: &mut Studio, pretend: &Pretend) {
        let link = pretend.link(studio);
        self.connection(ui, studio, &link);
        ui.add_space(6.0);
        drawings::string_meters(ui, studio);
        ui.add_space(6.0);
        let row = form::row(ui, 52.0);
        if tuner_button(ui, row.left_center(), Align2::LEFT_CENTER) {
            self.to_tuner = true;
        }

        form::heading(ui, "The switch on your guitar", false);
        let mode = studio.view().input.mode;
        let status = studio.status();
        let found = status.mode_known.then_some(status.mode);
        if let Some(mode) = drawings::mode_switch(ui, mode, found) {
            set(studio, |c| c.mode = mode);
        }
        form::note(ui, &about_mode(studio));
    }

    fn connection(&mut self, ui: &mut Ui, studio: &mut Studio, link: &GuitarLink) {
        let row = form::row(ui, 76.0);
        let button = Button::new("Choose input").opens();
        let wide = button.size(ui).x;
        let at = Rect::from_center_size(
            pos2(row.right() + Button::AIR - wide / 2.0, row.center().y),
            vec2(wide, 52.0),
        );
        if button.at(ui, at).clicked() {
            self.choosing_port = true;
        }
        let (on, title, detail) = match link {
            GuitarLink::None => (
                false,
                "No guitar yet".to_string(),
                "Plug in the USB-C cable. It is found by itself.".to_string(),
            ),
            GuitarLink::Connected { name, is_jamstik } => (
                true,
                if *is_jamstik {
                    "Your Jamstik is connected".into()
                } else {
                    format!("{name} is connected")
                },
                "Play a string to see it move below.".into(),
            ),
            GuitarLink::Busy { name, message } => {
                let title = if name.to_lowercase().contains("jamstik") {
                    "Your Jamstik is busy".into()
                } else {
                    format!("{name} is busy")
                };
                (false, title, message.clone())
            }
        };
        let painter = ui.painter();
        lamp(painter, pos2(row.left() - 14.0, row.top() + 20.0), on, 1.0);
        let left = row.left();
        let room = at.left() - left - 20.0;
        let font = theme::medium(size::TITLE);
        let top = pos2(left, row.top() + 20.0);
        line(
            painter,
            top,
            Align2::LEFT_CENTER,
            &title,
            &font,
            theme::IVORY,
            room,
        );
        let detail = painter.layout(detail, theme::text(size::BODY), theme::QUIET, room);
        painter.galley(pos2(left, row.top() + 38.0), detail, theme::QUIET);
        if self.choosing_port {
            self.port_menu(ui, studio, at);
        }
    }

    fn port_menu(&mut self, ui: &Ui, studio: &mut Studio, anchor: Rect) {
        let ports = studio.ports().to_vec();
        let chosen = studio.chosen_port();
        let mut items = vec![Item::new("Automatic")
            .detail("Finds your Jamstik by itself")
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

/// Leads to the tuner. It begins or, with `RIGHT_CENTER`, ends at this place at the text edge. True when tapped.
pub(super) fn tuner_button(ui: &Ui, at: Pos2, side: Align2) -> bool {
    let button = Button::new("Open the tuner").icon(Icon::Fork);
    let size = button.size(ui);
    let words = side.anchor_size(at, size - vec2(2.0 * Button::AIR, 0.0));
    let place = words.expand2(vec2(Button::AIR, 0.0));
    button.at(ui, place).clicked()
}

fn about_mode(studio: &Studio) -> String {
    let status = studio.status();
    match studio.view().input.mode {
        ModeSetting::Auto if status.mode_known => {
            let mode = mode_name(status.mode);
            format!("Follows the switch on your guitar. It is at {mode}.")
        }
        ModeSetting::Auto => "Follows the switch on your guitar as soon as you play.".into(),
        ModeSetting::Single => {
            "All strings together: a bend moves every note at once. Also right for keyboards.".into()
        }
        ModeSetting::Multi => "Each string by itself, with bends of up to two frets.".into(),
        ModeSetting::Mpe => {
            "Each string by itself, with wide bends and slides. Notes fade the way your strings do. The best one for Roadie.".into()
        }
    }
}
