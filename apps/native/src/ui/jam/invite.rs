//! Two ways to invite people, and a link as a code to scan and a button to copy it.

use super::{
    missing,
    seen::{Deed, Seen},
    SessionPanel, BOTTOM,
};
use crate::{
    studio::jam::{Help, Invitation, LinkKind, LinkState, QrCode, Trouble, SAME_WIFI_WARNING},
    theme::{self, size},
    ui::{
        ai::parts::{hint, link_that_says, name_field, paragraph, say, title, trouble, TALK},
        widgets::{
            confirm, focus_ring, line,
            paint::{progress, touched, Lines},
            square, switch, text_field, Button, Icon,
        },
    },
};
use eframe::egui::{
    accesskit::Role, pos2, vec2, Align, Align2, Color32, Id, OpenUrl, Rect, Sense, Ui, WidgetInfo,
};

/// What guests call a host who has not said a name; see `Studio::host_name`.
pub const UNNAMED: &str = "The host";
/// Of a name, in letters.
const LONGEST: usize = 24;
const NOT_TRIED: &str = "https://getroadie.cloud/guide/live-sessions/#what-has-not-been-tried";

pub const KINDS: [LinkKind; 2] = [LinkKind::SameWifi, LinkKind::Anywhere];

pub fn name(kind: LinkKind) -> &'static str {
    match kind {
        LinkKind::SameWifi => "Same Wi-Fi",
        LinkKind::Anywhere => "Anywhere",
    }
}

/// Which of the two it has to be is decided by what the guests bring along and want to hear.
fn about(kind: LinkKind) -> &'static str {
    match kind {
        LinkKind::SameWifi => {
            "They play on their screens, through your speakers. The link is not encrypted."
        }
        LinkKind::Anywhere => {
            "They hear every note in headphones, and can plug in a MIDI guitar or keyboard. \
             Voices and real guitars are not sent."
        }
    }
}

/// What to know before the first link that leads through Cloudflare. The studio has the whole of it.
const ASKS: [&str; 3] = [
    "A company called Cloudflare passes the connection on.",
    "Nobody else can read what passes. Cloudflare itself could.",
    if cfg!(windows) {
        "If its program is not here yet, Roadie fetches it from GitHub, about 60 MB, and checks that it is genuine."
    } else {
        "Its program has to be on this computer. If it is missing, Roadie shows you how to get it."
    },
];

/// Why somebody who has the link may still not reach the page.
pub(super) fn unreached(kind: LinkKind) -> &'static str {
    match kind {
        LinkKind::SameWifi => {
            "Does the page not open for them? They have to be in the same Wi-Fi, not in a guest network or on mobile \
             data. A firewall on this computer can keep them out too. Or use Anywhere."
        }
        LinkKind::Anywhere => {
            "Does the page not open for them? Send the link once more, the whole of it."
        }
    }
}

