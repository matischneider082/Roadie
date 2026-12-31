//! How a run went, and what is worth doing next.

use super::{bars, foot, head, in_short, Ended, Finished, Frame, Move, Practice, LEVELS};
use crate::{
    theme,
    ui::widgets::{balanced, line, Button, Icon},
};
use eframe::egui::{accesskit::Role, pos2, vec2, Align, Align2, Rect, Sense, Ui, WidgetInfo};
use rh_practice::{Progress, Settings, Song};

/// Something to do next, instead of the same again.
struct Detour {
    words: String,
    icon: Icon,
    settings: Settings,
    /// It leads away from what was chosen for the song, so there is a way back to that.
    returns: bool,
}

/// What the foot of the page offers.
enum Next {
    Again,
    Back(Settings),
    Settings,
}

/// Below this it is worth making it easier, and from this on harder.
const HARD: u8 = 80;
const EASY: u8 = 85;

fn detours(score: &Progress, finished: &Finished, bars: u32) -> Vec<Detour> {
    let s = finished.turn.settings;
    let is_heard = !matches!(finished.ended, Ended::Unplayed | Ended::Silent);
    let mut detours = Vec::new();
    if !is_heard {
        return detours;
    }
    let mut offer = |words: String, icon, settings, returns| {
        detours.push(Detour {
            words,
            icon,
            settings,
            returns,
        });
    };
    let [first, last] = bars::ends(&s, bars);
    let from = score.weak.clamp(first, last);
    let to = last.min(from + 3);
    if score.accuracy < 100 && [from, to] != [first, last] {
        let mut phrase = s;
        bars::choose(&mut phrase, from, to, bars);
        let words = format!("Practise {}", bars::words(&phrase, bars));
        offer(words, Icon::Play, phrase, true);
    }
    let at = |speed: u8| (format!("Play at {speed}%"), Settings { speed, ..s });
    if score.accuracy < HARD {
        if s.speed > 50 {
            let (words, slower) = at(s.speed.saturating_sub(20).max(50));
            offer(words, Icon::Clock, slower, true);
        }
        if s.level > 0 {
            offer(
                "Switch to Rhythm".into(),
                Icon::Click,
                Settings { level: 0, ..s },
                true,
            );
        }
    }
    let is_whole = !matches!(finished.ended, Ended::Stopped(_));
    if score.accuracy >= EASY && is_whole && s.speed < 110 {
        let (words, faster) = at((s.speed + 5).min(110));
        offer(words, Icon::Clock, faster, false);
    }
    detours
}

/// "Back to the whole song", by the first thing in which it differs.
fn way_back(from: &Settings, now: &Settings, bars: u32) -> String {
    if bars::ends(from, bars) != bars::ends(now, bars) {
        match bars::words(from, bars).as_str() {
            "" => "Back to the whole song".into(),
            passage => format!("Back to {passage}"),
        }
    } else if from.level != now.level {
        format!("Back to {}", LEVELS[usize::from(from.level.min(3))])
    } else {
        format!("Back to {}%", from.speed)
    }
}

/// In large letters, and what stands under it.
fn in_words(score: &Progress, ended: &Ended, way: &str) -> (String, Vec<String>) {
    let row = format!("{} in a row", score.best);
    let accuracy = |more: String| {
        let hits = format!("accuracy · {} of {} notes", score.hits, score.total);
        (
            format!("{}%", score.accuracy),
            vec![hits, more, row.clone()],
        )
    };
    match ended {
        Ended::Unplayed => (
            "Stopped before the first note".into(),
            vec!["Nothing was counted.".into()],
        ),
        Ended::Silent => (
            "Roadie heard no notes".into(),
            vec![format!(
                "“Play with” is set to {way}. If you play something else, change it in Song settings."
            )],
        ),
        Ended::Stopped(bar) => accuracy(format!("Stopped at bar {bar}")),
        Ended::Rounds { count: 1, best } => accuracy(format!("One round, best {best}%")),
        Ended::Rounds { count, best } => accuracy(format!("Last of {count} rounds, best {best}%")),
        Ended::Whole { improved: true, .. } => accuracy("Best run so far".into()),
        Ended::Whole { best, .. } => accuracy(format!("Personal best {best}%")),
    }
}

