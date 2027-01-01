//! What the player sees while recording is about to start.

use super::{aloud, pulse, Shell};
use crate::{
    studio::Studio,
    theme::{self, size},
    ui::widgets::{line, line_width},
};
use eframe::egui::{
    accesskit::Role, emath::TSTransform, pos2, vec2, Align2, FontId, Painter, Pos2, Rect, Sense,
    Shape, Ui, WidgetInfo,
};
use rh_model::TransportState;

const WAITING: &str = "Waiting for your first note";
const STOPS: &str = "Tap Stop to cancel.";

/// The largest letters that egui draws are this many physical pixels high, and higher ones are missing without a word.
const HIGHEST: f32 = 1000.0;
/// How high a figure is, as a share of the size of its font, with a little to spare.
const FIGURE: f32 = 0.76;

/// The size in which figures as large as `size` are drawn, and how much they are enlarged after that.
fn drawn(size: f32, pixels_per_point: f32) -> (f32, f32) {
    let largest = HIGHEST / (FIGURE * pixels_per_point);
    let drawn = size.min(largest);
    (drawn, size / drawn)
}

/// A number with its middle here, however large it is.
fn figure(painter: &Painter, middle: Pos2, text: &str, size: f32) {
    let (drawn, larger) = drawn(size, painter.pixels_per_point());
    let galley = painter.layout_no_wrap(text.into(), theme::label(drawn), theme::IVORY);
    let lift = theme::lift(Align2::CENTER_CENTER, drawn);
    let at = middle - galley.size() / 2.0 + vec2(0.0, lift);
    let mut shape = Shape::galley(at, galley, theme::IVORY);
    // Around its middle.
    let away = middle.to_vec2() * (1.0 - larger);
    shape.transform(TSTransform::new(away, larger));
    painter.add(shape);
}

/// The same for those who listen to the screen, as soon as it stands there or changes.
fn told(ui: &Ui, rect: Rect, role: Role, words: &str, at_once: bool) {
    let id = ui.unique_id().with(("told", role));
    let response = ui.interact(rect, id, Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(role, true, words));
    aloud(ui, &response, at_once);
}

/// How the sentence and the way out of it stand in the free part of a line.
struct InLine {
    font: FontId,
    how: FontId,
    /// Both of them on one line.
    beside: bool,
    /// From the light to the end of the words.
    wide: f32,
}

impl InLine {
    /// From the edge of the light to the words.
    const LIGHT: f32 = 26.0;
    const APART: f32 = 14.0;

    /// All the ways, from the largest letters on.
    fn ways(ui: &Ui) -> impl Iterator<Item = Self> + '_ {
        let wide = |words: &str, font: &FontId| line_width(ui.painter(), words, font).ceil();
        let ways = [
            (size::TITLE, true),
            (size::LABEL, true),
            (size::LABEL, false),
            (size::BODY, false),
            (size::SMALL, false),
        ];
        ways.into_iter().map(move |(size, beside)| {
            let font = theme::medium(size);
            let how = theme::text(size.min(if beside { size::BODY } else { size::SMALL }));
            let (a, b) = (wide(WAITING, &font), wide(STOPS, &how));
            let words = if beside {
                a + Self::APART + b
            } else {
                a.max(b)
            };
            let wide = Self::LIGHT + words;
            Self {
                font,
                how,
                beside,
                wide,
            }
        })
    }
}

impl Shell {
    /// One huge number over the whole view. True when it is shown; then the view is not drawn.
    pub fn count_in(&self, ui: &Ui, rect: Rect, studio: &Studio) -> bool {
        let status = studio.status();
        if status.state != TransportState::CountIn {
            return false;
        }
        let look = theme::measures(ui.ctx());
        let painter = ui.painter();
        // As large as the window allows: figures are 0.7 of the size high.
        let words = 64.0;
        let high = rect.height() - words - 8.0;
        let size = high / 0.74;
        let number = status.count_in.max(1).to_string();
        let middle = pos2(rect.center().x, rect.top() + high / 2.0);
        figure(painter, middle, &number, size);
        let (above, below) = rect.split_top_bottom_at_y(rect.bottom() - words);
        told(ui, above, Role::Timer, &number, true);
        let center = Align2::CENTER_CENTER;
        let at = pos2(rect.center().x, rect.bottom() - words / 2.0);
        let font = theme::text(look.about);
        let words = "Recording starts after the count";
        told(ui, below, Role::Status, words, false);
        line(
            painter,
            at,
            center,
            words,
            &font,
            theme::QUIET,
            rect.width(),
        );
        true
    }