impl SessionPanel {
    /// Before a session. The name comes first, because guests are told it from the start, and whoever has tapped one of
    /// the two ways is past it.
    pub(super) fn ways(&mut self, ui: &mut Ui, seen: &Seen, deeds: &mut Vec<Deed>) {
        let words = "People need only a browser to join.";
        say(ui, words, theme::text(TALK), theme::IVORY);
        ui.add_space(16.0);
        self.host_name(ui, seen, deeds);
        ui.add_space(16.0);
        for kind in KINDS {
            if way(ui, name(kind), about(kind)) {
                deeds.push(Deed::Open(kind));
            }
            ui.add_space(size::GAP);
        }
        hint(
            ui,
            "New, and not yet tried by a whole band. Test it with one friend first.",
        );
        let guide = "What has not been tried, in the guide";
        if link_that_says(ui, "What has not been tried", guide) {
            ui.ctx().open_url(OpenUrl::new_tab(NOT_TRIED));
        }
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
        let other = KINDS.into_iter().find(|k| *k != kind);
        let only = other.is_none_or(|other| *seen.link(other) == LinkState::Off);
        // Without its last link the session is over, also for those whose place is kept. "End session" says so and asks,
        // so nothing else does it here.
        let ends = only && !seen.players.is_empty();
        self.closing &= matches!(seen.link(kind), LinkState::On(_));
        let top = ui.cursor().top();
        match seen.link(kind) {
            LinkState::Off => {
                say(ui, about(kind), theme::text(TALK), theme::IVORY);
                if kind == LinkKind::Anywhere {
                    ui.add_space(8.0);
                    hint(ui, "The link goes through Cloudflare.");
                }
                ui.add_space(18.0);
                let button = Button::new("Open this link").answer();
                if button.min_size(vec2(0.0, 52.0)).show(ui).clicked() {
                    deeds.push(Deed::Open(kind));
                }
            }
            LinkState::Asking { text } => self.asking(ui, kind, text, deeds),
            LinkState::Starting { doing, share } => {
                starting(ui, doing, *share);
                level(ui, top);
                if !ends && Button::new("Cancel").second().show(ui).clicked() {
                    deeds.push(Deed::Stop(kind));
                }
            }
            LinkState::Failed(why) if missing::is(why) => self.missing(ui, kind, ends, deeds),
            LinkState::Failed(why) => {
                troubled(ui, why);
                level(ui, top);
                let label = why.help.map_or("Try again", help);
                let no = (!ends).then_some("Cancel");
                match answers(ui, no, Button::new(label).answer()) {
                    Some(true) if why.help.is_some() => deeds.push(Deed::Help(kind)),
                    Some(true) => deeds.push(Deed::Open(kind)),
                    Some(false) => deeds.push(Deed::Stop(kind)),
                    None => {}
                }
            }
            LinkState::On(invitation) => self.open(ui, room, seen, kind, invitation, deeds),
        }
    }

    /// A few lines before the first time, and the rest for whoever wants it. It opens below the answers, so that they
    /// stay where they are.
    fn asking(&mut self, ui: &mut Ui, kind: LinkKind, text: &str, deeds: &mut Vec<Deed>) {
        for line in ASKS {
            say(ui, line, theme::text(size::LABEL), theme::IVORY);
            ui.add_space(10.0);
        }
        ui.add_space(8.0);
        let answer = answers(ui, Some("Not now"), Button::new("Go on").answer());
        deeds.extend(answer.map(|yes| if yes { Deed::Agree } else { Deed::Stop(kind) }));
        ui.add_space(8.0);
        let more = if self.more {
            "Less about this"
        } else {
            "More about this"
        };
        if Button::new(more).opens().under(ui).clicked() {
            self.more = !self.more;
        }
        if self.more {
            hint(ui, text);
        }
        self.more &= answer.is_none();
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
        // Above the code, because it decides whom the code and the button are for.
        if let Some(on) = switch(
            ui,
            "Controller",
            "Phone or tablet as a pedalboard",
            self.controller_link,
        ) {
            (self.controller_link, self.copied) = (on, None);
            ui.ctx().request_repaint();
        }
        ui.add_space(6.0);
        let shown = self.shown_invitation(invitation);
        let width = ui.available_width();
        let note = match (kind, self.controller_link) {
            (LinkKind::SameWifi, true) => {
                format!("{SAME_WIFI_WARNING} It controls your pedalboard, sounds and transport.")
            }
            (LinkKind::Anywhere, true) => {
                "It controls your pedalboard, sounds and transport. The link goes through Cloudflare."
                    .into()
            }
            (LinkKind::SameWifi, false) => format!(
                "{SAME_WIFI_WARNING} They play through your speakers. With a MIDI guitar or keyboard they need \
                 Anywhere, in the same room too."
            ),
            (LinkKind::Anywhere, false) => {
                "They hear every note in their own headphones. Your real guitar and your voices are not sent. The link \
                 goes through Cloudflare."
                    .into()
            }
        };
        let note = paragraph(ui, &note, theme::text(size::BODY), theme::QUIET, width);

        // Large enough to scan from a metre away, as long as everything else stays in sight. In a low window that is the
        // button and how the note begins, so that nobody takes the page for complete.
        const COPY: f32 = 52.0;
        const AFTER: f32 = 10.0;
        const LINE: f32 = 22.0;
        let roomy = room > 440.0;
        let caption = if roomy { 34.0 } else { 10.0 };
        let taken = ui.cursor().top() - top;
        let left = room + BOTTOM - taken - caption - COPY - AFTER;
        let least = (left - LINE).min(240.0);
        let side = (left - note.size().y).max(least).clamp(160.0, 300.0);
        let (_, place) = ui.allocate_space(vec2(width, side.min(width)));
        // The address would only invite somebody to type it, and without its secret it opens nothing.
        let whom = if self.controller_link {
            "For your phone or tablet, as a pedalboard"
        } else {
            "For somebody who plays along"
        };
        code(ui, place, &shown.code, &format!("Code to scan. {whom}"));
        let (_, row) = ui.allocate_space(vec2(width, caption));
        if roomy {
            let font = theme::text(size::DENSE);
            let (at, middle) = (row.center(), Align2::CENTER_CENTER);
            line(ui.painter(), at, middle, whom, &font, theme::QUIET, width);
        }
        let (_, row) = ui.allocate_space(vec2(width, COPY));
        // The trouble has the one answer that is waited for.
        let first = shown.trouble.as_ref().is_none_or(|t| t.help.is_none());
        self.copy(ui, row, &shown.address, first);
        ui.add_space(AFTER);
        if shown.trouble.is_none() && self.nobody_comes(ui, kind) {
            say(ui, unreached(kind), theme::text(size::DENSE), theme::IVORY);
            ui.add_space(AFTER);
        }
        let (_, at) = ui.allocate_space(note.size());
        ui.painter().galley(at.min, note, theme::QUIET);

        let other = KINDS.into_iter().find(|k| *k != kind);
        if other.is_some_and(|other| *seen.link(other) != LinkState::Off) {
            ui.add_space(14.0);
            if Button::new("Close this link").under(ui).clicked() {
                if seen.players.is_empty() {
                    deeds.push(Deed::Stop(kind));
                } else {
                    self.closing = true;
                }
            }
        }
        if self.closing {
            let body =
                "Whoever came in through it is sent home. What they played stays in your song.";
            let answer = confirm(
                ui.ctx(),
                "Close this link?",
                body,
                "Close the link",
                "Keep it open",
            );
            self.closing = answer.is_none();
            if answer == Some(true) {
                deeds.push(Deed::Stop(kind));
            }
        }
    }

