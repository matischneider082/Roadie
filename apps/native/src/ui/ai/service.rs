//! Who answers: all services, the chosen one with its key and address, and its models.

use super::{
    parts::{
        aloud, asked, entry, field_id, field_place, fold, hint, keep_in_sight, link, name_field,
        say_as, takes_over, title, trouble, way_on, End, IN_USE,
    },
    seen::{Deed, Seen},
    words::{about_service, name_of, what_is_sent, what_it_takes},
    AskPanel, Staged,
};
use crate::{
    host::agent::PAGE,
    studio::ai::{about, Lookup},
    theme::{self, size},
    ui::{
        typing::clipboard_text,
        widgets::{
            field, form, line, paint::side_margin, places, square, switch, text_field, Button,
            Entry, Icon,
        },
        AskPage,
    },
};
use eframe::egui::{
    accesskit::Role, pos2, vec2, Align2, Context, Frame, Key, Margin, Rect, TextEdit, Ui,
};
use rh_ai::provider::{catalogue, ModelInfo, Provider, ProviderInfo};
use zeroize::Zeroize;

/// The one that costs nothing at first comes before the others.
const WITH_KEY: [Provider; 4] = [
    Provider::Gemini,
    Provider::Claude,
    Provider::OpenAi,
    Provider::OpenRouter,
];

/// What is typed on these pages.
#[derive(Default)]
pub(super) struct Forms {
    /// A key on its way to Windows. Erased as soon as it is there, or when the page is left.
    key: String,
    key_problem: Option<String>,
    /// A key is there, and the player is about to give another one.
    changing: bool,
    /// The same, and it is about to be forgotten.
    forgetting: bool,
    address: Option<String>,
    search: String,
    /// The ways for few people are shown, or not. `None` until the player has said so.
    more: Option<bool>,
    /// They have just been opened and shall come into sight.
    opened: bool,
}

impl Forms {
    /// Give the typed key away. When it is refused, the reason stays on the page.
    pub(super) fn hand_over(&mut self, take: impl FnOnce(&str) -> Result<(), String>) -> bool {
        let taken = take(&self.key);
        self.key_problem = taken.as_ref().err().cloned();
        if taken.is_err() {
            self.key.zeroize();
        }
        taken.is_ok()
    }

    /// Forget what was typed, and what egui remembers of it for undo.
    pub(super) fn wipe(&mut self, ctx: &Context) {
        self.key.zeroize();
        TextEdit::store_state(ctx, field_id("key"), Default::default());
        (self.key_problem, self.changing) = (None, false);
        self.forgetting = false;
        self.address = None;
        self.search.clear();
    }

    /// What a picture shows of it.
    pub(super) fn pretend(&mut self, staged: &Staged) {
        (self.forgetting, self.more) = (staged.forgetting, staged.more_ways.then_some(true));
    }

    /// Whether Escape has only closed a question on the page.
    pub(super) fn takes_escape(&mut self) -> bool {
        std::mem::take(&mut self.forgetting)
    }
}

impl AskPanel {
    /// Everyone who can be asked, with what it takes: first what people have anyway, and last what is for few of them.
    pub(super) fn services_page(&mut self, ui: &mut Ui, seen: &Seen, deeds: &mut Vec<Deed>) {
        let wish = self.wish.trim();
        if !wish.is_empty() {
            asked(ui, &format!("Your wish waits here: “{wish}”"));
            ui.add_space(10.0);
        }
        hint(
            ui,
            "A language model turns your words into settings for a sound. Which one can you use?",
        );
        ui.add_space(10.0);
        let (with, state) = match seen.subscription {
            Some(account) => (account.provider.name(), IN_USE),
            None => ("Quickest, with Claude, ChatGPT or Antigravity", ""),
        };
        let name = "Sign in with your subscription";
        if entry(ui, "subscription", name, with, End::Leads(state)).clicked() {
            deeds.push(Deed::Go(AskPage::SignIn));
        }
        ui.add_space(14.0);
        title(ui, "With an API key");
        ui.add_space(4.0);
        hint(
            ui,
            "A key is a long password that a service gives you for other apps. It is paid for apart from a \
             subscription.",
        );
        ui.add_space(size::GAP);
        let in_use = (seen.ready && seen.subscription.is_none()).then_some(seen.who.id);
        for id in WITH_KEY {
            service_entry(ui, about(id), in_use, deeds);
        }
        let others = || catalogue().iter().filter(|i| !WITH_KEY.contains(&i.id));
        let one_is_in_use = others().any(|info| Some(info.id) == in_use);
        let open = self.forms.more.unwrap_or(one_is_in_use);
        if fold(ui, "More ways", open) {
            (self.forms.more, self.forms.opened) = (Some(!open), !open);
        }
        if open {
            let top = ui.cursor().min;
            for info in others() {
                service_entry(ui, info, in_use, deeds);
            }
            if std::mem::take(&mut self.forms.opened) {
                ui.scroll_to_rect(Rect::from_min_max(top, ui.cursor().min), None);
            }
        }
        ui.add_space(14.0);
        title(ui, "The other way round");
        let state = if seen.apps.allowed { "On" } else { "" };
        let does = "It changes your sounds and notes for you";
        if entry(ui, "apps", PAGE, does, End::Leads(state)).clicked() {
            deeds.push(Deed::Go(AskPage::Apps));
        }
    }

