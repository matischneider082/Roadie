//! File names that every system accepts, made from what a player typed.

/// Turn a song name into a file name every system accepts, without the extension.
pub fn file_stem(name: &str) -> String {
    stem(name, 80, usize::MAX)
}

/// The same, for a name that something will be added to: no longer than this in characters and in bytes.
pub(crate) fn stem(name: &str, chars: usize, bytes: usize) -> String {
    const RESERVED: [&str; 4] = ["CON", "PRN", "AUX", "NUL"];
    let stem = clean(name, chars, bytes);
    // Windows takes everything up to the first full stop for the name of a device, so whatever tells it apart
    // has to stand before that.
    let (front, rest) = stem.split_at(stem.find('.').unwrap_or(stem.len()));
    let front = front.trim_end();
    let device = front.to_ascii_uppercase();
    let numbered = device.len() == 4
        && (device.starts_with("COM") || device.starts_with("LPT"))
        && device.ends_with(|c: char| c.is_ascii_digit());
    if stem.is_empty() {
        "Untitled".into()
    } else if numbered || RESERVED.contains(&device.as_str()) {
        format!("{front} song{rest}")
    } else {
        stem
    }
}

/// What can stand anywhere but at the beginning of a file name, where Windows reserves a few words. Empty if
/// nothing is left.
pub(crate) fn clean(name: &str, chars: usize, bytes: usize) -> String {
    let spaced: String = name
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let words = spaced.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut room = bytes;
    let short: String = words
        .chars()
        .take(chars)
        .take_while(|c| {
            let fits = c.len_utf8() <= room;
            room = room.saturating_sub(c.len_utf8());
            fits
        })
        .collect();
    short.trim_matches(|c| c == ' ' || c == '.').into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn song_names_become_valid_file_names() {
        for (name, stem) in [
            ("Night drive", "Night drive"),
            ("AC/DC: live?", "AC DC live"),
            ("  spaced   out  ", "spaced out"),
            ("...", "Untitled"),
            ("", "Untitled"),
            ("what...", "what"),
            ("nul", "nul song"),
            ("Con.fire", "Con song.fire"),
            ("com1 .demo.2", "com1 song.demo.2"),
            ("COM7", "COM7 song"),
            ("Common", "Common"),
            ("Été à Paris", "Été à Paris"),
        ] {
            assert_eq!(file_stem(name), stem, "for {name:?}");
        }
        assert_eq!(file_stem(&"é".repeat(300)).chars().count(), 80);
    }

    #[test]
    fn long_names_are_cut_between_characters() {
        assert_eq!(clean(&"🎸".repeat(80), 60, 180), "🎸".repeat(45));
        assert_eq!(clean(&"é".repeat(80), 60, 180), "é".repeat(60));
        assert_eq!(clean("a. bcd", 2, 9), "a");
        assert_eq!(clean(" /\\ ", 60, 180), "");
    }
}
