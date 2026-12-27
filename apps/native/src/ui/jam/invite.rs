//! Two ways to invite people, and a link as a code to scan and a button to copy it.

use super::{
    seen::{Deed, Seen},
    SessionPanel,
};
use crate::{
    studio::jam::{Help, Invitation, LinkKind, LinkState, QrCode, Trouble, SAME_WIFI_WARNING},
    theme::{self, size},
    ui::{
        ai::parts::{hint, name_field, paragraph, say, title, trouble, TALK},
        widgets::{
            focus_ring, line,
            paint::{progress, touched, Lines},
            square, switch, text_field, Button, Icon,
        },
    },
};
use eframe::egui::{
    accesskit::Role, pos2, vec2, Align, Align2, Color32, Id, Rect, Sense, Ui, WidgetInfo,
};

/// What guests call a host who has not said a name; see `Studio::host_name`.
pub const UNNAMED: &str = "The host";
/// Of a name, in letters.
const LONGEST: usize = 24;

pub const KINDS: [LinkKind; 2] = [LinkKind::SameWifi, LinkKind::Anywhere];

pub fn name(kind: LinkKind) -> &'static str {
    match kind {
        LinkKind::SameWifi => "Same Wi-Fi",
        LinkKind::Anywhere => "Anywhere",
    }
}

/// What it means for the people who are invited, and what the host should know about it.
fn about(kind: LinkKind) -> &'static str {
    match kind {
        LinkKind::SameWifi => "They play through your speakers, and the link is not encrypted.",
        LinkKind::Anywhere => {
            "They hear everyone in their own headphones, and the link goes through Cloudflare."
        }
    }
}

impl SessionPanel {
    /// Before a session.
    pub(super) fn ways(&mut self, ui: &mut Ui, seen: &Seen, deeds: &mut Vec<Deed>) {
        say(
            ui,
            "Invite people into this song. They need only a browser.",
            theme::text(TALK),
            theme::IVORY,
        );
        ui.add_space(18.0);
        for kind in KINDS {
            if way(ui, name(kind), about(kind)) {
                deeds.push(Deed::Open(kind));
            }
            ui.add_space(size::GAP + 2.0);
        }
        ui.add_space(14.0);
        self.host_name(ui, seen, deeds);
    }

    fn host_name(&mut self, ui: &mut Ui, seen: &Seen, deeds: &mut Vec<Deed>) {
        title(ui, "Your name");
        ui.add_space(6.0);
        let (_, rect) = ui.allocate_space(vec2(ui.available_width(), 56.0));
        let id = Id::unique("host name");
        let chosen = if seen.is_named { seen.host } else { "" };
        let mut text = self.name.clone().unwrap_or_else(|| chosen.into());
        let field = text_field(ui, rect, id, &mut text, theme::text(20.0));
        name_field(ui, id, "Your name");
        let shown = match text.trim() {
            "" => UNNAMED,
            name => name,
        };
        if text.is_empty() {
            let at = pos2(rect.left() + 14.0, rect.center().y);
            let font = theme::text(20.0);
            let room = rect.width() - 28.0;
            line(
                ui.painter(),
                at,
                Align2::LEFT_CENTER,
                UNNAMED,
                &font,
                theme::QUIET,
                room,
            );
        }
        let reads = format!("People will read: {shown} invites you to play.");
        if field.has_focus() && self.reveal > 0 {
            let below = rect.expand2(vec2(0.0, 40.0));
            ui.scroll_to_rect(below, Some(Align::Max));
            ui.ctx().request_repaint();
        }
        if field.has_focus() {
            self.name = Some(text.chars().take(LONGEST).collect());
        } else if let Some(name) = self.name.take() {
            // The tap that opens a link also takes the cursor away. Guests are told the name from the start, so it
            // comes before everything else that was done in this frame.
            deeds.insert(0, Deed::Name(name));
        }
        ui.add_space(6.0);
        hint(ui, &reads);
    }

