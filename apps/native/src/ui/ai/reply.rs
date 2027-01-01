//! An answer of Roadie on its page. What can be sent, or opened in the guide, is a button.

use super::{
    answer::{without_common_way, Part},
    parts::{say_as, step, title, wishes, TALK},
};
use crate::{
    theme::{self, size},
    ui::widgets::Entry,
};
use eframe::egui::{accesskit::Role, Ui};

/// What was tapped in an answer.
#[derive(Clone, Debug, PartialEq)]
pub enum Tap {
    /// Roadie is asked this.
    Send(String),
    /// Sound design is to be asked for this.
    Design(String),
}

/// `is_new`: its first words are read out.
pub fn reply(ui: &mut Ui, parts: &[Part], is_new: bool) -> Option<Tap> {
    let mut tap = None;
    for (i, part) in parts.iter().enumerate() {
        let next = parts.get(i + 1);
        let role = if is_new && i == 0 {
            Role::Status
        } else {
            Role::Label
        };
        let tapped = ui.push_id(i, |ui| one(ui, part, next, role)).inner;
        tap = tapped.or(tap);
    }
    tap
}

fn one(ui: &mut Ui, part: &Part, next: Option<&Part>, role: Role) -> Option<Tap> {
    let send = |words: &str| Tap::Send(words.to_owned());
    match part {
        Part::Text(text) => {
            let ends = text.ends_with(['.', ':', '!', '?']);
            if matches!(next, Some(Part::Requests(_))) && !ends {
                ui.add_space(size::GAP);
                title(ui, text);
            } else {
                say_as(ui, role, text, theme::text(TALK), theme::IVORY);
                ui.add_space(12.0);
            }
            None
        }
        Part::Steps(first, steps) => {
            for (i, words) in steps.iter().enumerate() {
                step(ui, &(first + i).to_string(), words, theme::text(TALK));
                ui.add_space(6.0);
            }
            ui.add_space(6.0);
            None
        }
        Part::Points(points) => {
            for words in points {
                step(ui, "•", words, theme::text(TALK));
                ui.add_space(6.0);
            }
            ui.add_space(6.0);
            None
        }
        Part::Requests(requests) => {
            let words: Vec<&str> = requests.iter().map(String::as_str).collect();
            let tapped = wishes(ui, &words, theme::label(size::LABEL), true);
            ui.add_space(size::GAP);
            tapped.map(|i| send(words[i]))
        }
        Part::Places(places) => {
            let mut tapped = None;
            for (place, words) in places.iter().zip(without_common_way(places)) {
                if Entry::leads(&words).says(place).show(ui).clicked() {
                    tapped = Some(send(place));
                }
            }
            ui.add_space(size::GAP);
            tapped
        }
        Part::Wish(words) => {
            let entry = Entry::leads("Ask Sound design for this").show(ui);
            entry.clicked().then(|| Tap::Design(words.clone()))
        }
    }
}
