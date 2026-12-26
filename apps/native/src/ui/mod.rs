//! Everything you see: the frame around the three views, and what opens on top of it.
//!
//! | | |
//! |---|---|
//! | [`frame`] | the line with the transport, the one under it, count-in, messages and small panels |
//! | [`play`], [`arrange`], [`mix`] | the views |
//! | [`board`] | the pedalboard, which Play shows instead of the sounds |
//! | [`tuner`] | takes the place of the view while it is open |
//! | [`ai`] | Roadie and its optional sound designer |
//! | [`jam`] | the panel "Session" beside any view, and people at the door |
//! | [`songs`], [`guitar`] | the sheets |
//! | [`widgets`] | what they are all made of |
//! | [`state`] | what they share: the view, the selection and the open sheet |
//! | [`touch`] | several fingers at once |
//! | [`typing`] | the clipboard, web pages and the touch keyboard |
//! | [`keys`] | keyboard shortcuts |
//!
//! `cargo run -p roadie -- --smoke 1 --shot a.png view=mix template=busy` pictures any part
//! without making a sound; `checks.rs` lists the words.

pub mod ai;
pub mod arrange;
pub mod board;
pub mod frame;
pub mod guitar;
pub mod jam;
pub mod keys;
mod layout;
pub mod mix;
pub mod play;
pub mod songs;
pub mod state;
#[cfg(test)]
mod tests;
pub mod touch;
pub mod tuner;
pub mod typing;
pub mod widgets;

use crate::{studio::Studio, theme};
use eframe::egui::{pos2, vec2, Context, Rect, Ui as EguiUi, UiBuilder};
pub use frame::{Popup, Pretend};
use rh_model::Action;
pub use state::{AskPage, OpenSheet, SongWish, UiState, View};

#[derive(Default)]
pub struct Ui {
    pub state: UiState,
    /// The small panel that is open, if any.
    pub popup: Option<Popup>,
    pub play: play::Play,
    pub ask: ai::AskPanel,
    pub session: jam::SessionPanel,
    pub songs: songs::Songs,
    pub guitar: guitar::GuitarSheet,
    pub pretend: Pretend,
    shell: frame::Shell,
    typing: typing::Typing,
    /// Where messages go while something else is in the second line, as of this frame.
    low: Option<Rect>,
}

/// Where a message goes at the lower end of a part of the window.
fn foot(part: Rect) -> Rect {
    let part = part.shrink2(vec2(24.0, 16.0));
    part.with_min_y(part.bottom() - 52.0)
}

/// The same in a view of the song. Its lowest line is there to be touched, so a message keeps clear of that.
fn foot_of_the_song(view: View, part: Rect, tracks: usize, look: &theme::Measures) -> Rect {
    match view {
        View::Mix => mix::between_the_buttons(part, look, tracks),
        _ => foot(part.with_max_y(part.bottom() - arrange::scene::FOOT + 8.0)),
    }
}

/// The part of a view that the strings take, at its foot. A low window needs all of its height for the tracks, and
/// more of it while there are notes to edit.
fn strip(view: Rect, editing: bool) -> Option<Rect> {
    let least = if editing { 700.0 } else { 600.0 };
    let strip = view.with_min_y(view.bottom() - frame::STRIP);
    (strip.top() - view.top() >= least).then_some(strip)
}

impl Ui {
    pub fn new() -> Self {
        Self::default()
    }

