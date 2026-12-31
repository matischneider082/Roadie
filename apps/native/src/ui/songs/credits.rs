//! "About the sounds": who recorded the instruments and drew the letters. Some licences ask for this.

use super::WIDTH;
use crate::{
    theme::{self, size},
    ui::{
        ai::parts::{aloud, link_that_says, takes_over},
        typing::shortcut,
        widgets::{form, line, Button, Icon, Sheet, Side},
    },
};
use eframe::egui::{
    accesskit::Role, pos2, text::LayoutJob, vec2, Align2, Context, Id, OpenUrl, Rect, Ui,
};
use rh_model::InstrumentInfo;

/// The letters on the screen, each with its makers and licence.
const FONTS: [(&str, &str); 2] = [
    (
        "Barlow",
        "By The Barlow Project Authors (https://github.com/jpt/barlow), SIL Open Font License 1.1.",
    ),
    (
        "Hack, Noto Emoji, Ubuntu",
        "For signs that Barlow lacks. Hack by Source Foundry Authors, MIT licence, from Bitstream Vera. Noto \
         Emoji by Google, SIL Open Font License 1.1. Ubuntu by Canonical, Ubuntu Font Licence 1.0. Some \
         symbols by John Slegers, MIT licence.",
    ),
];

/// Where the player goes from here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leave {
    Stay,
    /// Back to the songs.
    Back,
    Close,
}

pub fn show(ctx: &Context, instruments: &[InstrumentInfo]) -> Leave {
    let mut back = false;
    let sheet = Sheet::new("About the sounds").side(Side::Left).width(WIDTH);
    let close = sheet.show(ctx, |ui| {
        let row = form::row(ui, size::TOUCH);
        let button = Button::new("Back to your songs")
            .icon(Icon::ChevronLeft)
            .icon_size(16.0);
        let wide = button.size(ui).x;
        let at = row.min - vec2(Button::AIR, 0.0);
        let at = Rect::from_min_size(at, vec2(wide, row.height()));
        back = button.at(ui, at).clicked();
        ui.add_space(10.0);
        content(ui, instruments);
    });
    match (back, close) {
        (true, _) => Leave::Back,
        (_, true) => Leave::Close,
        _ => Leave::Stay,
    }
}

fn content(ui: &mut Ui, instruments: &[InstrumentInfo]) {
    form::heading(ui, "Recorded instruments", true);
    if instruments.is_empty() {
        form::note(
            ui,
            "None in this version. Every sound is made by the app itself, while you play.",
        );
    } else {
        form::note(
            ui,
            "Some sounds are built from recordings that these people made and gave away. All others are made by \
             the app itself, while you play.",
        );
        ui.add_space(4.0);
        for (names, credit) in by_credit(instruments) {
            entry(ui, &names.join(", "), credit);
        }
    }
    form::heading(ui, "Typefaces", false);
    for (name, credit) in FONTS {
        entry(ui, name, credit);
    }
}

/// Instruments from the same people are named together, in the order of the library.
fn by_credit(instruments: &[InstrumentInfo]) -> Vec<(Vec<&str>, &str)> {
    let mut groups: Vec<(Vec<&str>, &str)> = Vec::new();
    for info in instruments {
        match groups.iter_mut().find(|g| g.1 == info.credit) {
            Some(group) => group.0.push(&info.name),
            None => groups.push((vec![&info.name], &info.credit)),
        }
    }
    groups
}

/// The pages a credit names, each once, and what to call them: by their host, and several of one host by their address.
fn pages(credit: &str) -> Vec<(&str, &str)> {
    let mut all: Vec<(&str, &str)> = Vec::new();
    for word in credit.split(|c: char| c.is_whitespace() || "()<>".contains(c)) {
        let address = word.trim_end_matches(['.', ',', ';', ':']);
        if all.iter().any(|page| page.0 == address) {
            continue;
        }
        all.extend(host(address).map(|host| (address, host)));
    }
    let hosts: Vec<&str> = all.iter().map(|page| page.1).collect();
    for (address, called) in &mut all {
        if hosts.iter().filter(|host| *host == called).count() > 1 {
            let from = address.find(*called).unwrap_or(0);
            *called = address[from..].trim_end_matches('/');
        }
    }
    all
}

/// Whose page an address leads to. Nothing where that is not plain to see.
fn host(address: &str) -> Option<&str> {
    let safe = address.strip_prefix(SAFE);
    let rest = safe.or_else(|| address.strip_prefix("http://"))?;
    let host = rest.split(['/', '?', '#']).next()?;
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '.' || c == '-';
    let is_plain = host.contains('.') && host.chars().all(plain);
    is_plain.then(|| host.strip_prefix("www.").unwrap_or(host))
}

/// How the addresses begin that the app opens. [`crate::ui::typing::Typing::after`] sees to it.
const SAFE: &str = "https://";

