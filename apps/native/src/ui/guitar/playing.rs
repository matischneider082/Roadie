//! How notes and strings are read: tuning, transposing, clean-up and velocity feel, and what some controllers need set
//! once.

use super::{choice, set, setup::tuner_button, Kind};
use crate::{
    studio::Studio,
    theme::{self, size},
    ui::{
        frame::note_name,
        widgets::{form, gauge, icon_button, line, paint, switch, Button, Icon},
    },
};
use eframe::egui::{pos2, vec2, Align2, Rect, Ui};
use rh_model::{Action, Cleanup, InputConfig, PickFeel, StringOrder, STRINGS};

/// Open strings, the high e first.
const TUNINGS: [([u8; STRINGS], &str, &str); 5] = [
    ([64, 59, 55, 50, 45, 40], "Standard", ""),
    ([64, 59, 55, 50, 45, 38], "Drop D", ""),
    ([63, 58, 54, 49, 44, 39], "Half step down", ""),
    ([62, 57, 55, 50, 45, 38], "DADGAD", ""),
    ([62, 59, 55, 50, 43, 38], "Open G", ""),
];

/// What the player has opened and put back since the sheet is there.
#[derive(Default)]
pub struct Page {
    /// Whether the settings are open that hardly anybody needs, once the player has opened or closed them.
    unfolded: Option<bool>,
    /// How everything was before it went back to the usual settings.
    mine: Option<InputConfig>,
    /// The button at the foot is called something else since it was pressed with the keys, and should have them again.
    regain: bool,
}

impl Page {
    /// `kind` is what is connected, if anything is. Returns true when the player wants the tuner.
    pub(super) fn show(&mut self, ui: &mut Ui, studio: &mut Studio, kind: Option<Kind>) -> bool {
        // On a keyboard only the neck in the window has strings.
        let keys = kind == Some(Kind::Keyboard);
        let mut to_tuner = !keys && tuning(ui, studio, true);
        transpose(ui, studio, keys);
        clean_up(ui, studio);
        feel(ui, studio);
        to_tuner |= keys && tuning(ui, studio, false);
        self.hardly_ever(ui, studio, keys);
        self.way_back(ui, studio);
        to_tuner
    }

    /// What is set once in the life of a controller, if at all. Each says by what one notices that it is needed.
    fn hardly_ever(&mut self, ui: &mut Ui, studio: &mut Studio, keys: bool) {
        let (config, usual) = (studio.view().input, InputConfig::default());
        let strings = |c: &InputConfig| (c.string_order, c.first_channel);
        let changed =
            config.bend_range != usual.bend_range || (!keys && strings(&config) != strings(&usual));
        let open = self.unfolded.unwrap_or(changed);
        ui.add_space(24.0);
        let button = Button::new("If something sounds wrong").opens().open(open);
        if button.under(ui).clicked() {
            self.unfolded = Some(!open);
        }
        if !open {
            return;
        }
        ui.add_space(12.0);
        form::heading(ui, "Bend range", true);
        let options = [
            (None, "Automatic", ""),
            (Some(2.0), "2", ""),
            (Some(12.0), "12", ""),
            (Some(24.0), "24", ""),
            (Some(48.0), "48", ""),
        ];
        if let Some(range) = choice(ui, "bend range", &options, config.bend_range) {
            set(studio, |c| c.bend_range = range);
        }
        form::note(ui, "In semitones. Change it if bends sound out of tune.");
        if keys {
            return;
        }

        form::heading(ui, "String order", false);
        const WRONG: &str = "if notes show up on the wrong strings";
        let status = studio.status();
        let about = match (config.string_order, status.mode_known, status.high_first) {
            (StringOrder::Auto, false, _) => {
                format!("Found out as you play. Choose one yourself {WRONG}.")
            }
            (StringOrder::Auto, true, high) => {
                let first = if high { "High" } else { "Low" };
                format!(
                    "{first} string first, going by what you played. Choose one yourself {WRONG}."
                )
            }
            _ => format!("Go back to Automatic {WRONG}."),
        };
        let options = [
            (StringOrder::Auto, "Automatic", ""),
            (StringOrder::HighFirst, "High string first", ""),
            (StringOrder::LowFirst, "Low string first", ""),
        ];
        if let Some(order) = choice(ui, "string order", &options, config.string_order) {
            set(studio, |c| c.string_order = order);
        }
        form::note(ui, &about);

        form::heading(ui, "First channel", false);
        let first = config.first_channel;
        let rect = stepper_place(form::row(ui, 56.0));
        let words = first.to_string();
        let step = form::stepper(ui, rect, "First channel", &words, first > 1, first < 16);
        if step != 0 {
            let channel = (first as i32 + step) as u8;
            set(studio, |c| c.first_channel = channel);
        }
        form::note(
            ui,
            "The MIDI channel of the string that comes first. Change it if some strings stay silent.",
        );
    }