    /// Draw everything and act on what the user touches.
    pub fn show(&mut self, ui: &mut EguiUi, studio: &mut Studio) {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        while let Some(notice) = studio.take_notice() {
            self.shell.notices.push(notice, now);
        }
        self.shell.heard.listen(studio.status(), now);
        self.typing.before(&ctx);
        self.state.tidy(studio.view());
        let before = self.state.view;
        keys::handle(&ctx, studio, &mut self.state);

        let window = ui.max_rect();
        widgets::paint::ground(ui.painter(), window);
        let content = layout::content(window, theme::measures(&ctx), studio.workspace());
        let mut lines = ui.new_child(UiBuilder::new().max_rect(window).id_salt("frame"));
        {
            let ui = &mut lines;
            self.shell
                .top_line(ui, studio, &mut self.state, &mut self.popup);
            self.shell.at_the_door = !self.session.lists_waiting();
            self.shell.board.set(self.state.board);
            self.shell.learning = self.play.learning;
            let room = window.width() - self.panel(window.width());
            let (state, popup) = (&mut self.state, &mut self.popup);
            self.shell
                .second_line(ui, room, studio, state, popup, &self.pretend);
            if self.state.board != self.shell.board.get()
                && studio.workspace().folded == crate::files::Folded::Sounds
            {
                studio.place_workspace(crate::files::Workspace {
                    folded: crate::files::Folded::None,
                    ..studio.workspace()
                });
            }
            self.state.board = self.shell.board.get();
        }
        if self.state.view != before {
            // A drag that the switch interrupted must not merge with the next one.
            studio.dispatch(Action::EndGesture);
        }
        let mut view = ui.new_child(UiBuilder::new().max_rect(content).id_salt("content"));
        view.set_clip_rect(content.intersect(ui.clip_rect()));
        self.view(&mut view, studio);
        if self.shell.wants_the_guitar() {
            self.state.sheet = Some(OpenSheet::Guitar);
        }
        ui.expand_to_include_rect(window);
        self.on_top(&ctx, studio);
        self.shell.layout.show(&ctx, studio);
        self.typing.after(&ctx);
        if self.state.sheet.is_none() && self.popup.is_none() && !self.shell.layout.open() {
            if let Some(rect) = self.play.shown().instrument {
                studio.capture_instrument(rect, ui.layer_id());
            }
        }
    }

    /// The width of the panel beside the view, "Session" or "Roadie".
    fn panel(&self, window: f32) -> f32 {
        let asking = self.state.ask.is_some();
        if self.state.session || asking {
            ai::width(window)
        } else {
            0.0
        }
    }

    fn view(&mut self, ui: &mut EguiUi, studio: &mut Studio) {
        let rect = ui.max_rect();
        self.low = Some(foot(rect));
        let covered = self.shell.count_in(ui, rect, studio);
        let tuning = studio.tuner_is_open();
        if covered || tuning || self.state.view != View::Play {
            self.play.leave(studio);
            // Play says it itself, beside the name of the sound or on the board.
            let now = ui.input(|i| i.time);
            if let Some(pressed) = self.play.listen(studio, now) {
                self.shell.notices.push(pressed, now);
            }
        }
        // Play has not said yet what it shows in this frame.
        (self.state.board_in_sight, self.state.searching) = (false, false);
        if covered {
            self.ask.leave(ui.ctx());
            // A panel is there again afterwards, as it was.
            return;
        }
        let rect = self.session_beside(ui, rect, studio);
        let rect = self.roadie_beside(ui, rect, studio);
        self.low = Some(foot(rect));
        // Always in a part of its own, so that a drag goes on when the panel opens.
        let mut part = ui.new_child(UiBuilder::new().max_rect(rect).id_salt("view"));
        part.set_clip_rect(rect.intersect(ui.clip_rect()));
        if tuning {
            return tuner::show(&mut part, studio, &mut self.state);
        }
        if self.state.view != View::Play {
            // The strings at the foot, so that you see what you play here as well.
            let editing = self.state.view == View::Arrange && self.state.open_region.is_some();
            if let Some(strip) = strip(rect, editing) {
                let look = theme::measures(ui.ctx());
                let link = self.pretend.link(studio);
                let nut = rect.left() + if look.wide { 328.0 } else { 270.0 };
                let (strip, main) = if studio.workspace().instrument_top {
                    rect.split_top_bottom_at_y(rect.top() + strip.height())
                } else {
                    (strip, rect.with_max_y(strip.top()))
                };
                self.shell.strip(ui, strip, nut, studio, &link);
                part = ui.new_child(UiBuilder::new().max_rect(main).id_salt("song view"));
                part.set_clip_rect(main.intersect(ui.clip_rect()));
            } else {
                let tracks = studio.view().project.tracks.len();
                let look = theme::measures(ui.ctx());
                self.low = Some(foot_of_the_song(self.state.view, rect, tracks, look));
            }
        }
        match self.state.view {
            View::Play => self.play_view(&mut part, rect, studio),
            View::Arrange => arrange::show(&mut part, studio, &mut self.state),
            View::Mix => mix::show(&mut part, studio, &mut self.state),
        }
    }

