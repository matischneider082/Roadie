//! The look of docs/develop/look.md: one sheet of deep slate enamel. Colours, type, the measures of the window at its two
//! widths, and an egui style made for fingers.
//!
//! Nothing sits in a box. What is drawn with these is in [`crate::ui::widgets`].

use eframe::egui::{
    self,
    epaint::{CornerRadius, FontFamily, FontId, RectShape, Stroke},
    style::ScrollStyle,
    Align2, Color32, Context, FontData, FontDefinitions, Margin, Painter, Pos2, Rect, Shadow,
    TextStyle, Vec2,
};
use std::time::{Duration, Instant};

/// The window: light falls on it from above. [`crate::ui::widgets::ground`] paints it.
pub const TOP: Color32 = Color32::from_rgb(0x21, 0x27, 0x26);
/// The same, flat, for whatever covers a part of the window and scrolls.
pub const GROUND: Color32 = Color32::from_rgb(0x1b, 0x20, 0x1f);
/// The lower end of the window, and letters on something bright.
pub const LOW: Color32 = Color32::from_rgb(0x16, 0x1a, 0x1a);
/// Behind the strings: a little darker than anything around it.
pub const NECK: Color32 = Color32::from_rgb(0x11, 0x15, 0x15);
/// Names, deeds, values, handles, the playhead, what is selected.
pub const IVORY: Color32 = Color32::from_rgb(0xf1, 0xec, 0xe0);
/// What can be chosen: sounds, categories, views.
pub const CHOICE: Color32 = Color32::from_rgb(0xc3, 0xc9, 0xc5);
/// Descriptions, second lines, meters, notes without a string. Never below [`size::SMALL`].
pub const QUIET: Color32 = Color32::from_rgb(0xa3, 0xaa, 0xa7);
/// Drawn but off: tracks of sliders, dark lamps, rings of knobs, whatever cannot be used now. Never a text that
/// has to be read.
pub const ENGRAVED: Color32 = Color32::from_rgb(0x70, 0x7a, 0x77);
/// Fret wires, bar lines, dividers.
pub const HAIR: Color32 = Color32::from_rgb(0x46, 0x50, 0x4d);
/// Regions and text fields.
pub const BODY: Color32 = Color32::from_rgb(0x2a, 0x31, 0x30);
/// Under a finger, an open menu, a selected region.
pub const TOUCH: Color32 = Color32::from_rgb(0x37, 0x40, 0x3e);
/// The same where [`TOUCH`] is the ground already: a finger on a row of a menu.
pub const TOUCH_TWICE: Color32 = Color32::from_rgb(0x4a, 0x54, 0x51);
/// It means "on", and nothing else.
pub const LAMP: Color32 = Color32::from_rgb(0xff, 0xc7, 0x74);
/// Around a lamp that is lit, and in the glass of the valves.
pub const HALO: Color32 = Color32::from_rgb(0xff, 0x9a, 0x3c);
/// Recording, and nothing else.
pub const RECORD: Color32 = Color32::from_rgb(0xff, 0x4b, 0x40);
/// Roadie, the pick: what it is made of, the window its eyes are in, and their light.
pub const PICK: Color32 = Color32::from_rgb(0x35, 0xd3, 0xbd);
pub const PICK_WINDOW: Color32 = Color32::from_rgb(0x14, 0x10, 0x0f);
pub const PICK_EYES: Color32 = Color32::from_rgb(0xff, 0xf3, 0xdc);

/// String 1 (high e) first.
const STRINGS: [Color32; 6] = [
    Color32::from_rgb(0xb6, 0x8b, 0xf5),
    Color32::from_rgb(0x54, 0xa8, 0xee),
    Color32::from_rgb(0x62, 0xc6, 0x84),
    Color32::from_rgb(0xe9, 0xd2, 0x51),
    Color32::from_rgb(0xf3, 0x9b, 0x43),
    Color32::from_rgb(0xf0, 0x68, 0x5b),
];

/// Colour of a string as guitarists count them: 1 is the high e, 6 the low E. Anything else, such
/// as the 0 of a note without a string, is quiet.
pub fn string_color(string: u8) -> Color32 {
    (string as usize)
        .checked_sub(1)
        .and_then(|i| STRINGS.get(i))
        .copied()
        .unwrap_or(QUIET)
}