    /// One link in whatever state it is. `room` is the height that can be seen at once.
    pub(super) fn link(
        &mut self,
        ui: &mut Ui,
        room: f32,
        seen: &Seen,
        kind: LinkKind,
        deeds: &mut Vec<Deed>,
    ) {
        if !seen.live {
            // There are no tabs yet that say which one it is.
            say(ui, name(kind), theme::medium(size::TITLE), theme::IVORY);
            ui.add_space(size::GAP);
        }
        match seen.link(kind) {
            LinkState::Off => {
                say(ui, about(kind), theme::text(TALK), theme::IVORY);
                ui.add_space(18.0);
                let button = Button::new("Open this link").answer();
                if button.min_size(vec2(0.0, 52.0)).show(ui).clicked() {
                    deeds.push(Deed::Open(kind));
                }
            }
            LinkState::Asking { text } => {
                say(ui, text, theme::text(18.0), theme::IVORY);
                ui.add_space(20.0);
                match answers(ui, "Not now", "Go on") {
                    Some(true) => deeds.push(Deed::Agree),
                    Some(false) => deeds.push(Deed::Stop(kind)),
                    None => {}
                }
            }
            LinkState::Starting { doing, share } => {
                starting(ui, doing, *share);
                ui.add_space(20.0);
                if Button::new("Cancel").under(ui).clicked() {
                    deeds.push(Deed::Stop(kind));
                }
            }
            LinkState::Failed(why) => {
                troubled(ui, why);
                let label = why.help.map_or("Try again", help);
                match answers(ui, "Cancel", label) {
                    Some(true) if why.help.is_some() => deeds.push(Deed::Help(kind)),
                    Some(true) => deeds.push(Deed::Open(kind)),
                    Some(false) => deeds.push(Deed::Stop(kind)),
                    None => {}
                }
            }
            LinkState::On(invitation) => self.open(ui, room, seen, kind, invitation, deeds),
        }
    }

    /// The link works: a code to scan, and a button for sending it another way.
    fn open(
        &mut self,
        ui: &mut Ui,
        room: f32,
        seen: &Seen,
        kind: LinkKind,
        invitation: &Invitation,
        deeds: &mut Vec<Deed>,
    ) {
        let top = ui.cursor().top();
        if let Some(why) = &invitation.trouble {
            troubled(ui, why);
            if let Some(what) = why.help {
                if Button::new(help(what)).answer().show(ui).clicked() {
                    deeds.push(Deed::Help(kind));
                }
                ui.add_space(18.0);
            }
        } else if invitation.changed {
            trouble(
                ui,
                "This link is new. The one from before has stopped working.",
            );
            ui.add_space(14.0);
        }
        let shown = self.shown_invitation(invitation);
        let taken = ui.cursor().top() - top;
        let width = ui.available_width();
        let note = match (kind, self.controller_link) {
            (LinkKind::SameWifi, true) => {
                format!(
                    "Open on a phone or tablet to control your pedalboard, sounds and transport. {SAME_WIFI_WARNING}"
                )
            }
            (LinkKind::Anywhere, true) => {
                "Open on a phone or tablet to control your pedalboard, sounds and transport. The link goes through Cloudflare."
                    .into()
            }
            (LinkKind::SameWifi, false) => {
                format!("They play through your speakers. {SAME_WIFI_WARNING}")
            }
            (LinkKind::Anywhere, false) => {
                "They hear everyone in their own headphones. The link goes through Cloudflare."
                    .into()
            }
        };
        let note = paragraph(ui, &note, theme::text(size::BODY), theme::QUIET, width);

        // Large enough to scan from a metre away, and as large as leaves everything else in sight. In a low
        // window the note may have to be scrolled to, but not the button.
        const COPY: f32 = 52.0;
        const CONTROLLER_ROW: f32 = 64.0;
        let roomy = room > 440.0;
        let label = if roomy { 40.0 } else { 12.0 };
        let below = label + COPY + CONTROLLER_ROW + 20.0 + note.size().y;
        let least = (room - taken - label - COPY).clamp(220.0, 300.0);
        let side = (room - taken - below).clamp(least, width);
        let (_, place) = ui.allocate_space(vec2(width, side));
        let says = format!("Code for the link {}", shown.label);
        code(ui, place, &shown.code, &says);
        let (_, row) = ui.allocate_space(vec2(width, label));
        if roomy {
            let font = theme::label(size::LABEL);
            let at = row.center();
            let words = &shown.label;
            line(
                ui.painter(),
                at,
                Align2::CENTER_CENTER,
                words,
                &font,
                theme::QUIET,
                width,
            );
        }
        let (_, row) = ui.allocate_space(vec2(width, COPY));
        // The trouble has the one answer that is waited for.
        let first = shown.trouble.as_ref().is_none_or(|t| t.help.is_none());
        let address = shown.address;
        self.copy(ui, row, &address, first);
        ui.add_space(10.0);
        if let Some(on) = switch(
            ui,
            "Controller",
            "Phone or tablet as a pedalboard",
            self.controller_link,
        ) {
            self.controller_link = on;
            self.copied = None;
            ui.ctx().request_repaint();
        }
        ui.add_space(8.0);
        let (_, at) = ui.allocate_space(note.size());
        ui.painter().galley(at.min, note, theme::QUIET);

        let other = KINDS.into_iter().find(|k| *k != kind);
        if other.is_some_and(|other| *seen.link(other) != LinkState::Off) {
            ui.add_space(14.0);
            if Button::new("Close this link").under(ui).clicked() {
                deeds.push(Deed::Stop(kind));
            }
            ui.add_space(6.0);
            hint(ui, "Whoever came in through it is sent home.");
        }
    }