/// A name, and under it who is to thank, with the pages where their work is found.
fn entry(ui: &mut Ui, name: &str, credit: &str) {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        words(ui, name, credit);
        links(ui, name, credit);
    });
}

fn words(ui: &mut Ui, name: &str, credit: &str) {
    let width = ui.available_width();
    let layout = |text: &str, font, ink| {
        let mut job = LayoutJob::simple(text.into(), font, ink, width);
        job.wrap.break_anywhere = false;
        ui.painter().layout_job(job)
    };
    let first = layout(name, theme::medium(size::LABEL + 1.0), theme::IVORY);
    let second = layout(credit, theme::text(size::BODY), theme::QUIET);
    let height = first.size().y + 4.0 + second.size().y + 16.0;
    let (_, rect) = ui.allocate_space(vec2(width, height));
    aloud(ui, rect, name, Role::Label, &format!("{name}. {credit}"));
    let below = rect.top() + 6.0 + first.size().y + 4.0;
    ui.painter()
        .galley(pos2(rect.left(), rect.top() + 6.0), first, theme::IVORY);
    ui.painter()
        .galley(pos2(rect.left(), below), second, theme::QUIET);
}

fn links(ui: &mut Ui, name: &str, credit: &str) {
    let pages = pages(credit);
    if pages.is_empty() {
        return;
    }
    // Their words have air of their own above them.
    ui.add_space(-10.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(28.0, size::GAP);
        for (address, called) in pages {
            let says = format!("{called}, {name}");
            if !address.starts_with(SAFE) {
                copy(ui, address, called, &says);
            } else if link_that_says(ui, called, &says) {
                ui.ctx().open_url(OpenUrl::new_tab(address));
            }
        }
    });
}

/// For a page that the app does not open.
fn copy(ui: &mut Ui, address: &str, called: &str, says: &str) {
    /// Long enough to notice, short enough to copy again.
    const SAID: f64 = 2.5;
    let (label, says) = (format!("Copy {called}"), format!("Copy {says}"));
    let id = Id::unique(("copied", &says));
    let now = ui.input(|i| i.time);
    let is_copied = ui
        .data(|d| d.get_temp(id))
        .is_some_and(|at: f64| now - at < SAID);
    let button = |label, icon| Button::new(label).icon(icon).icon_size(18.0);
    let deed = button(&label, Icon::Duplicate).says(&says);
    let deed = if is_copied {
        ui.ctx().request_repaint_after_secs(0.3);
        // As wide as before, so that nothing beside it moves.
        button("Copied", Icon::Check).min_size(deed.size(ui)).left()
    } else {
        deed
    };
    let response = deed.under(ui);
    takes_over(ui, &says, &response);
    if response.clicked() {
        ui.ctx().copy_text(address.into());
        ui.data_mut(|d| d.insert_temp(id, now));
    }
}