/// A colour with a share of another one in it, as in the drawings of the design.
pub fn mix(color: Color32, other: Color32, share: f32) -> Color32 {
    color.lerp_to_gamma(other, share)
}

/// A string that nobody plays.
pub fn at_rest(color: Color32) -> Color32 {
    mix(color, GROUND, 0.42)
}

/// A note that was recorded and does not sound now.
pub fn recorded(color: Color32) -> Color32 {
    mix(color, GROUND, 0.10)
}

/// Lengths in logical pixels that are the same in every window.
pub mod size {
    /// Smallest side of anything touchable.
    pub const TOUCH: f32 = 48.0;
    /// Transport, footswitches and the arrows of the sound.
    pub const TRANSPORT: f32 = 64.0;
    /// Between touchable things.
    pub const GAP: f32 = 8.0;
    /// Of what shows under a finger, of the outline of the keyboard focus and of menus.
    pub const RADIUS: u8 = 8;
    /// Of a text field.
    pub const FIELD: u8 = 6;
    /// Of a region.
    pub const REGION: u8 = 3;

    // Type.
    /// Second lines and the numbers on scales. Nothing is smaller.
    pub const SMALL: f32 = 15.0;
    /// Running text in sheets and panels.
    pub const BODY: f32 = 16.0;
    /// Dense rows of things that can be touched.
    pub const DENSE: f32 = 17.0;
    /// Everything else that can be touched.
    pub const LABEL: f32 = 18.0;
    /// The three views.
    pub const VIEW: f32 = 20.0;
    pub const TITLE: f32 = 22.0;
    pub const HEADING: f32 = 30.0;
}

/// What depends on the width of the window. There are two sets and nothing in between, so that letters come in few
/// sizes: the font texture stays small, and nothing changes its size bit by bit.
#[derive(Debug, PartialEq)]
pub struct Measures {
    pub wide: bool,
    /// From the left edge of the window to the first letter of everything. Lamps hang in this margin.
    pub left: f32,
    /// From the right edge of the window to the end of everything.
    pub right: f32,
    /// The middle of the line with the transport.
    pub first_line: f32,
    /// The middle of the line with the views.
    pub second_line: f32,
    /// Where a view begins.
    pub content: f32,
    /// Where the right part of a window that is `drawn` wide begins, see [`Measures::column`].
    column: f32,
    /// The width for which the design was drawn.
    drawn: f32,
    /// Between the three views.
    pub views: f32,
    /// Between other words to choose from.
    pub words: f32,
    /// Between the words of long rows.
    pub dense: f32,
    /// The name of a sound: the first of these that fits.
    pub names: [f32; 5],
    /// The same below a pinned song.
    pub names_low: [f32; 3],
    /// Bar and beat.
    pub place: f32,
    /// The chord above the neck, and on the strip at the foot of a view.
    pub chord: f32,
    pub chord_low: f32,
    /// The sounds in the list.
    pub list: f32,
    /// What a sound is good for, and other sentences.
    pub about: f32,
    /// The value and the name of a slider.
    pub value: f32,
    pub name: f32,
    /// Radius of a knob.
    pub knob: f32,
    /// Between two strings, and with the pedalboard above them.
    pub pitch: f32,
    pub pitch_low: f32,
}

pub static WIDE: Measures = Measures {
    wide: true,
    left: 48.0,
    right: 40.0,
    first_line: 40.0,
    second_line: 100.0,
    content: 124.0,
    column: 920.0,
    drawn: 1536.0,
    views: 38.0,
    words: 34.0,
    dense: 30.0,
    names: [36.0, 32.0, 28.0, 22.0, 16.0],
    names_low: [32.0, 24.0, 16.0],
    place: 54.0,
    chord: 44.0,
    chord_low: 30.0,
    list: 25.0,
    about: 20.0,
    value: 24.0,
    name: 19.0,
    knob: 27.0,
    pitch: 44.0,
    pitch_low: 38.0,
};

pub static NARROW: Measures = Measures {
    wide: false,
    left: 36.0,
    right: 28.0,
    first_line: 38.0,
    second_line: 96.0,
    content: 120.0,
    column: 700.0,
    drawn: 1180.0,
    views: 32.0,
    words: 26.0,
    dense: 23.0,
    names: [36.0, 32.0, 28.0, 22.0, 16.0],
    names_low: [32.0, 24.0, 16.0],
    place: 46.0,
    chord: 38.0,
    chord_low: 26.0,
    list: 22.0,
    about: 18.0,
    value: 22.0,
    name: 18.0,
    knob: 22.0,
    pitch: 36.0,
    pitch_low: 32.0,
};