impl Practice {
    pub(super) fn show_result(
        &mut self,
        ui: &Ui,
        song: &Song,
        score: &Progress,
        finished: &Finished,
    ) -> Move {
        let frame = Frame::of(ui);
        let bars = song.bars();
        let turn = &finished.turn;
        let mut wish = Move::Stay;
        if head(ui, frame.head, "Songs", &song.name, &in_short(turn, bars)) {
            wish = Move::Songs;
        }
        let detours = detours(score, finished, bars);
        let (title, lines) = in_words(score, &finished.ended, self.input.way.name());
        self.score(ui, frame.body, &title, &lines, !detours.is_empty());
        if let Some(detour) = suggestions(ui, frame.body, &detours) {
            let from = turn.from.or(detour.returns.then_some(turn.settings));
            wish = Move::Start(detour.settings, from);
        }

        // The answer first, and to its left what else there is.
        let again = ("Play again".to_owned(), Next::Again);
        let settings = ("Song settings".to_owned(), Next::Settings);
        let next = match (&finished.ended, turn.from) {
            (Ended::Silent, _) => vec![settings, again],
            (_, Some(from)) => {
                let back = way_back(&from, &turn.settings, bars);
                vec![(back, Next::Back(from)), again, settings]
            }
            _ => vec![again, settings],
        };
        let mut left = frame.foot.right() + 16.0;
        for (i, (name, next)) in next.iter().enumerate() {
            let button = match next {
                Next::Settings => Button::new(name),
                _ => Button::new(name).icon(Icon::Play),
            };
            let row = frame.foot.with_max_x(left - 16.0);
            let response = if i == 0 {
                let (response, from) = self.answer_at_the_end(ui, row, button, &mut wish);
                left = from;
                response
            } else if self.is_slow() {
                break;
            } else {
                let button = if i == 1 { button.second() } else { button };
                let at = row.with_min_x(row.right() - button.size(ui).x);
                left = at.left();
                button.enabled(self.loading.is_none()).at(ui, at)
            };
            if response.clicked() {
                wish = match next {
                    Next::Again => Move::Start(turn.settings, turn.from),
                    Next::Back(from) => Move::Start(*from, None),
                    Next::Settings => Move::Setup,
                };
            }
        }
        if self.is_slow() || !self.message.is_empty() {
            let row = frame.foot.with_max_x(left - 24.0);
            foot(ui, row, self.waiting().unwrap_or_default(), &self.message);
        }
        wish
    }

    fn score(&mut self, ui: &Ui, body: Rect, title: &str, lines: &[String], has_more: bool) {
        let painter = ui.painter();
        let is_number = title.ends_with('%');
        let middle = body.center().x;
        let up = if has_more { 0.36 } else { 0.42 };
        let mut y = body.top() + body.height() * up;
        let font = theme::medium(if is_number { 92.0 } else { 44.0 });
        let at = pos2(middle, y);
        let room = body.width();
        let title_at = line(
            painter,
            at,
            Align2::CENTER_CENTER,
            title,
            &font,
            theme::IVORY,
            room,
        );
        y = title_at.bottom() + if is_number { 2.0 } else { 14.0 };
        let mut all = title_at;
        for (i, words) in lines.iter().enumerate() {
            let (font, ink) = match i {
                0 if is_number => (theme::text(20.0), theme::QUIET),
                1 => (theme::medium(24.0), theme::IVORY),
                _ => (theme::text(20.0), theme::CHOICE),
            };
            let galley = balanced(painter, words, &font, ink, room.min(620.0), Align::Center);
            let high = galley.size().y;
            painter.galley(pos2(middle, y), galley, ink);
            all = all.with_max_y(y + high);
            y += high + if i == 0 { 14.0 } else { 6.0 };
        }
        // The keys lead to what it says first. To play again has to be meant: in Rhythm a last beat of the space bar may
        // still be on its way.
        let words = format!("{title} {}", lines.join(". "));
        let sense = Sense::focusable_noninteractive();
        let response = ui.interact(all.expand(12.0), ui.unique_id().with("result"), sense);
        response.widget_info(|| WidgetInfo::labeled(Role::Status, true, &words));
        self.hands.greet(&response);
    }
}

fn suggestions<'a>(ui: &Ui, body: Rect, detours: &'a [Detour]) -> Option<&'a Detour> {
    const APART: f32 = 20.0;
    let button = |detour: &'a Detour| Button::new(&detour.words).icon(detour.icon);
    let widths: Vec<f32> = detours.iter().map(|d| button(d).size(ui).x).collect();
    let all = widths.iter().sum::<f32>() + APART * (detours.len().max(1) - 1) as f32;
    let mut x = body.center().x - all / 2.0;
    let y = body.top() + body.height() * 0.36 + 224.0;
    let mut chosen = None;
    for (detour, wide) in detours.iter().zip(widths) {
        let at = Rect::from_min_size(pos2(x, y), vec2(wide, 48.0));
        if button(detour).at(ui, at).clicked() {
            chosen = Some(detour);
        }
        x += wide + APART;
    }
    chosen
}