    fn copy(&mut self, ui: &Ui, rect: Rect, address: &str, first: bool) {
        /// Long enough to notice, short enough to copy again.
        const SAID: f64 = 2.5;
        let now = ui.input(|i| i.time);
        let said = self.copied.is_some_and(|at| now - at < SAID);
        let button = if said {
            ui.ctx().request_repaint_after_secs(0.3);
            Button::new("Copied").icon(Icon::Check).icon_size(18.0)
        } else if first {
            Button::new("Copy the link").answer()
        } else {
            Button::new("Copy the link").second()
        };
        if button.at(ui, rect).clicked() {
            ui.ctx().copy_text(address.into());
            self.copied = Some(now);
        }
    }

    /// Return either the normal invitation or its cached `&mode=controller` variant.
    fn shown_invitation(&mut self, invitation: &Invitation) -> Invitation {
        if !self.controller_link {
            return invitation.clone();
        }
        if let Some((base, cached)) = &self.controller_qr {
            if base == &invitation.address && cached.trouble == invitation.trouble {
                return cached.clone();
            }
        }
        let derived = invitation.clone().for_controller();
        self.controller_qr = Some((invitation.address.clone(), derived.clone()));
        derived
    }
}

/// One of the two ways, as wide as the panel. True when it was chosen.
fn way(ui: &mut Ui, name: &str, about: &str) -> bool {
    let width = ui.available_width();
    let room = width - 34.0;
    let first = paragraph(ui, name, theme::medium(size::TITLE), theme::IVORY, room);
    let second = paragraph(ui, about, theme::text(size::DENSE), theme::QUIET, room);
    let text = first.size().y + 2.0 + second.size().y;
    let (_, rect) = ui.allocate_space(vec2(width, text + 28.0));
    let response = ui.interact(rect, ui.unique_id().with(("way", name)), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    let painter = ui.painter();
    let around = rect.expand2(vec2(14.0, 0.0));
    touched(ui, around, &response);
    if response.has_focus() {
        focus_ring(ui, around);
    }
    let at = pos2(rect.left(), rect.center().y - text / 2.0);
    let below = at + vec2(0.0, first.size().y + 2.0);
    painter.galley(at, first, theme::IVORY);
    painter.galley(below, second, theme::QUIET);
    let at = pos2(rect.right() - 8.0, rect.center().y);
    Icon::ChevronRight.paint(painter, square(at, 18.0), theme::QUIET);
    response.clicked()
}

fn help(what: Help) -> &'static str {
    match what {
        Help::TryAgain => "Try again",
        Help::OpenFirewall => "Open firewall settings",
    }
}

/// What is wrong, and what to do about it.
fn troubled(ui: &mut Ui, why: &Trouble) {
    trouble(ui, &why.text);
    ui.add_space(8.0);
    hint(ui, &why.advice);
    ui.add_space(14.0);
}

