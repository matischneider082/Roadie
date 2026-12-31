//! The second line: Play, Arrange and Mix, what belongs to the view, and Tuner and Session at the right. Messages and
//! people at the door stand in its free part.

use super::{
    aloud, laid, pick,
    popups::Popup,
    whole,
    words::{stand_in_words, Pretend},
    Shell,
};
use crate::{
    files::Folded,
    studio::{jam::Jam, AudioState, GuitarLink, Studio},
    theme::{self, size},
    ui::{
        guitar,
        jam::{self, Answer, Door},
        keys::{close_ask, open_roadie, show_view, toggle_tuner},
        play,
        state::{AskPage, UiState, View},
        widgets::{chevron, focus_ring, line, line_width, paint, touched, Button, Icon, Places},
    },
};
use eframe::egui::{
    accesskit::Role, pos2, vec2, Align2, Area, Context, Id, Order, Rangef, Rect, Response, Sense,
    Ui, WidgetInfo,
};
use rh_model::TransportState;

/// Between what stands on the line and what is written in its free part.
const APART: f32 = 28.0;

/// What stands on the button "Session", and what is said of it.
fn session_words(jam: &Jam) -> (String, String) {
    // Everybody who has a place, from the first one on. A host who is alone needs no number.
    let label = match jam.players().len() {
        0 => "Session".to_string(),
        n => format!("Session  {n}"),
    };
    let says = if jam.is_live() {
        format!("Session, {}", jam::words::people(jam.people()))
    } else {
        "Session".to_string()
    };
    (label, says)
}

/// How high Roadie is on this line, and the space after it.
const PICK: f32 = 28.0;
const AFTER_PICK: f32 = 8.0;

fn roadie_width(ui: &Ui) -> f32 {
    let word = line_width(ui.painter(), "Roadie", &theme::label(size::LABEL));
    (pick::width(PICK) + AFTER_PICK + word + 2.0 * Button::AIR).ceil()
}

/// Roadie, with its pick where other words have a glyph. The line under it says that its panel is open.
fn roadie(ui: &Ui, rect: Rect, open: bool) -> Response {
    let response = ui.interact(rect, ui.unique_id().with("Roadie"), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, open, "Roadie"));
    touched(ui, rect, &response);
    if response.has_focus() {
        focus_ring(ui, rect);
    }
    let (painter, y) = (ui.painter(), rect.center().y);
    let (left, wide) = (rect.left() + Button::AIR, pick::width(PICK));
    pick::pick(painter, pos2(left + wide / 2.0, y), PICK);
    let at = pos2(left + wide + AFTER_PICK, y);
    let font = theme::label(size::LABEL);
    let room = rect.right() - at.x;
    let from = Align2::LEFT_CENTER;
    let word = line(painter, at, from, "Roadie", &font, theme::IVORY, room);
    if open {
        let under = y + (font.size * 0.86).round();
        paint::across(painter, word.x_range(), under, 2.0, theme::IVORY);
    }
    response
}

/// Whether recording waits for the first note, and the view needs all its space for something else.
fn waits_in_line(studio: &Studio, state: &UiState) -> bool {
    studio.status().state == TransportState::Waiting && state.view != View::Play
}

