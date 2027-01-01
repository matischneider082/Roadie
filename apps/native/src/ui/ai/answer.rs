//! An answer of Roadie, taken apart into what is read and what can be tapped.
//!
//! The core writes plain lines, see `crates/rh-ai/src/roadie.rs`. A line made only of requests in “quotation marks”, the
//! name of a place in the guide, and a wish for Sound design say what a tap would send. `answer.ts` in the web app takes
//! them apart in the same way.

#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    /// A paragraph, or the heading of the requests after it.
    Text(String),
    /// With the number of the first.
    Steps(usize, Vec<String>),
    Points(Vec<String>),
    Requests(Vec<String>),
    /// Whole lines. Sent as they are, they open that place.
    Places(Vec<String>),
    /// Words for Sound design.
    Wish(String),
}

pub fn parts_of(answer: &str) -> Vec<Part> {
    let mut parts: Vec<Part> = Vec::new();
    let mut apart = true;
    for line in answer.lines() {
        if line.trim().is_empty() {
            apart = true;
            continue;
        }
        let part = part_of(line);
        let last = parts.last_mut().filter(|_| !apart);
        if let Some(part) = join(last, part) {
            parts.push(part);
        }
        apart = false;
    }
    parts
}

fn part_of(line: &str) -> Part {
    if let Some((number, step)) = line.split_once(". ") {
        let is_number = number.chars().all(|c| c.is_ascii_digit());
        if let (true, Ok(number)) = (is_number, number.parse()) {
            return Part::Steps(number, vec![step.into()]);
        }
    }
    if let Some(point) = line.strip_prefix("• ") {
        return Part::Points(vec![point.into()]);
    }
    let wish = line.strip_prefix("Sound design · “");
    if let Some(words) = wish.and_then(|w| w.strip_suffix('”')) {
        return Part::Wish(words.into());
    }
    if let Some(requests) = requests_of(line) {
        return Part::Requests(requests);
    }
    if line.starts_with("Guide · ") {
        return Part::Places(vec![line.into()]);
    }
    Part::Text(line.into())
}

/// The requests of a line that has nothing else in it.
fn requests_of(line: &str) -> Option<Vec<String>> {
    let mut rest = line.trim();
    let mut requests = Vec::new();
    while !rest.is_empty() {
        let (words, after) = rest.strip_prefix('“')?.split_once('”')?;
        requests.push(words.to_owned());
        rest = after.trim_start();
    }
    (!requests.is_empty()).then_some(requests)
}

/// Lines of the same kind belong together until an empty one parts them. Gives back what does not belong to the last.
fn join(last: Option<&mut Part>, next: Part) -> Option<Part> {
    match (last, next) {
        (Some(Part::Text(text)), Part::Text(more)) => {
            text.push('\n');
            text.push_str(&more);
        }
        (Some(Part::Steps(_, all)), Part::Steps(_, more))
        | (Some(Part::Points(all)), Part::Points(more))
        | (Some(Part::Places(all)), Part::Places(more)) => all.extend(more),
        (_, next) => return Some(next),
    }
    None
}

/// For a list of places: what tells them apart, after the steps that all of them begin with.
pub fn without_common_way(places: &[String]) -> Vec<String> {
    let ways: Vec<Vec<&str>> = places.iter().map(|p| p.split(" · ").collect()).collect();
    let shortest = ways.iter().map(|way| way.len() - 1).min().unwrap_or(0);
    let same = |step: &usize| ways.iter().all(|way| way[*step] == ways[0][*step]);
    let common = match places.len() {
        0 | 1 => 0,
        _ => (0..shortest).take_while(same).count(),
    };
    ways.iter().map(|way| way[common..].join(" · ")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| w.to_string()).collect()
    }

    #[test]
    fn what_a_tap_would_send_is_told_from_what_is_read() {
        let answer = "The song\n“Play”  “Stop”\n\nIt says “Stop” here.\nAnd goes on.\n\n\
            Sound design · “warmer, like a “club””\nGuide · Mix · Volume";
        assert_eq!(
            parts_of(answer),
            [
                Part::Text("The song".into()),
                Part::Requests(all(&["Play", "Stop"])),
                Part::Text("It says “Stop” here.\nAnd goes on.".into()),
                Part::Wish("warmer, like a “club”".into()),
                Part::Places(all(&["Guide · Mix · Volume"])),
            ]
        );
    }

    #[test]
    fn steps_and_points_are_lists_of_their_own() {
        let answer = "3. Tap Record.\n4. Play.\n• One\n• Two\n\n• Apart\n12.5 dB is no step.";
        assert_eq!(
            parts_of(answer),
            [
                Part::Steps(3, all(&["Tap Record.", "Play."])),
                Part::Points(all(&["One", "Two"])),
                Part::Points(all(&["Apart"])),
                Part::Text("12.5 dB is no step.".into()),
            ]
        );
        assert_eq!(parts_of(" \n\n"), []);
    }

    #[test]
    fn places_side_by_side_leave_out_what_they_share() {
        let places = all(&["Guide · Mix · Volume", "Guide · Mix · Pan"]);
        assert_eq!(without_common_way(&places), ["Volume", "Pan"]);
        // The last step always stays, and so does the whole way of a single place.
        let places = all(&["Guide · Mix", "Guide · Mix · Pan"]);
        assert_eq!(without_common_way(&places), ["Mix", "Mix · Pan"]);
        assert_eq!(without_common_way(&places[..1]), ["Guide · Mix"]);
        assert!(without_common_way(&[]).is_empty());
    }

    /// Whatever the core lets a player tap has to be found here as well.
    #[test]
    fn every_request_that_the_core_names_can_be_tapped() {
        let mut stage = crate::ui::tests::Stage::new("answers");
        let mut ask = |words: &str| {
            let events = rh_ai::roadie::run(stage.studio(), 1, words, true);
            let lines: Vec<&str> = events.iter().filter_map(|e| e.line()).collect();
            parts_of(&lines.join("\n"))
        };
        let commands = ask("Commands");
        let requests = commands.iter().map(|part| match part {
            Part::Requests(requests) => requests.len(),
            _ => 0,
        });
        assert!(requests.sum::<usize>() > 20, "{commands:?}");
        let chapters = ask("The guide");
        assert!(
            chapters
                .iter()
                .any(|p| matches!(p, Part::Places(all) if all.len() > 5)),
            "{chapters:?}"
        );
        let wish = ask("warm electric piano in a small club at night");
        assert!(wish.iter().any(|p| matches!(p, Part::Wish(_))), "{wish:?}");
    }
}