/// What the keys of the computer keyboard do, for the songs sheet.
pub fn shortcuts(ui: &mut Ui, list: &[(&str, &str)]) {
    ui.spacing_mut().item_spacing.y = 0.0;
    for (keys, does) in list {
        let keys = shortcut(keys);
        let row = form::row(ui, 32.0);
        let font = theme::label(size::LABEL);
        let at = row.left_center();
        line(
            ui.painter(),
            at,
            Align2::LEFT_CENTER,
            &keys,
            &font,
            theme::IVORY,
            160.0,
        );
        let font = theme::text(size::LABEL);
        let at = pos2(row.left() + 170.0, row.center().y);
        let room = row.right() - at.x;
        line(
            ui.painter(),
            at,
            Align2::LEFT_CENTER,
            does,
            &font,
            theme::QUIET,
            room,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{tests::Stage, typing::pretend as desk, OpenSheet};
    use eframe::egui::{accesskit::Role, Key, Modifiers};

    fn info(name: &str, credit: &str) -> InstrumentInfo {
        InstrumentInfo {
            id: name.to_lowercase(),
            name: name.into(),
            category: rh_model::Category::Keys,
            blurb: String::new(),
            low_key: 0,
            high_key: 127,
            size_mb: 1.0,
            credit: credit.into(),
        }
    }

    /// The page in the smallest window, with these instruments or with those of the app.
    fn page(name: &str, instruments: Option<Vec<InstrumentInfo>>) -> Stage {
        let mut stage = Stage::new(&format!("credits-{name}"));
        stage.screen = vec2(1140.0, 660.0);
        stage.ui.pretend.instruments = instruments;
        stage.ui.state.sheet = Some(OpenSheet::Credits);
        stage.rest(30);
        stage
    }

    #[test]
    fn a_page_that_a_credit_names_opens_with_one_tap() {
        let credit = "By somebody (https://www.example.com/pianos/), CC0 1.0. Shortened.";
        let mut stage = page("open", Some(vec![info("Grand", credit)]));
        stage.tap(Role::Link, "example.com, Grand");
        assert_eq!(desk::pages(), ["https://www.example.com/pianos/"]);
        assert_eq!(stage.ui.state.sheet, Some(OpenSheet::Credits));
    }

    #[test]
    fn a_page_that_the_app_does_not_open_can_be_copied() {
        let credit = "By two people of a studio (CC0 1.0), http://example.com/strings.html";
        let more = format!("{credit}, shortened");
        let all = vec![info("Strings", credit), info("Brass", &more)];
        let mut stage = page("copy", Some(all));
        stage.tap(Role::Button, "Copy example.com, Strings");
        assert_eq!(desk::copied(), "http://example.com/strings.html");
        assert!(stage.has("Copied") && !stage.has("Copy example.com, Strings"));
        assert!(stage.has("Copy example.com, Brass"), "that one was not");
        stage.wait(3.0);
        assert!(stage.has("Copy example.com, Strings"));
        assert_eq!(desk::pages(), [""; 0]);

        // The keys stay where they are.
        let focused = |stage: &Stage| {
            let has = stage.ctx.memory(|m| m.focused())?;
            stage.ctx.read_response(has).map(|response| response.rect)
        };
        let there = stage.find(Role::Button, "Copy example.com, Strings");
        while focused(&stage) != Some(there) {
            stage.key(Modifiers::NONE, Key::Tab);
        }
        stage.key(Modifiers::NONE, Key::Enter);
        assert!(stage.has("Copied"));
        assert_eq!(focused(&stage), Some(there));
        stage.wait(3.0);
        assert_eq!(focused(&stage), Some(there));
    }

    #[test]
    fn a_page_is_called_by_its_host_and_two_of_one_host_by_their_addresses() {
        let credit = "One (https://www.example.org/), after two (https://example.com/a/b), \
                      https://example.com/c; and once more https://example.com/a/b.";
        let named = [
            ("https://www.example.org/", "example.org"),
            ("https://example.com/a/b", "example.com/a/b"),
            ("https://example.com/c", "example.com/c"),
        ];
        assert_eq!(pages(credit), named);
        // A name before an @ is not whose page it is.
        assert_eq!(pages("https://example.com@example.org/"), []);
        assert_eq!(
            pages("No page, file://here, https:// and https://nowhere"),
            []
        );
    }

    #[test]
    fn every_page_in_the_credits_of_the_app_is_within_reach() {
        let mut stage = page("all", None);
        let all = stage.studio().catalog().instruments.clone();
        let groups = by_credit(&all);
        let credits = groups.iter().map(|group| group.1);
        let credits: Vec<&str> = credits.chain(FONTS.map(|font| font.1)).collect();
        let addresses: usize = credits.iter().map(|c| c.matches("://").count()).sum();
        assert!(addresses > 30, "{credits:?}");

        let named = |c: &&(Role, String, Rect)| {
            c.0 == Role::Link || c.0 == Role::Button && c.1.starts_with("Copy ")
        };
        let there: Vec<_> = stage.controls.iter().filter(named).cloned().collect();
        assert_eq!(there.len(), addresses, "{there:?}");
        let text = 36.0..=WIDTH - 28.0;
        for (i, (_, name, place)) in there.iter().enumerate() {
            assert!(place.height() >= size::TOUCH, "{name} {place}");
            assert!(place.right() <= *text.end() + 1.0, "{name} {place}");
            for (_, other, beside) in &there[..i] {
                assert_ne!(name, other);
                let apart = place.expand(size::GAP - 0.5);
                assert!(!apart.intersects(*beside), "{name} is too close to {other}");
            }
        }
    }

    #[test]
    fn the_keys_lead_to_a_page_and_open_it() {
        let credit = "By somebody (https://example.com/one).";
        let long = "This one names nobody's page. ".repeat(40);
        let all = vec![info("Long", &long), info("Grand", credit)];
        let mut stage = page("keys", Some(all));
        let is_in_sight = |stage: &Stage| {
            let place = stage.find(Role::Link, "example.com, Grand");
            place.bottom() < stage.screen.y
        };
        assert!(!is_in_sight(&stage), "it is further down");
        for _ in 0..4 {
            stage.key(Modifiers::NONE, Key::Tab);
            stage.rest(30);
            if stage.ctx.memory(|m| m.focused()).is_some() && is_in_sight(&stage) {
                break;
            }
        }
        assert!(is_in_sight(&stage));
        stage.key(Modifiers::NONE, Key::Enter);
        assert_eq!(desk::pages(), ["https://example.com/one"]);
    }

    #[test]
    fn instruments_of_the_same_people_are_named_together() {
        let all = [
            info("Grand", "Ana"),
            info("Cello", "Ben"),
            info("Upright", "Ana"),
        ];
        let groups = by_credit(&all);
        assert_eq!(groups[0], (vec!["Grand", "Upright"], "Ana"));
        assert_eq!(groups[1], (vec!["Cello"], "Ben"));
    }
}