/// What stands in the middle of the line: Sounds and Pedalboard, or the way to "Guitar and sound".
enum Middle {
    Ways(Places<'static>),
    Guitar,
}

impl Shell {
    /// `room` is the width of the view under it, which is less than the window beside a panel.
    ///
    /// Everything is measured first and drawn from left to right after that, because the keys follow the order in which
    /// it is drawn.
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
        let y = super::super::layout::view_line(window, look, studio.workspace());
        let row = y - size::TOUCH / 2.0..=y + size::TOUCH / 2.0;
        let tuning = studio.tuner_is_open();
        let (label, says) = session_words(studio.jam());
        let session = Button::new(&label).says(&says).icon(Icon::People);
        // While people can play along, it is lit.
        let session = if studio.jam().is_live() {
            session.lamp(true)
        } else {
            session
        };
        let session = session.open(state.session).tag("session");
        let tuner = Button::new("Tuner").icon(Icon::Fork).open(tuning);
        let before =
            |right: f32, wide: f32| Rect::from_x_y_ranges(right - wide..=right, row.clone());
        let roadie_at = before(window.right() - look.right + Button::AIR, roadie_width(ui));
        let session_at = before(roadie_at.left() - 2.0, session.size(ui).x);
        let tuner_at = before(session_at.left() - 2.0, tuner.size(ui).x);
        // The tuner is shown instead of all three.
        let on = (!tuning).then_some(state.view as usize);
        let views = Places::new("view", &["Play", "Arrange", "Mix"], on);
        let views = views.size(size::VIEW).gap(look.views);
        let left = look.left + views.width(ui);
        if let Some(i) = views.at(ui, pos2(look.left, y)) {
            show_view(studio, state, [View::Play, View::Arrange, View::Mix][i]);
        }
        self.layout.sliders_stay = self.sliders_stay(room, studio, state);
        let left = self.layout.button(ui, pos2(left + 24.0, y));
        let mut free = Rangef::new(left + APART, tuner_at.left() + Button::AIR - APART);
        self.listen(ui, studio, state, pretend);
        let listed = !self.at_the_door;
        self.news
            .follow(ui.ctx(), studio.jam(), listed, &mut self.notices);
        if !self.stand_in_told {
            if let Some(words) = stand_in_words(studio) {
                self.notices.push(words, ui.input(|i| i.time));
                self.stand_in_told = true;
            }
        }
        let link = pretend.link(studio);
        let middle = self.middle(ui, room, free, studio, state, &link);
        // Messages take the larger part of what is left.
        let part = middle.as_ref().map_or(free, |(_, taken)| {
            let before = Rangef::new(free.min, taken.min - APART);
            let after = Rangef::new(taken.max + APART, free.max);
            if before.span() >= after.span() {
                before
            } else {
                after
            }
        });
        // Nobody is answered unseen. Where a name has no room beside what is in the middle, that is away until then.
        // The two words of Play go only for what somebody has to know.
        let ways = matches!(middle, Some((Middle::Ways(_), _)));
        let away = part.span() < self.needs(ui, studio, state, pretend, !ways) && middle.is_some();
        let brief = away && ways;
        let now = ui.input(|i| i.time);
        if away {
            self.made_room = Some(now);
        } else {
            free = part;
        }
        let middle = middle.filter(|_| !away);
        // Where it is again, "Let in" has just been: a second tap was not meant for it.
        let wait = self.made_room.map_or(0.0, |at| at + Door::LATCH - now);
        if wait > 0.0 && !away {
            ui.ctx().request_repaint_after_secs(wait as f32 + 0.01);
        }
        let messages_first = middle
            .as_ref()
            .is_none_or(|(_, taken)| free.min < taken.min);
        let line = Rect::from_x_y_ranges(free, row.clone());
        if messages_first {
            self.say(ui, line, brief, studio, state, pretend);
        }
        if let Some((what, taken)) = middle {
            let at = Rect::from_x_y_ranges(taken, row);
            let small = !play::has_room_for_the_board(room);
            self.show_middle(ui, what, at, (wait <= 0.0, small), (studio, state), &link);
        }
        if !messages_first {
            self.say(ui, line, brief, studio, state, pretend);
        }
        if tuner.at(ui, tuner_at).clicked() {
            toggle_tuner(studio);
        }
        if session.at(ui, session_at).clicked() {
            state.session = !state.session;
        }
        let asking = state.ask.is_some() && !state.session;
        if roadie(ui, roadie_at, asking).clicked() {
            if asking {
                close_ask(studio, state);
            } else {
                open_roadie(state);
            }
        }
        if self.wants_the_tracks() {
            *popup = Some(Popup::Tracks);
        }
    }

    /// What belongs to the middle now, and the part of the line that it takes.
    fn middle(
        &self,
        ui: &Ui,
        room: f32,
        free: Rangef,
        studio: &Studio,
        state: &UiState,
        link: &GuitarLink,
    ) -> Option<(Middle, Rangef)> {
        let look = theme::measures(ui.ctx());
        let tuning = studio.tuner_is_open();
        if state.view == View::Play && !tuning {
            if self.play_is_covered(studio, state) {
                return None;
            }
            let shown = self.board.get() && play::has_room_for_the_board(room);
            let ways = Places::new("shows", &["Sounds", "Pedalboard"], usize::from(shown));
            let ways = ways.gap(look.words);
            let wide = ways.width(ui);
            // They begin with the right part of the view, or as far left as they have to.
            let begins = look.column(room.max(1000.0)) + if look.wide { 16.0 } else { -42.0 };
            let left = begins.min(free.max - wide).max(free.min);
            return Some((Middle::Ways(ways), Rangef::new(left, left + wide)));
        }
        // Play says it above the neck, and the strip with the strings before them.
        let window = ui.ctx().content_rect();
        let view = super::super::layout::content(window, look, studio.workspace());
        let editing = state.view == View::Arrange && state.open_region.is_some();
        let on_strip = !tuning && super::super::strip(view, editing).is_some();
        let wide = Self::guitar_width(ui, studio, link);
        (!on_strip).then(|| (Middle::Guitar, Rangef::new(free.max - wide, free.max)))
    }