impl Measures {
    /// Where the right part of a window or of a view that is so wide begins: the sliders, the chord. Both parts share
    /// what there is more or less.
    pub fn column(&self, width: f32) -> f32 {
        (self.column + (width - self.drawn) * 0.5).round()
    }
}

/// The measures of a window that is this wide.
pub fn measures_at(width: f32) -> &'static Measures {
    /// From here on there is room for the larger set.
    const FROM: f32 = 1400.0;
    if width >= FROM {
        &WIDE
    } else {
        &NARROW
    }
}

/// The measures of this window.
pub fn measures(ctx: &Context) -> &'static Measures {
    measures_at(ctx.content_rect().width())
}

const MEDIUM: &str = "barlow-medium";
const TOUCHED: &str = "barlow-semi-condensed-medium";
const SOUNDING: &str = "barlow-semi-condensed-semibold";

/// Barlow Regular, for whatever is read.
pub fn text(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
/// Barlow Medium, for names: of the sound, the song, a track, a person.
pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(MEDIUM.into()))
}
/// Barlow Semi Condensed Medium, for whatever is touched, and for numbers.
pub fn label(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(TOUCHED.into()))
}
/// Barlow Semi Condensed SemiBold, for what sounds at this moment: the chord, the letters on played notes.
pub fn sounding(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(SOUNDING.into()))
}

/// Ask for the next picture of something that moves, in time for the next one the screen shows. The window
/// does not wait for the screen, so asking for one at once would draw as fast as the computer can.
pub fn keep_moving(ctx: &egui::Context) {
    let hz = ctx.input(|i| i.viewport().monitor_refresh_rate);
    let began: Option<Instant> = ctx.data(|d| d.get_temp(began_id()));
    ctx.request_repaint_after(until_next(hz, began.map(|began| began.elapsed())));
}

/// The window begins to draw a picture. Lets [`keep_moving`] know how much of the time is gone already.
pub fn picture_begins(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(began_id(), Instant::now()));
}

fn began_id() -> egui::Id {
    egui::Id::unique("picture began")
}

/// How long to wait from here on, on a screen that shows `hz` pictures a second.
fn until_next(hz: Option<f32>, spent: Option<Duration>) -> Duration {
    const USUAL: f32 = 60.0;
    /// Beyond this nobody sees a difference, and every second or third picture will do.
    const ENOUGH: f32 = 150.0;
    /// A picture takes about this long itself.
    const TYPICAL: Duration = Duration::from_micros(2500);
    let hz = hz.filter(|hz| (24.0..=1000.0).contains(hz));
    let hz = hz.unwrap_or(USUAL);
    let period = Duration::from_secs_f32((hz / ENOUGH).ceil() / hz);
    let left = period.saturating_sub(spent.unwrap_or(TYPICAL));
    // Other programs want to draw as well.
    left.max(Duration::from_millis(1))
}

/// Whether things may move on their own. False when animations are switched off in the system; then a
/// state is shown without pulsing.
pub fn motion() -> bool {
    use std::sync::OnceLock;
    static MOTION: OnceLock<bool> = OnceLock::new();
    *MOTION.get_or_init(crate::host::system::wants_motion)
}

/// Give egui our fonts, colours and touch-friendly sizes. Call once at start-up.
pub fn install(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    ctx.set_theme(egui::Theme::Dark);
    ctx.options_mut(|o| {
        o.zoom_with_keyboard = false;
        // Fingers wobble and rest longer than a mouse.
        o.input_options.max_click_dist = 14.0;
        // Someone who presses slowly still means it.
        o.input_options.max_click_duration = f64::INFINITY;
    });
    ctx.all_styles_mut(style);
}

fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    // egui's own fonts stay as a fallback for symbols Barlow lacks.
    let fallback = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let mut add = |family: FontFamily, name: &str, data: &'static [u8]| {
        fonts
            .font_data
            .insert(name.into(), FontData::from_static(data).into());
        let chain = std::iter::once(name.to_string())
            .chain(fallback.iter().cloned())
            .collect();
        fonts.families.insert(family, chain);
    };
    macro_rules! barlow {
        ($file:literal) => {
            include_bytes!(concat!("../../../assets/fonts/", $file, ".ttf"))
        };
    }
    add(
        FontFamily::Proportional,
        "barlow",
        barlow!("Barlow-Regular"),
    );
    add(
        FontFamily::Name(MEDIUM.into()),
        MEDIUM,
        barlow!("Barlow-Medium"),
    );
    add(
        FontFamily::Name(TOUCHED.into()),
        TOUCHED,
        barlow!("BarlowSemiCondensed-Medium"),
    );
    add(
        FontFamily::Name(SOUNDING.into()),
        SOUNDING,
        barlow!("BarlowSemiCondensed-SemiBold"),
    );
    fonts
}