    /// One service: its key or address, whether it answers, and which model does.
    pub(super) fn service_page(&mut self, ui: &mut Ui, seen: &Seen, deeds: &mut Vec<Deed>) {
        let who = seen.who;
        let is_claude = who.id == Provider::Claude;
        let by_switch = is_claude && (seen.signed_in == Some(true) || seen.uses_sign_in);
        // About the key, which the sign-in replaces.
        if !seen.uses_sign_in {
            hint(ui, about_service(who));
            let has_accounts = is_claude || matches!(who.id, Provider::OpenAi | Provider::Gemini);
            if has_accounts && !seen.ready && !by_switch {
                if way_on(ui, "Sign in with your subscription instead") {
                    deeds.push(Deed::Go(AskPage::SignIn));
                }
                ui.add_space(10.0);
            } else {
                ui.add_space(18.0);
            }
        }
        if who.edit_address {
            self.address(ui, seen, deeds);
            ui.add_space(18.0);
        }
        if by_switch {
            let about = if seen.signed_in == Some(false) {
                "No sign-in was found on this computer any more. Use a key instead."
            } else {
                "You are signed in with Anthropic's own tools here, so no key is needed."
            };
            let label = "Use this computer's Claude sign-in";
            if let Some(on) = switch(ui, label, about, seen.uses_sign_in) {
                deeds.push(Deed::SignIn(on));
            }
            ui.add_space(14.0);
        }
        if !who.local && !seen.uses_sign_in {
            self.key(ui, seen, deeds);
            ui.add_space(14.0);
        }
        // What comes after the key only matters once there is one.
        if seen.has_key || !who.needs_key || seen.uses_sign_in {
            test(ui, seen, deeds);
            ui.add_space(18.0);
            title(ui, "Model");
            ui.add_space(size::GAP);
            model_button(ui, seen, deeds);
            ui.add_space(20.0);
            title(ui, "Sounds in one answer");
            ui.add_space(size::GAP);
            // The chooser starts at zero and the saved count starts at one.
            let row = form::row(ui, 52.0);
            let on = seen.ideas as usize - 1;
            if let Some(i) = places(ui, row, "ideas", &["One", "Two", "Three"], on) {
                deeds.push(Deed::Ideas(i as u8 + 1));
            }
            ui.add_space(size::GAP);
            hint(
                ui,
                if who.local {
                    "More to choose from takes longer."
                } else {
                    "More to choose from takes longer and costs more."
                },
            );
            ui.add_space(18.0);
        }
        hint(ui, &what_is_sent(who));
    }

    /// The way on, always in sight once the service is set up.
    pub(super) fn service_footer(&mut self, ui: &Ui, rect: Rect, deeds: &mut Vec<Deed>) {
        let place = rect.shrink2(vec2(side_margin(ui), 12.0));
        if Button::new("Sound design").answer().at(ui, place).clicked() {
            self.wants_cursor = true;
            deeds.push(Deed::Go(AskPage::Ask));
        }
    }

    fn address(&mut self, ui: &mut Ui, seen: &Seen, deeds: &mut Vec<Deed>) {
        let place = field_place(ui, "Address");
        let id = field_id("address");
        let mut text = match &self.forms.address {
            Some(typed) => typed.clone(),
            None => seen.service.address.clone(),
        };
        let field = text_field(ui, place, id, &mut text, theme::text(18.0));
        keep_in_sight(ui, &field);
        name_field(ui, id, "Address");
        if field.has_focus() {
            self.forms.address = Some(text);
        } else if let Some(typed) = self.forms.address.take() {
            if typed != seen.service.address {
                deeds.push(Deed::Address(typed));
            }
        }
    }