    /// What of this page is not as usual, the way back to that, and from there to the player's own again. These
    /// settings are no part of the song, so its Undo leaves them alone.
    fn way_back(&mut self, ui: &mut Ui, studio: &mut Studio) {
        let config = studio.view().input;
        // Nobody means what is on other pages.
        let here = |settings: InputConfig| InputConfig {
            mode: config.mode,
            fret_remote: config.fret_remote,
            sustain_pedal: config.sustain_pedal,
            ..settings
        };
        let changed = changed(&config, &InputConfig::default());
        let (words, label) = if !changed.is_empty() {
            self.mine = None;
            (format!("Changed: {changed}."), "Back to the usual settings")
        } else if self.mine.is_some() {
            ("All of this is as usual.".into(), "Put my settings back")
        } else {
            return;
        };
        ui.add_space(24.0);
        form::note(ui, &words);
        let button = Button::new(label).under(ui);
        if std::mem::take(&mut self.regain) {
            button.request_focus();
        }
        if button.clicked() {
            self.regain = button.has_focus();
            let next = self.mine.take().unwrap_or_else(|| {
                self.mine = Some(config);
                InputConfig::default()
            });
            let config = here(next);
            studio.dispatch(Action::SetInput { config });
        }
    }
}

/// The names of the settings on this page that are not the same: "Tuning, Transpose and Feel".
fn changed(a: &InputConfig, b: &InputConfig) -> String {
    let all = [
        ("Tuning", a.tuning != b.tuning),
        ("Transpose", a.transpose != b.transpose),
        ("Clean-up", a.cleanup != b.cleanup),
        ("Feel", a.feel != b.feel),
        ("Notes follow the string", a.envelope != b.envelope),
        ("Bend range", a.bend_range != b.bend_range),
        ("String order", a.string_order != b.string_order),
        ("First channel", a.first_channel != b.first_channel),
    ];
    let names: Vec<_> = all.iter().filter(|(_, not)| *not).map(|n| n.0).collect();
    match names.as_slice() {
        [] => String::new(),
        [one] => one.to_string(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

/// Returns true when the player wants the tuner.
fn tuning(ui: &mut Ui, studio: &mut Studio, first: bool) -> bool {
    if !first {
        ui.add_space(28.0);
    }
    let top = ui.cursor().min;
    let end = pos2(top.x + ui.available_width(), top.y + size::TOUCH / 2.0);
    ui.add_space(11.0);
    form::heading(ui, "Tuning", true);
    ui.add_space(11.0);
    let to_tuner = tuner_button(ui, end, Align2::RIGHT_CENTER);
    let config = studio.view().input;
    if let Some(tuning) = choice(ui, "tuning", &TUNINGS, config.tuning) {
        set(studio, |c| c.tuning = tuning);
    }
    if let Some(tuning) = strings(ui, config.tuning) {
        set(studio, |c| c.tuning = tuning);
    }
    to_tuner
}

/// Lower and higher by semitones. Only upwards that is what a capo does.
fn transpose(ui: &mut Ui, studio: &mut Studio, first: bool) {
    /// What finds its two signs by name still calls them after a capo.
    const NAME: &str = "Capo";
    form::heading(ui, "Transpose", first);
    let now = studio.view().input.transpose;
    let words = match now {
        1.. => format!("+{now}"),
        0 => "0".to_string(),
        _ => format!("\u{2212}{}", now.unsigned_abs()),
    };
    let about = match now {
        1.. => format!("Sounds like a capo on fret {now}."),
        0 => "In semitones. Raise it to play as if with a capo.".to_string(),
        -1 => "Everything sounds 1 semitone lower.".to_string(),
        _ => format!("Everything sounds {} semitones lower.", now.unsigned_abs()),
    };
    let rect = stepper_place(form::row(ui, 56.0));
    let step = form::stepper(ui, rect, NAME, &words, now > -12, now < 12);
    // The keys and a screen reader know all of it as one control, which is called what stands above it.
    let id = ui.unique_id().with(("stepper", NAME));
    ui.ctx().accesskit_node_builder(id, |node| {
        node.set_label("Transpose");
        node.set_description(about.as_str());
    });
    if step != 0 {
        set(studio, |c| c.transpose = now + step as i8);
    }
    form::note(ui, &about);
}

fn clean_up(ui: &mut Ui, studio: &mut Studio) {
    form::heading(ui, "Clean-up", false);
    let options = [
        (
            Cleanup::Off,
            "Off",
            "You hear everything your controller sends, stray notes too.",
        ),
        (
            Cleanup::Light,
            "Light",
            "Keeps soft notes. Drops only what you clearly did not mean.",
        ),
        (
            Cleanup::Medium,
            "Medium",
            "Removes most stray notes. Very soft playing may lose some.",
        ),
        (
            Cleanup::Strong,
            "Strong",
            "Only clear notes get through. For a firm hand.",
        ),
    ];
    if let Some(cleanup) = choice(ui, "clean-up", &options, studio.view().input.cleanup) {
        set(studio, |c| c.cleanup = cleanup);
    }
}

fn feel(ui: &mut Ui, studio: &mut Studio) {
    form::heading(ui, "Feel", false);
    let config = studio.view().input;
    let options = [
        (
            PickFeel::Auto,
            "Automatic",
            "Learns how hard you play, and gives you the whole range from soft to loud.",
        ),
        (PickFeel::Soft, "Soft", "Light playing still speaks up."),
        (PickFeel::Natural, "Natural", "As hard as you play it."),
        (PickFeel::Firm, "Firm", "Loud notes need a firm touch."),
        (PickFeel::Even, "Even", "Every note is equally loud."),
    ];
    if let Some(feel) = choice(ui, "feel", &options, config.feel) {
        set(studio, |c| c.feel = feel);
    }
    if let Some(envelope) = switch(
        ui,
        "Notes follow the string",
        "They swell and fade as each string does, if it sends one channel per note.",
        config.envelope,
    ) {
        set(studio, |c| c.envelope = envelope);
    }
}

/// For two buttons with a value between them. The glyph of the first one begins at the text edge.
fn stepper_place(row: Rect) -> Rect {
    let before = (row.height() - 24.0) / 2.0;
    Rect::from_min_size(row.min - vec2(before, 0.0), vec2(300.0, row.height()))
}

/// Individual open-string pitch controls, ordered from low E on the left to high e on the right.
fn strings(ui: &mut Ui, tuning: [u8; STRINGS]) -> Option<[u8; STRINGS]> {
    const RANGE: std::ops::RangeInclusive<u8> = 28..=76;
    let row = form::row(ui, 156.0);
    let mut changed = None;
    for (rect, string) in form::cells::<STRINGS>(row).into_iter().zip((1..=6u8).rev()) {
        let i = string as usize - 1;
        let key = tuning[i];
        let button =
            |top: f32| Rect::from_min_size(pos2(rect.left(), top), vec2(rect.width(), size::TOUCH));
        for (at, icon, name, by) in [
            (button(rect.top()), Icon::ChevronUp, "Higher", 1),
            (
                button(rect.bottom() - size::TOUCH),
                Icon::ChevronDown,
                "Lower",
                -1,
            ),
        ] {
            let next = (key as i8 + by) as u8;
            let name = format!("String {string}, {}", name.to_lowercase());
            let button = icon_button(icon, &name).enabled(RANGE.contains(&next));
            if button.at(ui, at).clicked() {
                let mut tuning = tuning;
                tuning[i] = next;
                changed = Some(tuning);
            }
        }
        let font = theme::label(size::TITLE);
        let at = pos2(rect.center().x, rect.center().y - 2.0);
        let name = note_name(key);
        line(
            ui.painter(),
            at,
            Align2::CENTER_CENTER,
            &name,
            &font,
            theme::IVORY,
            rect.width(),
        );
        // As thick as the string.
        let across = rect.center().x - 16.0..=rect.center().x + 16.0;
        let ink = theme::string_color(string);
        paint::across(
            ui.painter(),
            across,
            rect.center().y + 16.0,
            gauge(string),
            ink,
        );
    }
    changed
}