    /// `awake` is whether a tap counts already, and `small` whether a panel takes the room that the pedals need.
    fn show_middle(
        &self,
        ui: &Ui,
        what: Middle,
        rect: Rect,
        (awake, small): (bool, bool),
        (studio, state): (&mut Studio, &mut UiState),
        link: &GuitarLink,
    ) {
        match what {
            Middle::Ways(ways) => {
                let picked = ways.enabled(awake).at(ui, rect.left_center());
                let Some(i) = picked else { return };
                self.board.set(i == 1);
                if i == 1 && small {
                    state.session = false;
                    if state.ask.is_some() {
                        close_ask(studio, state);
                    }
                }
            }
            Middle::Guitar => {
                let before = self.guitar.get();
                self.guitar_within(ui, rect, studio, link);
                if !awake {
                    self.guitar.set(before);
                }
            }
        }
    }

    /// Why nobody would see the sliders move to the other side of Play now, if that is so.
    fn sliders_stay(&self, room: f32, studio: &Studio, state: &UiState) -> Option<&'static str> {
        /// Beside a panel Play has less room than in any window, and the sounds are away. See its own `Layout`.
        const NARROWEST: f32 = 1130.0;
        let elsewhere = state.view != View::Play || studio.tuner_is_open();
        if elsewhere || self.play_is_covered(studio, state) {
            None
        } else if studio.workspace().folded == Folded::Sounds {
            Some("The sliders are away while the sounds are collapsed.")
        } else if self.board.get() && play::has_room_for_the_board(room) {
            Some("The sliders are away while the pedalboard is open.")
        } else if room < NARROWEST {
            Some("Beside a panel the sliders take the whole width.")
        } else {
            None
        }
    }

    /// Whether something else is in the place of the sound.
    fn play_is_covered(&self, studio: &Studio, state: &UiState) -> bool {
        let status = studio.status().state;
        let soon = matches!(status, TransportState::CountIn | TransportState::Waiting);
        soon || state.searching || self.learning || play::armed_track(studio).is_none()
    }

    /// Whether an AI app knocks.
    fn listen(&mut self, ui: &Ui, studio: &Studio, state: &UiState, pretend: &Pretend) {
        let time = ui.input(|i| i.time);
        let knocking = pretend.knocking().or(studio.agents().waiting());
        self.knock.listen(knocking, studio.agents_allowed(), time);
        if state.ask == Some(AskPage::Apps) {
            self.knock.answered(time);
        }
    }

    /// How wide the free part has to be for whoever knocks, somebody who wants to join or an AI app, and for a recording
    /// that waits: for the least that has to be read, or for all of it.
    fn needs(
        &self,
        ui: &Ui,
        studio: &Studio,
        state: &UiState,
        pretend: &Pretend,
        all: bool,
    ) -> f32 {
        if state.sheet.is_some() {
            return 0.0;
        }
        if self.at_the_door && !studio.jam().waiting().is_empty() {
            return Door::needs(ui, studio.jam(), all);
        }
        match pretend.audio(studio) {
            AudioState::Failed { .. } => 0.0,
            _ if waits_in_line(studio, state) => Self::waiting_needs(ui),
            _ => self.knock.needs(ui, all),
        }
    }

    /// Who is at the door, what is wrong, or what has just happened.
    fn say(
        &mut self,
        ui: &mut Ui,
        free: Rect,
        brief: bool,
        studio: &mut Studio,
        state: &mut UiState,
        pretend: &Pretend,
    ) {
        let time = ui.input(|i| i.time);
        // Beside an open sheet, see `door_beside`.
        let waits = state.sheet.is_none() && !studio.jam().waiting().is_empty();
        self.taken = true;
        self.notices.beside_a_sheet = state.sheet.is_some();
        self.notices.in_play = state.view == View::Play;
        match pretend.audio(studio) {
            _ if self.at_the_door && waits => self.answer_door(ui, free, brief, studio),
            AudioState::Failed { message } => self.no_sound(ui, free, &message, studio),
            _ if waits_in_line(studio, state) => Self::waiting_in_line(ui, free),
            _ if state.sheet.is_none() => {
                if self.knock.show(ui, free, brief, time) {
                    if studio.tuner_is_open() {
                        studio.close_tuner();
                    }
                    state.show_ask(AskPage::Apps);
                } else if !self.knock.is_there() {
                    self.taken = !self.notices.in_line(ui, free);
                }
            }
            _ => self.taken = false,
        }
    }

    /// Who waits at the door, and messages under them, beside an open sheet: over what is dimmed, and still to be tapped.
    pub(in crate::ui) fn door_beside(&mut self, ctx: &Context, rect: Rect, studio: &mut Studio) {
        let waits = !studio.jam().waiting().is_empty();
        let below = if waits {
            rect.height() + 2.0 * 6.0 + 8.0
        } else {
            0.0
        };
        self.notices.beside(ctx, rect.translate(vec2(0.0, below)));
        if !waits {
            return;
        }
        let area = Area::new(Id::unique("door")).order(Order::Tooltip);
        let area = area.fixed_pos(rect.min).constrain(false).fade_in(false);
        area.show(ctx, |ui| {
            ui.set_clip_rect(ctx.content_rect());
            self.answer_door(ui, rect, false, studio);
        });
    }

    fn answer_door(&mut self, ui: &mut Ui, rect: Rect, brief: bool, studio: &mut Studio) {
        match self.door.show(ui, rect, studio.jam(), brief) {
            Some(Answer::LetIn(knock)) => studio.let_in(knock),
            Some(Answer::NotNow(knock)) => studio.turn_away(knock),
            None => {}
        }
    }

    /// What failed, and a button that tries again. Where two lines are not enough for both, the words themselves are
    /// the button: they lead to Sound output, where the whole of it stands and can be tried again.
    fn no_sound(&self, ui: &Ui, rect: Rect, message: &str, studio: &mut Studio) {
        const APART: f32 = 14.0;
        let words = format!("No sound. {message}");
        let button = |filled: bool| {
            let button = Button::new("Try again");
            if filled {
                button.answer()
            } else {
                button
            }
        };
        // Smaller letters are better than a second line, and a word that is not filled is better than half of this.
        let ways = [
            (size::LABEL, 1),
            (size::BODY, 1),
            (size::SMALL, 1),
            (size::SMALL, 2),
        ];
        let ways = ways.map(|(size, rows)| (theme::label(size), rows));
        let beside = |filled: bool| {
            let room = rect.width() - button(filled).size(ui).x - APART;
            whole(ui, &words, theme::IVORY, room, &ways).map(|text| (filled, text))
        };
        let found = beside(true).or_else(|| beside(false));
        let id = ui.unique_id().with("no sound");
        let Some((filled, text)) = found else {
            const SIGN: f32 = 22.0;
            // What has happened. What to do about it is the next sentence.
            let first = message.split_inclusive(". ").next().unwrap_or_default();
            let first = format!("No sound. {}", first.trim_end());
            let (font, room) = (theme::label(size::SMALL), rect.width() - SIGN);
            let all = [&words, &first];
            let [whole, first] = all.map(|it| laid(ui, it, font.clone(), theme::IVORY, room, 2));
            let text = if whole.elided { first } else { whole };
            let size = vec2(text.size().x + SIGN, size::TOUCH);
            let place = Align2::CENTER_CENTER.anchor_size(rect.center(), size);
            let around = place.expand2(vec2(Button::AIR, 0.0));
            let response = ui.interact(around, id, Sense::click());
            response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &words));
            aloud(ui, &response, true);
            touched(ui, around, &response);
            if response.has_focus() {
                focus_ring(ui, around);
            }
            let corner = pos2(place.left(), place.center().y - text.size().y / 2.0);
            ui.painter().galley(corner, text, theme::IVORY);
            let end = pos2(place.right() - SIGN / 2.0, place.center().y);
            chevron(ui, end, true);
            if response.clicked() {
                guitar::begin_at(ui.ctx(), guitar::Tab::Sound);
                self.guitar.set(true);
            }
            return;
        };
        let again = button(filled);
        let wide = again.size(ui).x;
        let all = vec2(text.size().x + APART + wide, size::TOUCH);
        let place = Align2::CENTER_CENTER.anchor_size(rect.center(), all);
        let (said, at) = place.split_left_right_at_x(place.right() - wide);
        let status = ui.interact(said, id, Sense::hover());
        status.widget_info(|| WidgetInfo::labeled(Role::Status, true, &words));
        aloud(ui, &status, true);
        let corner = pos2(said.left(), said.center().y - text.size().y / 2.0);
        ui.painter().galley(corner, text, theme::IVORY);
        if again.at(ui, at).clicked() {
            studio.retry_audio();
        }
    }
}