#[cfg(test)]
mod tests {
    use super::{super::run::Turn, *};

    fn finished(settings: Settings, ended: Ended) -> Finished {
        let (from, loops) = (None, false);
        let turn = Turn {
            settings,
            from,
            loops,
        };
        Finished { turn, ended }
    }

    fn offers(settings: Settings, accuracy: u8, weak: u32, ended: Ended) -> Vec<String> {
        let score = Progress {
            accuracy,
            weak,
            ..Progress::default()
        };
        let detours = detours(&score, &finished(settings, ended), 16);
        detours.into_iter().map(|detour| detour.words).collect()
    }

    const NOTES: Settings = Settings {
        part: 0,
        level: 1,
        speed: 80,
        guide: 0.65,
        first: 1,
        last: 0,
    };

    fn whole() -> Ended {
        Ended::Whole {
            best: 90,
            improved: false,
        }
    }

    #[test]
    fn what_comes_next_fits_the_result() {
        assert_eq!(offers(NOTES, 100, 1, whole()), ["Play at 85%"]);
        let good = ["Practise bars 9–12", "Play at 85%"];
        assert_eq!(offers(NOTES, 90, 9, whole()), good);
        assert_eq!(offers(NOTES, 82, 16, whole()), ["Practise bar 16"]);
        let hard = ["Practise bars 5–8", "Play at 60%", "Switch to Rhythm"];
        assert_eq!(offers(NOTES, 40, 5, whole()), hard);
        // There is nothing slower, nothing simpler and nothing shorter.
        let least = Settings {
            level: 0,
            speed: 50,
            first: 5,
            last: 8,
            ..NOTES
        };
        assert!(offers(least, 10, 5, whole()).is_empty());
        let fastest = Settings {
            speed: 110,
            ..NOTES
        };
        assert!(offers(fastest, 100, 1, whole()).is_empty());
        // Whoever stopped early has not shown yet that it is too easy, and whoever was not heard has shown nothing.
        assert!(offers(NOTES, 100, 1, Ended::Stopped(3)).is_empty());
        assert!(offers(NOTES, 0, 1, Ended::Silent).is_empty());
        assert!(offers(NOTES, 0, 1, Ended::Unplayed).is_empty());
    }

    #[test]
    fn a_detour_knows_its_way_back() {
        let phrase = Settings {
            first: 5,
            last: 8,
            ..NOTES
        };
        let slower = Settings { speed: 60, ..NOTES };
        let rhythm = Settings { level: 0, ..NOTES };
        assert_eq!(way_back(&NOTES, &phrase, 16), "Back to the whole song");
        assert_eq!(way_back(&phrase, &NOTES, 16), "Back to bars 5–8");
        assert_eq!(way_back(&NOTES, &rhythm, 16), "Back to Notes");
        assert_eq!(way_back(&NOTES, &slower, 16), "Back to 80%");
    }

    #[test]
    fn a_result_says_what_it_is_about() {
        let score = Progress {
            hits: 9,
            total: 11,
            best: 4,
            accuracy: 82,
            ..Progress::default()
        };
        let words = |ended: Ended| {
            let (title, lines) = in_words(&score, &ended, "MIDI or touch");
            format!("{title} | {}", lines.join(" | "))
        };
        let hits = "82% | accuracy · 9 of 11 notes";
        let row = "4 in a row";
        assert_eq!(
            words(whole()),
            format!("{hits} | Personal best 90% | {row}")
        );
        let rounds = |count| Ended::Rounds { count, best: 91 };
        assert_eq!(
            words(rounds(3)),
            format!("{hits} | Last of 3 rounds, best 91% | {row}")
        );
        assert_eq!(
            words(rounds(1)),
            format!("{hits} | One round, best 91% | {row}")
        );
        assert_eq!(
            words(Ended::Stopped(6)),
            format!("{hits} | Stopped at bar 6 | {row}")
        );
        assert!(!words(Ended::Silent).contains('%'));
        assert!(!words(Ended::Unplayed).contains('%'));
    }
}