    /// Explain how long the key is kept without ever showing a saved key.
    fn key(&mut self, ui: &mut Ui, seen: &Seen, deeds: &mut Vec<Deed>) {
        let who = seen.who;
        let storage = seen.key_storage;
        if seen.has_key && !self.forms.changing {
            if self.forms.forgetting {
                return self.forget(ui, deeds);
            }
            let row = form::row(ui, size::TOUCH);
            let (at, from) = (row.left_center(), Align2::LEFT_CENTER);
            let (font, ink) = (theme::medium(18.0), theme::IVORY);
            let said = line(ui.painter(), at, from, "Key", &font, ink, 60.0);
            aloud(ui, said, "key", Role::Heading, "Key");
            let forget = Button::new("Forget").ink(theme::QUIET);
            let change = Button::new("Change");
            let (a, b) = (change.size(ui).x, forget.size(ui).x);
            let y = row.center().y;
            let forget_at =
                Rect::from_center_size(pos2(row.right() + 14.0 - b / 2.0, y), vec2(b, size::TOUCH));
            let change_at =
                Rect::from_center_size(pos2(forget_at.left() - a / 2.0, y), vec2(a, size::TOUCH));
            if change.at(ui, change_at).clicked() {
                self.forms.changing = true;
                ui.memory_mut(|m| m.request_focus(field_id("key")));
            }
            let forget = forget.at(ui, forget_at);
            takes_over(ui, "forget", &forget);
            if forget.clicked() {
                self.forms.forgetting = true;
                ui.ctx().request_repaint();
            }
            hint(ui, storage);
            return;
        }
        let name = if who.needs_key {
            "Key"
        } else {
            "Key, if it needs one"
        };
        let place = field_place(ui, name);
        let paste = Rect::from_min_max(pos2(place.right() - 84.0, place.top()), place.max);
        let place = place.with_max_x(paste.left() - size::GAP);
        let field = key_field(ui, place, &mut self.forms.key);
        keep_in_sight(ui, &field);
        name_field(ui, field_id("key"), name);
        if field.changed() {
            self.forms.key_problem = None;
        }
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let empty = self.forms.key.trim().is_empty();
        // A finger cannot press Ctrl+V.
        let button = Button::new("Paste");
        let next = empty && who.needs_key;
        let button = if next { button.answer() } else { button };
        if button.at(ui, paste).clicked() {
            self.forms.key.zeroize();
            match clipboard_text() {
                Some(text) => {
                    self.forms.key = text;
                    self.save_key = true;
                }
                None => {
                    self.forms.key_problem =
                        Some("There is nothing to paste yet. Copy the key first.".into())
                }
            }
        }
        if let Some(problem) = &self.forms.key_problem {
            ui.add_space(size::GAP);
            trouble(ui, problem);
            ui.add_space(4.0);
        }
        if !who.key_page.is_empty() {
            let text = format!("Create a key at {}", name_of(who));
            if link(ui, &text) {
                deeds.push(Deed::Page(who.key_page.into()));
            }
        } else {
            ui.add_space(size::GAP);
        }
        hint(
            ui,
            &format!("{storage} It is never written into songs, sounds or settings."),
        );
        if !empty || self.forms.changing {
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                let button = Button::new("Use this key").enabled(!empty);
                let button = if empty { button } else { button.answer() };
                self.save_key |= button.show(ui).clicked();
                if self.forms.changing {
                    let button = Button::new("Cancel").ink(theme::QUIET);
                    if button.show(ui).clicked() {
                        self.forms.wipe(ui.ctx());
                    }
                }
            });
        }
        self.save_key |= enter && !empty;
    }

    /// A slip beside "Change" must not cost a key that its service showed only once.
    fn forget(&mut self, ui: &mut Ui, deeds: &mut Vec<Deed>) {
        title(ui, "Key");
        ui.add_space(size::GAP);
        let words = "Forget this key? You need it again to ask for a sound, and many services show a key only once.";
        let font = theme::text(size::LABEL);
        say_as(ui, Role::Alert, words, font, theme::IVORY);
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            let keep = Button::new("Keep it").second().show(ui);
            takes_over(ui, "forget", &keep);
            let forget = Button::new("Forget the key").second().show(ui);
            if forget.clicked() {
                deeds.push(Deed::ForgetKey);
            }
            if keep.clicked() || forget.clicked() {
                self.forms.forgetting = false;
                ui.ctx().request_repaint();
            }
        });
    }

    /// The recommended models first, then everything the service has. Any other name can be typed.
    pub(super) fn models_page(&mut self, ui: &mut Ui, seen: &Seen, deeds: &mut Vec<Deed>) {
        let place = field_place(ui, "Search, or type a name");
        let field = text_field(
            ui,
            place,
            field_id("model"),
            &mut self.forms.search,
            theme::text(18.0),
        );
        name_field(ui, field_id("model"), "Search, or type a name");
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        ui.add_space(16.0);
        let found: &[ModelInfo] = match seen.models {
            Lookup::Done(found) => found,
            _ => &[],
        };
        let known = seen.who.models;
        let (choices, own) = list_models(known, found, &self.forms.search);
        let first = choices.iter().filter(|c| known.iter().any(|k| k.0 == c.0));
        let first = first.count();
        let mut picked = None;
        if let Some(own) = &own {
            let detail = "Use this name as it is";
            if entry(ui, "own", own, detail, End::Nothing).clicked() {
                picked = Some(own.clone());
            }
        }
        for (i, (id, word)) in choices.iter().enumerate() {
            if i == first && first > 0 {
                ui.add_space(14.0);
                title(ui, "All models");
                ui.add_space(4.0);
            }
            let end = if *id == seen.service.model {
                End::Chosen
            } else {
                End::Nothing
            };
            let (name, id) = called(id, word);
            if entry(ui, (i, id), &name, id, end).clicked() {
                picked = Some(choices[i].0.to_string());
            }
        }
        if enter {
            picked = choices.first().map(|c| c.0.to_string()).or(own);
        }
        if let Some(model) = picked {
            deeds.push(Deed::Model(model));
            deeds.push(Deed::Go(AskPage::Service));
        }
        ui.add_space(16.0);
        match seen.models {
            Lookup::NotYet | Lookup::Running => {
                let font = theme::text(size::BODY);
                say_as(ui, Role::Status, "Looking for more", font, theme::QUIET);
            }
            Lookup::Failed(problem) => {
                trouble(ui, &problem.say);
                ui.add_space(12.0);
                if Button::new("Try again").under(ui).clicked() {
                    deeds.push(Deed::LookForModels);
                }
            }
            Lookup::Done(found) if found.is_empty() && seen.who.models.is_empty() => {
                let words = format!(
                    "{} has no models yet. Download one there first, then look again.",
                    name_of(seen.who)
                );
                trouble(ui, &words);
                ui.add_space(12.0);
                if Button::new("Look again").under(ui).clicked() {
                    deeds.push(Deed::LookForModels);
                }
            }
            Lookup::Done(_) => {}
        }
    }
}