/// Two buttons in a row. True for the one that goes on, which is on the right as everywhere else.
fn answers(ui: &mut Ui, no: &str, yes: &str) -> Option<bool> {
    let mut answer = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        if Button::new(no).second().show(ui).clicked() {
            answer = Some(false);
        }
        if Button::new(yes).answer().show(ui).clicked() {
            answer = Some(true);
        }
    });
    answer
}

/// Something is on its way. `share` is how much of it is done, when that is known.
fn starting(ui: &mut Ui, doing: &str, share: Option<f32>) {
    let font = theme::text(TALK);
    let Some(share) = share else {
        // At least two lines high, so that Cancel stays in its place from one step to the next.
        let width = ui.available_width();
        let text = paragraph(ui, doing, font, theme::IVORY, width);
        let (_, rect) = ui.allocate_space(vec2(width, text.size().y.max(52.0) + 10.0));
        ui.painter().galley(rect.min, text, theme::IVORY);
        progress(ui, rect.x_range(), rect.bottom() - 2.0);
        return;
    };
    let (_, row) = ui.allocate_space(vec2(ui.available_width(), 34.0));
    let painter = ui.painter();
    let percent = format!("{:.0} %", share.clamp(0.0, 1.0) * 100.0);
    let end = line(
        painter,
        row.right_center(),
        Align2::RIGHT_CENTER,
        &percent,
        &theme::label(18.0),
        theme::IVORY,
        80.0,
    );
    let room = end.left() - row.left() - 12.0;
    line(
        painter,
        row.left_center(),
        Align2::LEFT_CENTER,
        doing,
        &font,
        theme::IVORY,
        room,
    );
    ui.add_space(6.0);
    let (_, rail) = ui.allocate_space(vec2(ui.available_width(), 6.0));
    let mut lines = Lines::new(ui.painter());
    let y = rail.center().y;
    lines.across(rail.x_range(), y, 1.5, theme::ENGRAVED);
    let done = rail.left() + rail.width() * share.clamp(0.0, 1.0);
    lines.across(rail.left()..=done, y, 2.5, theme::IVORY);
    lines.paint(ui.painter());
}

/// Light squares that belong around a code, on every side.
const QUIET: usize = 4;

/// Draw a code as large as fits into the middle of `rect`, dark on white. Every square is a whole number of
/// pixels wide, because uneven ones confuse cameras.
fn code(ui: &Ui, rect: Rect, code: &QrCode, says: &str) {
    let response = ui.interact(rect, ui.unique_id().with("code"), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Image, true, says));
    let (sheet, dark) = squares(rect, code, ui.ctx().pixels_per_point());
    // As wide as the button below it: more white around a code never hurts.
    let side = rect.width().min(rect.height());
    let plate = Rect::from_center_size(rect.center(), vec2(side, side)).union(sheet);
    ui.painter()
        .rect_filled(plate, size::RADIUS, Color32::WHITE);
    for run in dark {
        ui.painter().rect_filled(run, 0, theme::GROUND);
    }
}

/// The white sheet with its light border, and the dark rows of squares on it. `scale` is how many pixels there
/// are to a point.
pub(super) fn squares(rect: Rect, code: &QrCode, scale: f32) -> (Rect, Vec<Rect>) {
    let cells = code.side + 2 * QUIET;
    let unit = (rect.width().min(rect.height()) * scale / cells as f32).floor() / scale;
    let sheet = vec2(unit, unit) * cells as f32;
    let corner = rect.center() - sheet / 2.0;
    let corner = pos2(
        (corner.x * scale).round() / scale,
        (corner.y * scale).round() / scale,
    );
    let mut dark = Vec::new();
    let at = |x: usize, y: usize| corner + vec2((x + QUIET) as f32, (y + QUIET) as f32) * unit;
    for y in 0..code.side {
        // Neighbours in a row are one shape, so that no hair shows between them.
        let mut x = 0;
        while x < code.side {
            let from = x;
            while code.is_dark(x, y) {
                x += 1;
            }
            if x > from {
                dark.push(Rect::from_min_max(at(from, y), at(x, y + 1)));
            }
            x += 1;
        }
    }
    (Rect::from_min_size(corner, sheet), dark)
}