    /// Whether this link has been open for a minute, and nobody has come to the door by any link so far.
    pub(super) fn nobody_comes(&self, ui: &Ui, kind: LinkKind) -> bool {
        const PATIENCE: f64 = 60.0;
        let Some(since) = self.opened[kind as usize].filter(|_| !self.past.came) else {
            return false;
        };
        let left = since + PATIENCE - ui.input(|i| i.time);
        if left > 0.0 {
            ui.ctx().request_repaint_after_secs(left as f32 + 0.01);
        }
        left <= 0.0
    }

    fn copy(&mut self, ui: &Ui, rect: Rect, address: &str, first: bool) {
        /// Long enough to notice, short enough to copy again.
        const SAID: f64 = 2.5;
        let now = ui.input(|i| i.time);
        let said = self.copied.is_some_and(|at| now - at < SAID);
        let done = if self.controller_link {
            "Copied, for a controller"
        } else {
            "Copied"
        };
        let button = if said {
            ui.ctx().request_repaint_after_secs(0.3);
            Button::new(done).icon(Icon::Check).icon_size(18.0)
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
    let (_, rect) = ui.allocate_space(vec2(width, text + 20.0));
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

/// Down to where the answers begin. It is the same height for a link that is being opened and for one that has failed, so
/// that "Cancel" stays under the finger from one moment to the next.
fn level(ui: &mut Ui, top: f32) {
    const UPPER: f32 = 118.0;
    ui.add_space((top + UPPER - ui.cursor().top()).max(0.0));
}

/// Two buttons in a row. True for the one that goes on, which is on the right as everywhere else.
pub(super) fn answers(ui: &mut Ui, no: Option<&str>, yes: Button) -> Option<bool> {
    let mut answer = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        if no.is_some_and(|no| Button::new(no).second().show(ui).clicked()) {
            answer = Some(false);
        }
        if yes.show(ui).clicked() {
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