/// The soft shadow under a menu, which is the only one there is.
pub const SHADOW: Shadow = Shadow {
    offset: [0, 10],
    blur: 36,
    spread: 0,
    color: Color32::from_rgba_premultiplied(5, 8, 7, 150),
};

/// Our own controls draw themselves. This is for what egui draws: the cursor in a text field, the bar beside a list.
fn style(style: &mut egui::Style) {
    style.text_styles = [
        (TextStyle::Small, text(size::SMALL)),
        (TextStyle::Body, text(size::BODY)),
        (TextStyle::Monospace, label(size::BODY)),
        (TextStyle::Button, label(size::LABEL)),
        (TextStyle::Heading, medium(size::HEADING)),
    ]
    .into();
    style.drag_value_text_style = TextStyle::Button;
    style.animation_time = 0.12;

    let spacing = &mut style.spacing;
    spacing.item_spacing = Vec2::splat(size::GAP);
    spacing.button_padding = Vec2::new(16.0, 10.0);
    spacing.interact_size = Vec2::splat(size::TOUCH);
    spacing.window_margin = Margin::same(20);
    spacing.menu_margin = Margin::same(8);
    // A thin line that takes no room. It is there all the time, as a finger cannot find out by hovering that there
    // is more.
    let mut scroll = ScrollStyle::floating();
    (scroll.bar_width, scroll.floating_width) = (5.0, 2.5);
    (scroll.bar_inner_margin, scroll.handle_min_length) = (0.0, 32.0);
    scroll.foreground_color = false;
    scroll.active_background_opacity = 0.0;
    scroll.interact_background_opacity = 0.0;
    scroll.dormant_handle_opacity = 0.8;
    scroll.active_handle_opacity = 0.8;
    scroll.fade.strength = 0.0;
    spacing.scroll = scroll;

    let interaction = &mut style.interaction;
    interaction.interact_radius = 8.0;
    interaction.resize_grab_radius_side = 16.0;
    interaction.resize_grab_radius_corner = 24.0;
    // Dragging across a label must scroll, not select its text.
    interaction.selectable_labels = false;

    let radius = CornerRadius::same(size::RADIUS);
    let visuals = &mut style.visuals;
    visuals.dark_mode = true;
    visuals.override_text_color = None;
    visuals.weak_text_color = Some(QUIET);
    visuals.panel_fill = GROUND;
    visuals.window_fill = TOUCH;
    visuals.window_stroke = Stroke::NONE;
    visuals.window_corner_radius = radius;
    visuals.menu_corner_radius = radius;
    visuals.window_shadow = SHADOW;
    visuals.popup_shadow = SHADOW;
    visuals.faint_bg_color = BODY;
    visuals.extreme_bg_color = BODY;
    visuals.hyperlink_color = IVORY;
    visuals.warn_fg_color = IVORY;
    visuals.error_fg_color = IVORY;
    visuals.selection.bg_fill = mix(TOUCH, IVORY, 0.18);
    visuals.selection.stroke = Stroke::new(1.0, IVORY);
    visuals.text_cursor.stroke = Stroke::new(2.0, IVORY);

    let widgets = &mut visuals.widgets;
    for (widget, fill) in [
        (&mut widgets.noninteractive, GROUND),
        (&mut widgets.inactive, ENGRAVED),
        // Hovering changes nothing: a finger cannot hover, so it must not carry meaning.
        (&mut widgets.hovered, ENGRAVED),
        (&mut widgets.active, QUIET),
        (&mut widgets.open, TOUCH),
    ] {
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.bg_stroke = Stroke::NONE;
        widget.fg_stroke = Stroke::new(1.5, IVORY);
        widget.corner_radius = radius;
        widget.expansion = 0.0;
    }
}

