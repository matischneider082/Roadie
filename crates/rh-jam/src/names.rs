//! What people are called, and their colours.

/// Longest name of a person, in characters.
pub(crate) const MAX_NAME: usize = 24;

/// One tidy line: nothing invisible, nothing that turns text around, no runs of spaces.
pub(crate) fn line(text: &str, max: usize) -> String {
    let visible = text
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| !c.is_control() && !is_invisible(*c));
    let mut clean = String::new();
    let mut length = 0;
    for c in visible {
        if length == max {
            break;
        }
        if c == ' ' && (clean.is_empty() || clean.ends_with(' ')) {
            continue;
        }
        clean.push(c);
        length += 1;
    }
    clean.truncate(clean.trim_end().len());
    clean
}

/// Marks that show nothing themselves: joiners, direction changes, fillers and the like. A name made
/// of them would look empty, or like somebody else's.
fn is_invisible(c: char) -> bool {
    matches!(c,
        '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}'..='\u{1160}' | '\u{17b4}'..='\u{17b5}'
        | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
        | '\u{2060}'..='\u{206f}' | '\u{2800}' | '\u{3164}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}'
        | '\u{ffa0}' | '\u{fff0}'..='\u{fffb}' | '\u{e0000}'..='\u{e0fff}'
    ) || is_stacked(c)
}

/// Accents that are drawn on top of the letter before. A pile of them covers the lines around it.
/// Browsers send ordinary accented letters as one character.
fn is_stacked(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}' | '\u{1ab0}'..='\u{1aff}' | '\u{1dc0}'..='\u{1dff}'
        | '\u{20d0}'..='\u{20ff}' | '\u{fe20}'..='\u{fe2f}')
}

/// A person's name, or "Guest".
pub(crate) fn person(text: &str) -> String {
    match line(text, MAX_NAME) {
        name if name.is_empty() => "Guest".to_owned(),
        name => name,
    }
}

/// `name`, or `name 2`, `name 3` and so on if somebody already has it in any spelling.
pub(crate) fn unique(name: String, taken: &[&str]) -> String {
    let free = |name: &str| {
        let name = name.to_lowercase();
        taken.iter().all(|other| other.to_lowercase() != name)
    };
    if free(&name) {
        return name;
    }
    let stem: String = name.chars().take(MAX_NAME - 3).collect();
    (2..)
        .map(|n| format!("{} {n}", stem.trim_end()))
        .find(|name| free(name))
        .unwrap_or(name)
}

/// One for each place, the host's first. Soft, so that they are not taken for the strong colours of
/// the six strings, and all readable on the app's dark background.
pub(crate) const COLORS: [&str; crate::MAX_PLAYERS] = [
    "#f3e3c3", "#9fdcd0", "#f0b3dc", "#b7e0a8", "#a6cbf5", "#f6c39a", "#c9b8f5", "#f2b0ad",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_one_short_visible_line() {
        assert_eq!(person("  Ana\n\tMaria  "), "Ana Maria");
        assert_eq!(person("Zoë 🎸"), "Zoë 🎸");
        assert_eq!(person("李小龍"), "李小龍");
        assert_eq!(person("\u{202e}nimdA\u{0}\u{7}\u{200b}"), "nimdA");
        assert_eq!(person("\u{200b}\u{2060}\u{3164}"), "Guest");
        assert_eq!(person(""), "Guest");
        assert_eq!(person(&"ab ".repeat(100)).chars().count(), 23);
        assert_eq!(person(&format!("A{}", "\u{301}".repeat(500))), "A");
    }

    #[test]
    fn nobody_can_be_taken_for_somebody_else() {
        assert_eq!(unique("Ana".into(), &["Ben"]), "Ana");
        assert_eq!(unique("ANA".into(), &["Ana", "ana 2"]), "ANA 3");
        let long = "x".repeat(MAX_NAME);
        let second = unique(long.clone(), &[&long]);
        assert_eq!(second.chars().count(), MAX_NAME - 1);
        assert!(second.ends_with(" 2"));
    }
}