/// One that can be asked. A tap leads to its page.
fn service_entry(
    ui: &mut Ui,
    info: &ProviderInfo,
    in_use: Option<Provider>,
    deeds: &mut Vec<Deed>,
) {
    let state = match in_use == Some(info.id) {
        true => IN_USE,
        false => "",
    };
    let takes = what_it_takes(info);
    if entry(ui, info.name, info.name, takes, End::Leads(state)).clicked() {
        deeds.push(Deed::Choose(info.id));
        deeds.push(Deed::Go(AskPage::Service));
    }
}

/// Shows dots. The text is erased by [`Forms::wipe`].
fn key_field(ui: &mut Ui, rect: Rect, text: &mut String) -> eframe::egui::Response {
    field(ui, rect, ui.memory(|m| m.has_focus(field_id("key"))));
    let hint = eframe::egui::RichText::new("Paste it here")
        .font(theme::text(18.0))
        .color(theme::QUIET);
    let edit = TextEdit::singleline(text)
        .id(field_id("key"))
        .password(true)
        .hint_text(hint)
        .font(theme::text(18.0))
        .frame(Frame::NONE)
        .margin(Margin::ZERO)
        .align(Align2::LEFT_CENTER)
        .text_color(theme::IVORY);
    ui.place(rect.shrink2(vec2(14.0, 0.0)), edit)
}

