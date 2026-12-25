//! The second line: Play, Arrange and Mix, what belongs to the view, and Tuner and Session at the right. Messages and
//! people at the door stand in its free part.

use super::{popups::Popup, words::Pretend, Shell};
use crate::{
    studio::{AudioState, Studio},
    theme::{self, size},
    ui::{
        jam::{self, Answer},
        keys::{show_view, toggle_tuner},
        play,
        state::{AskPage, UiState, View},
        widgets::{Button, Icon, Places},
    },
};
use eframe::egui::{pos2, vec2, Area, Context, Id, Order, Rangef, Rect, Ui};
use rh_model::TransportState;

/// Between what stands on the line and what is written in its free part.
const APART: f32 = 28.0;

impl Shell {
    /// `room` is the width of the view under it, which is less than the window beside a panel.
    pub fn second_line(
        &mut self,
        ui: &mut Ui,
        room: f32,
        studio: &mut Studio,
        state: &mut UiState,
        popup: &mut Option<Popup>,
        pretend: &Pretend,
    ) {
        let look = theme::measures(ui.ctx());
        let window = ui.ctx().content_rect();
        let y = look.second_line;
        let tuning = studio.tuner_is_open();
        // The tuner is shown instead of all three.
        let on = (!tuning).then_some(state.view as usize);
        let views = Places::new("view", &["Play", "Arrange", "Mix"], on);
        let views = views.size(size::VIEW).gap(look.views);
        let left = look.left + views.width(ui);
        if let Some(i) = views.at(ui, pos2(look.left, y)) {
            show_view(studio, state, [View::Play, View::Arrange, View::Mix][i]);
        }
        let right = self.at_the_right(ui, window.right() - look.right, y, studio, state);
        let mut free = Rangef::new(left + APART, right - APART);
        if state.view == View::Play && !tuning && !self.play_is_covered(studio, state) {
            let taken = self.of_play(ui, room, free, y, state);
            // Messages take the larger half of what is left.
            let (before, after) = (
                Rangef::new(free.min, taken.min - APART),
                Rangef::new(taken.max + APART, free.max),
            );
            free = if before.span() >= after.span() {
                before
            } else {
                after
            };
        }
        let free = Rect::from_x_y_ranges(free, y - size::TOUCH / 2.0..=y + size::TOUCH / 2.0);
        self.say(ui, free, studio, state, pretend);
        if self.wants_the_tracks() {
            *popup = Some(Popup::Tracks);
        }
    }

    /// Whether something else is in the place of the sound.
    fn play_is_covered(&self, studio: &Studio, state: &UiState) -> bool {
        let status = studio.status().state;
        let soon = matches!(status, TransportState::CountIn | TransportState::Waiting);
        soon || state.searching || self.learning || play::armed_track(studio).is_none()
    }

    /// Sounds, Pedalboard and Ask for a sound. Returns the part of the line that they take.
    fn of_play(&self, ui: &Ui, room: f32, free: Rangef, y: f32, state: &UiState) -> Rangef {
        let look = theme::measures(ui.ctx());
        let has_board = play::has_room_for_the_board(room);
        // While its panel is open there is nothing to open.
        let ask = (state.ask.is_none() || state.session).then(|| {
            let button = Button::new("Ask for a sound").icon(Icon::Speech);
            let wide = button.size(ui).x;
            (button, wide)
        });
        let ways = Places::new(
            "shows",
            &["Sounds", "Pedalboard"],
            usize::from(self.board.get()),
        );
        let ways = ways.gap(look.words);
        let words = if has_board { ways.width(ui) } else { 0.0 };
        let between = look.words / 2.0 + 4.0;
        let asks = ask
            .as_ref()
            .map_or(0.0, |(_, wide)| between + wide - Button::AIR);
        // They begin with the right part of the view, or as far left as they have to.
        let begins = look.column(room.max(1000.0)) + if look.wide { 16.0 } else { -42.0 };
        let left = begins.min(free.max - words - asks).max(free.min);
        if has_board {
            if let Some(i) = ways.at(ui, pos2(left, y)) {
                self.board.set(i == 1);
            }
        }
        if let Some((button, wide)) = ask {
            let at = if has_board {
                left + words + between
            } else {
                left - Button::AIR
            };
            let corner = pos2(at, y - size::TOUCH / 2.0);
            let rect = Rect::from_min_size(corner, vec2(wide, size::TOUCH));
            if button.at(ui, rect).clicked() {
                self.ask_for_a_sound();
            }
            return Rangef::new(left, rect.right() - Button::AIR);
        }
        Rangef::new(left, left + words)
    }