    /// Recording waits for the first note: large, in place of the sounds, so that the neck stays
    /// free to play that note on.
    pub fn waiting(ui: &Ui, rect: Rect) {
        const LIGHT: f32 = 12.5;
        let look = theme::measures(ui.ctx());
        let painter = ui.painter();
        let sizes = [68.0, 56.0, 46.0, 40.0];
        let left = rect.left() + look.left;
        let room = rect.right() - look.right - left - 2.0 * LIGHT - 24.0;
        let fits = |s: &f32| line_width(painter, WAITING, &theme::medium(*s)) <= room;
        let font = theme::medium(sizes.into_iter().find(fits).unwrap_or(34.0));
        // On the text edge, like everything else, with the light of the record button before it.
        let y = rect.center().y - 20.0;
        let light = theme::RECORD.gamma_multiply(0.35 + 0.65 * pulse(ui));
        painter.circle_filled(pos2(left + LIGHT, y), LIGHT, light);
        let at = pos2(left + 2.0 * LIGHT + 24.0, y);
        let from = Align2::LEFT_CENTER;
        line(painter, at, from, WAITING, &font, theme::IVORY, room);
        let below = pos2(at.x, y + font.size * 0.5 + 30.0);
        let words = format!("Recording starts when you play. {STOPS}");
        let about = theme::text(look.about);
        let end = line(painter, below, from, &words, &about, theme::QUIET, room);
        let place = Rect::from_min_max(pos2(left, y - font.size), pos2(left + room, end.bottom()));
        let words = format!("{WAITING}. {words}");
        told(ui, place, Role::Status, &words, false);
    }

    /// How wide the free part of the second line has to be for [`Shell::waiting_in_line`].
    pub(super) fn waiting_needs(ui: &Ui) -> f32 {
        InLine::ways(ui).last().map_or(0.0, |least| least.wide)
    }

    /// The same in the free part of the second line, for views that need all their space.
    pub fn waiting_in_line(ui: &Ui, rect: Rect) {
        const LIGHT: f32 = 7.0;
        let fits = |way: &InLine| way.wide <= rect.width();
        let way = InLine::ways(ui).find(fits);
        let Some(way) = way.or_else(|| InLine::ways(ui).last()) else {
            return;
        };
        let painter = ui.painter();
        let wide = way.wide.min(rect.width());
        let place = Rect::from_center_size(rect.center(), vec2(wide, rect.height()));
        // Two lines stand around the middle of the row.
        let (up, down) = if way.beside { (0.0, 0.0) } else { (11.0, 11.0) };
        let first = pos2(place.left() + InLine::LIGHT, place.center().y - up);
        let light = theme::RECORD.gamma_multiply(0.35 + 0.65 * pulse(ui));
        painter.circle_filled(pos2(place.left() + LIGHT, first.y), LIGHT, light);
        let from = Align2::LEFT_CENTER;
        let room = place.right() - first.x + 1.0;
        let said = line(painter, first, from, WAITING, &way.font, theme::IVORY, room);
        let at = if way.beside {
            pos2(said.right() + InLine::APART, first.y)
        } else {
            pos2(first.x, place.center().y + down)
        };
        let room = place.right() - at.x + 1.0;
        line(painter, at, from, STOPS, &way.how, theme::QUIET, room);
        let words = format!("{WAITING}. {STOPS}");
        told(ui, place, Role::Status, &words, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Context, RawInput, ViewportId};

    /// On the 4K screen this is made for as well, where the figure is higher than any letter egui draws.
    #[test]
    fn every_figure_of_the_count_is_there_on_every_screen() {
        for scale in [1.0, 1.25, 2.0, 2.5, 3.0] {
            let ctx = Context::default();
            theme::install(&ctx);
            let mut input = RawInput::default();
            let window = input.viewports.entry(ViewportId::ROOT).or_default();
            window.native_pixels_per_point = Some(scale);
            let mut output = ctx.run_ui(input, |ui| {
                assert_eq!(ui.painter().pixels_per_point(), scale);
                for wanted in [560.0, 900.0, 1040.0, 1500.0] {
                    let (size, larger) = drawn(wanted, scale);
                    assert!((size * larger - wanted).abs() < 0.1);
                    let font = theme::label(size);
                    let all = "0123456789".to_string();
                    let galley = ui.painter().layout_no_wrap(all, font, theme::IVORY);
                    for glyph in &galley.rows[0].glyphs {
                        let there = !glyph.uv_rect.is_nothing();
                        assert!(there, "{} at {size} x {scale}", glyph.chr);
                    }
                }
            });
            output.textures_delta.clear();
        }
    }
}