/// Whether the service answers.
fn test(ui: &mut Ui, seen: &Seen, deeds: &mut Vec<Deed>) {
    let running = *seen.test == Lookup::Running;
    let button = match seen.test {
        // Not switched off, which would take the keys from it.
        Lookup::Running => Button::new("Testing").ink(theme::ENGRAVED),
        // Also after a key was refused: a new one may take a minute to start working.
        Lookup::Failed(_) => Button::new("Test again"),
        _ => Button::new("Test"),
    };
    // The next step, while nothing has answered yet.
    let next = !seen.ready && *seen.test == Lookup::NotYet;
    let button = if next { button.answer() } else { button };
    let row = form::row(ui, size::TOUCH);
    // Without a surface its word begins where the lines above it do.
    let before = if next { 0.0 } else { Button::AIR };
    let wide = button.size(ui).x;
    let place = Rect::from_min_size(row.min - vec2(before, 0.0), vec2(wide, size::TOUCH));
    let button = button.at(ui, place);
    takes_over(ui, "test", &button);
    if button.clicked() && !running {
        deeds.push(Deed::Test);
    }
    match seen.test {
        Lookup::Done(said) => {
            let left = place.right() + 14.0;
            let tick = square(pos2(left + 9.0, row.center().y), 22.0);
            Icon::Check.paint(ui.painter(), tick, theme::IVORY);
            let room = row.right() - left - 28.0;
            let text =
                ui.painter()
                    .layout(said.clone(), theme::text(size::BODY), theme::IVORY, room);
            let at = pos2(left + 28.0, row.center().y - text.size().y / 2.0);
            let around = Rect::from_min_size(at, text.size());
            ui.painter().galley(at, text, theme::IVORY);
            aloud(ui, around, "tested", Role::Status, said);
        }
        Lookup::Failed(problem) => {
            ui.add_space(12.0);
            trouble(ui, &problem.say);
            if !problem.link.is_empty() && problem.link != seen.who.key_page {
                ui.add_space(4.0);
                if link(ui, "Open the page that helps") {
                    deeds.push(Deed::Page(problem.link.clone()));
                }
            }
        }
        Lookup::NotYet | Lookup::Running => {}
    }
}

/// The model in use; a tap leads to all of them.
fn model_button(ui: &mut Ui, seen: &Seen, deeds: &mut Vec<Deed>) {
    let found: &[ModelInfo] = match seen.models {
        Lookup::Done(found) => found,
        _ => &[],
    };
    let (all, _) = list_models(seen.who.models, found, "");
    let model = seen.service.model.as_str();
    let word = all.iter().find(|m| m.0 == model).map_or("", |m| m.1);
    let (name, id) = match model {
        "" => ("Choose one".into(), ""),
        model => called(model, word),
    };
    let entry = Entry::leads(&name).about(id).says("Choose a model");
    if entry.tag("model").show(ui).clicked() {
        deeds.push(Deed::Go(AskPage::Models));
    }
}

/// What a model is good for comes first, and then the name that its maker gave it. Without the one the other is all.
fn called<'a>(id: &'a str, word: &str) -> (String, &'a str) {
    let mut letters = word.chars();
    match letters.next() {
        Some(first) => (first.to_uppercase().to_string() + letters.as_str(), id),
        None => (id.into(), ""),
    }
}

/// What to offer for what is typed: recommended ones first, each model once, and the typed text itself when
/// no model is called that.
fn list_models<'a>(
    recommended: &'a [(&'a str, &'a str)],
    found: &'a [ModelInfo],
    typed: &str,
) -> (Vec<(&'a str, &'a str)>, Option<String>) {
    let mut all: Vec<(&str, &str)> = recommended.to_vec();
    for model in found {
        if !recommended.iter().any(|r| r.0 == model.id) {
            let name = if model.name == model.id {
                ""
            } else {
                model.name.as_str()
            };
            all.push((&model.id, name));
        }
    }
    let wanted = typed.trim();
    let is_there = all.iter().any(|m| m.0 == wanted);
    let parts: Vec<String> = wanted
        .to_lowercase()
        .split_whitespace()
        .map(String::from)
        .collect();
    all.retain(|(id, word)| {
        let text = format!("{id} {word}").to_lowercase();
        parts.iter().all(|p| text.contains(p))
    });
    let own = (!wanted.is_empty() && !is_there).then(|| wanted.to_string());
    (all, own)
}

#[cfg(test)]
impl Forms {
    pub(super) fn holds_a_key(&self) -> bool {
        !self.key.is_empty()
    }
    pub(super) fn say(&self, words: &str) -> bool {
        self.key_problem.as_ref().is_some_and(|p| p.contains(words))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn models_are_listed_once_and_found_by_parts_of_their_names() {
        let model = |id: &str, name: &str| ModelInfo {
            id: id.into(),
            name: name.into(),
        };
        let found = [
            model("maker/small", "Small and quick"),
            model("maker/large", "maker/large"),
            model("other/large-2", "Large two"),
        ];
        let recommended = [("maker/large", "best choice")];
        let (all, own) = list_models(&recommended, &found, "");
        assert_eq!(all[0], ("maker/large", "best choice"));
        assert_eq!((all.len(), own), (3, None));
        let (some, own) = list_models(&recommended, &found, "LARGE other");
        assert_eq!(some, [("other/large-2", "Large two")]);
        assert_eq!(own.as_deref(), Some("LARGE other"));
        let (_, own) = list_models(&recommended, &found, " maker/small ");
        assert_eq!(own, None, "it is in the list already");
    }
}