/// Fill a rectangle that moves. Others are snapped to whole pixels, which keeps their edges sharp but would
/// make a slow movement stutter.
pub fn moving_rect(painter: &Painter, rect: Rect, radius: impl Into<CornerRadius>, color: Color32) {
    painter.add(RectShape::filled(rect, radius, color).with_round_to_pixels(false));
}

/// Every figure gets the same cell, and the point between them a little less than it takes.
fn cell(c: char, digit: f32, own: f32) -> f32 {
    if c.is_ascii_digit() {
        digit
    } else {
        own * 0.86
    }
}

/// The width [`tabular`] takes for this text.
pub fn tabular_width(painter: &Painter, text: &str, font: &FontId) -> f32 {
    let widths = |c: char| painter.fonts_mut(|f| f.glyph_width(font, c));
    let digit = ('0'..='9').map(widths).fold(0.0, f32::max);
    text.chars().map(|c| cell(c, digit, widths(c))).sum()
}

/// Barlow has more room above its capitals than below its figures, so the letters of a row of text stand a little too
/// low for something that is centred beside them. This moves the middle of capitals and figures to where the middle
/// of the row would be.
pub fn lift(anchor: Align2, size: f32) -> f32 {
    if anchor.y() == egui::Align::Center {
        size * -0.05
    } else {
        0.0
    }
}

/// Draw text with figures of equal width, so that a running counter does not jitter. Returns the
/// space it took, which depends only on the number of digits.
pub fn tabular(
    painter: &Painter,
    pos: Pos2,
    anchor: Align2,
    text: &str,
    font: FontId,
    color: Color32,
) -> Rect {
    let widths = |c: char| painter.fonts_mut(|f| f.glyph_width(&font, c));
    let digit = ('0'..='9').map(widths).fold(0.0, f32::max);
    let advance = |c: char| cell(c, digit, widths(c));
    let width = tabular_width(painter, text, &font);
    let height = painter.fonts_mut(|f| f.row_height(&font));
    let rect = anchor.anchor_size(pos, Vec2::new(width, height));
    let rect = rect.translate(Vec2::new(0.0, lift(anchor, font.size)));
    let mut x = rect.left();
    for c in text.chars() {
        let step = advance(c);
        painter.text(
            Pos2::new(x + step / 2.0, rect.top()),
            Align2::CENTER_TOP,
            c,
            font.clone(),
            color,
        );
        x += step;
    }
    rect
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_are_numbered_like_guitarists_do() {
        assert_eq!(
            string_color(6),
            Color32::from_rgb(0xf0, 0x68, 0x5b),
            "low E is red"
        );
        assert_eq!(
            string_color(1),
            Color32::from_rgb(0xb6, 0x8b, 0xf5),
            "high e is violet"
        );
        assert_eq!(string_color(0), QUIET);
        assert_eq!(string_color(7), QUIET);
    }

    #[test]
    fn pictures_follow_the_screen() {
        let ms = |hz, spent: f32| {
            let spent = Duration::from_secs_f32(spent / 1000.0);
            until_next(hz, Some(spent)).as_secs_f32() * 1000.0
        };
        let near = |a: f32, b: f32| (a - b).abs() < 0.05;
        assert!(near(ms(Some(60.0), 3.0), 13.67));
        assert!(near(ms(Some(120.0), 3.0), 5.33));
        assert!(near(ms(Some(144.0), 0.0), 6.94));
        assert!(near(ms(Some(240.0), 0.0), 8.33), "every second one");
        for unknown in [None, Some(0.0), Some(f32::NAN), Some(1e9)] {
            assert!(near(ms(unknown, 0.0), 16.67), "{unknown:?}");
        }
        // A picture that took too long is no reason to draw without a pause.
        assert!(near(ms(Some(60.0), 40.0), 1.0));
    }

    #[test]
    fn counters_do_not_jitter_and_every_font_loads() {
        let ctx = egui::Context::default();
        install(&ctx);
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let painter = ui.painter();
            for font in [text(16.0), medium(16.0), label(40.0), sounding(16.0)] {
                let width = |t: &str| {
                    tabular(
                        painter,
                        Pos2::ZERO,
                        Align2::LEFT_TOP,
                        t,
                        font.clone(),
                        IVORY,
                    )
                    .width()
                };
                assert!((width("111.1") - width("088.4")).abs() < 0.01, "{font:?}");
                assert!(width("0") > 4.0, "{font:?} has no figures");
            }
        });
        output.textures_delta.clear();
    }
}