    /// Tuner and Session, which end at `right`. Returns where they begin.
    fn at_the_right(
        &self,
        ui: &Ui,
        right: f32,
        y: f32,
        studio: &mut Studio,
        state: &mut UiState,
    ) -> f32 {
        let place = |button: &Button, right: f32| {
            let size = button.size(ui);
            Rect::from_min_size(pos2(right - size.x, y - size.y / 2.0), size)
        };
        let people = studio.jam().is_live().then(|| studio.jam().people());
        let label = people.map_or("Session".to_string(), |n| format!("Session  {n}"));
        let says = people.map_or("Session".to_string(), |n| {
            format!("Session, {}", jam::words::people(n))
        });
        let session = Button::new(&label).says(&says).icon(Icon::People);
        // While people can play along, it is lit.
        let session = if people.is_some() {
            session.lamp(true)
        } else {
            session
        };
        let session = session.open(state.session).tag("session");
        let at = place(&session, right + Button::AIR);
        if session.at(ui, at).clicked() {
            state.session = !state.session;
        }
        let tuner = Button::new("Tuner").icon(Icon::Fork);
        let tuner = tuner.open(studio.tuner_is_open());
        let at = place(&tuner, at.left() - 2.0);
        if tuner.at(ui, at).clicked() {
            toggle_tuner(studio);
        }
        at.left() + Button::AIR
    }

    /// Who is at the door, what is wrong, or what has just happened.
    fn say(
        &mut self,
        ui: &mut Ui,
        free: Rect,
        studio: &mut Studio,
        state: &mut UiState,
        pretend: &Pretend,
    ) {
        let time = ui.input(|i| i.time);
        let knocking = pretend.knocking().or(studio.agents().waiting());
        self.knock.listen(knocking, studio.agents_allowed(), time);
        // Beside an open sheet, see `door_beside`.
        let waits = state.sheet.is_none() && !studio.jam().waiting().is_empty();
        self.taken = true;
        match pretend.audio(studio) {
            _ if self.at_the_door && waits => self.answer_door(ui, free, studio),
            AudioState::Failed { message } => no_sound(ui, free, &message, studio),
            _ if studio.status().state == TransportState::Waiting && state.view != View::Play => {
                Self::waiting_in_line(ui, free)
            }
            _ if state.sheet.is_none() => {
                if state.ask == Some(AskPage::Apps) {
                    self.knock.answered(time);
                }
                if self.knock.show(ui, free, time) {
                    if studio.tuner_is_open() {
                        studio.close_tuner();
                    }
                    state.show_ask(AskPage::Apps);
                } else if !self.knock.is_there() {
                    self.taken = false;
                    self.notices.in_line(ui, free)
                }
            }
            _ => self.taken = false,
        }
    }

    /// Who waits at the door, beside an open sheet: over what is dimmed, and still to be tapped.
    pub(in crate::ui) fn door_beside(&mut self, ctx: &Context, rect: Rect, studio: &mut Studio) {
        if studio.jam().waiting().is_empty() {
            return;
        }
        let area = Area::new(Id::unique("door")).order(Order::Tooltip);
        let area = area.fixed_pos(rect.min).constrain(false).fade_in(false);
        area.show(ctx, |ui| {
            ui.set_clip_rect(ctx.content_rect());
            self.answer_door(ui, rect, studio);
        });
    }

    fn answer_door(&mut self, ui: &mut Ui, rect: Rect, studio: &mut Studio) {
        match self.door.show(ui, rect, studio.jam()) {
            Some(Answer::LetIn(knock)) => studio.let_in(knock),
            Some(Answer::NotNow(knock)) => studio.turn_away(knock),
            None => {}
        }
    }
}

/// What failed, and a button that tries again. Where there is little room the button is only a word, so that what it is
/// about can be read on two lines.
fn no_sound(ui: &Ui, rect: Rect, message: &str, studio: &mut Studio) {
    const APART: f32 = 14.0;
    let words = format!("No sound. {message}");
    let lay = |size: f32, wide: f32| {
        let room = (rect.width() - wide - APART).max(120.0);
        let font = theme::label(size);
        ui.painter().layout(words.clone(), font, theme::IVORY, room)
    };
    let (filled, word) = (Button::new("Try again").answer(), Button::new("Try again"));
    let (first, second) = (filled.size(ui).x, word.size(ui).x);
    let one = [size::LABEL, size::BODY, size::SMALL].map(|size| lay(size, first));
    let one = one.into_iter().find(|t| t.rows.len() == 1);
    let two = || Some(lay(size::SMALL, first)).filter(|t| t.rows.len() <= 2);
    let (again, wide, text) = match one.or_else(two) {
        Some(text) => (filled, first, text),
        None => (word, second, lay(size::SMALL, second)),
    };
    let all = text.size().x + APART + wide;
    let left = rect.center().x - all / 2.0;
    let at = pos2(left, rect.center().y - text.size().y / 2.0);
    let corner = pos2(
        left + text.size().x + APART,
        rect.center().y - size::TOUCH / 2.0,
    );
    ui.painter().galley(at, text, theme::IVORY);
    let button = Rect::from_min_size(corner, vec2(wide, size::TOUCH));
    if again.at(ui, button).clicked() {
        studio.retry_audio();
    }
}