    /// The panel "Session" at the right, if it is open. Returns the room that is left for the view.
    fn session_beside(&mut self, ui: &mut EguiUi, rect: Rect, studio: &mut Studio) -> Rect {
        if !self.state.session {
            self.session.leave();
            return rect;
        }
        let wide = ai::width(rect.width());
        let (left, right) = layout::panel(rect, wide, studio.workspace());
        let mut part = ui.new_child(UiBuilder::new().max_rect(right).id_salt("session"));
        part.set_clip_rect(right.intersect(ui.clip_rect()));
        let links = self.pretend.links.as_ref();
        let covered = self.typing.covered();
        let state = &mut self.state;
        self.session.show(&mut part, studio, state, links, covered);
        left
    }

    /// Live tools and optional sound design beside any view. Session temporarily covers them.
    fn roadie_beside(&mut self, ui: &mut EguiUi, rect: Rect, studio: &mut Studio) -> Rect {
        if self.state.ask.is_none() || self.state.session {
            self.ask.leave(ui.ctx());
            return rect;
        }
        let (left, right) = layout::panel(rect, ai::width(rect.width()), studio.workspace());
        let mut part = ui.new_child(UiBuilder::new().max_rect(right).id_salt("ask"));
        part.set_clip_rect(right.intersect(ui.clip_rect()));
        self.ask.show(
            &mut part,
            studio,
            &mut self.state,
            &self.pretend,
            self.typing.covered(),
        );
        let now = ui.input(|i| i.time);
        for news in self.ask.take_news() {
            self.shell.notices.push(news, now);
        }
        left
    }

    fn play_view(&mut self, ui: &mut EguiUi, rect: Rect, studio: &mut Studio) {
        let link = self.pretend.link(studio);
        // Always in a part of its own, so that a finger keeps its note when the panel opens.
        let mut part = ui.new_child(UiBuilder::new().max_rect(rect).id_salt("play"));
        self.play.show(&mut part, studio, &self.shell, &link);
        let shown = self.play.shown();
        (self.state.board_in_sight, self.state.searching) = (shown.board, shown.search);
        // Between the buttons at the ends of the row above the neck, which nothing may cover, and in the middle of the
        // view, which is not the middle between its margins.
        let across = rect.x_range().shrink(250.0);
        self.low = shown
            .header
            .map(|row| Rect::from_x_y_ranges(across, row.y_range()));
        if let Some(news) = self.play.take_news() {
            self.shell.notices.push(news, ui.input(|i| i.time));
        }
        if let Some(about) = self.shell.wants_words() {
            keys::ask_for(studio, &mut self.state, about);
        }
    }

    /// Sheets, menus, and what has to be seen in spite of them.
    fn on_top(&mut self, ctx: &Context, studio: &mut Studio) {
        self.shell.popups(ctx, studio, &mut self.popup);
        let open = self.state.sheet == Some(OpenSheet::Songs);
        if self.songs.show(ctx, studio, open) && open {
            self.state.sheet = None;
        }
        if self.state.sheet == Some(OpenSheet::Credits) {
            let made_up = self.pretend.instruments.as_deref();
            let real = &studio.catalog().instruments;
            self.state.sheet = match songs::show_credits(ctx, made_up.unwrap_or(real)) {
                songs::Leave::Stay => Some(OpenSheet::Credits),
                songs::Leave::Back => Some(OpenSheet::Songs),
                songs::Leave::Close => None,
            };
        } else if self.songs.wants_credits() {
            self.state.sheet = Some(OpenSheet::Credits);
        }
        if self.state.sheet == Some(OpenSheet::Guitar)
            && self.guitar.show(ctx, studio, &self.pretend)
        {
            self.state.sheet = None;
        }
        let screen = ctx.content_rect();
        let Some(sheet) = self.state.sheet else {
            if let Some(place) = self.low.filter(|_| self.shell.row_is_taken()) {
                self.shell.notices.on_top(ctx, place);
            }
            return;
        };
        // The part of the window that the sheet covers, and the part that it leaves.
        let (over, beside) = match sheet {
            OpenSheet::Songs | OpenSheet::Credits => {
                screen.split_left_right_at_x(screen.left() + songs::WIDTH)
            }
            OpenSheet::Guitar => {
                let (left, right) = screen.split_left_right_at_x(screen.right() - guitar::WIDTH);
                (right, left)
            }
        };
        self.shell.notices.on_top(ctx, foot(over));
        let middle = pos2(beside.center().x, theme::measures(ctx).second_line);
        let line = Rect::from_center_size(middle, vec2(beside.width() - 40.0, 48.0));
        self.shell.door_beside(ctx, line, studio);
    }
}
