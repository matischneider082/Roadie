//! Finding a song by what somebody types from memory. Pure, and the same rules as in the web app:
//!
//! | | |
//! |---|---|
//! | 100 | the title |
//! | 80 | the title begins with it |
//! | 60 | a word of the title does |
//! | 50 | the artist begins with it |
//! | 40 | a word of the artist does |
//! | 30 | it is somewhere inside, spaces aside |
//! | 20 | a word begins with it, with one slip for every five letters |
//!
//! Every typed word has to be found somewhere, and the one that fits worst counts. Equals stay in the
//! order of the list. When that finds nothing, it looks once more and forgives a slip for every three letters. What
//! is shorter than five letters begins like too many other words, so it has to be like the whole of one.

/// How many of those that fit are shown.
pub const MOST_RESULTS: usize = 40;
/// Letters somebody has to type for every slip that is forgiven, at the first and at the second look.
const STRICT: usize = 5;
const FORGIVING: usize = 3;

struct Entry {
    /// Without a leading "the", as nobody is sure whether a name starts with it.
    title: String,
    artist: String,
    title_words: Vec<String>,
    artist_words: Vec<String>,
    /// Title and artist without any spaces, so that "tshirt" finds "T-Shirt".
    dense: [String; 2],
}

/// Made once for a list of songs; searching is then quick enough for every letter.
#[derive(Default)]
pub struct Index(Vec<Entry>);

impl Index {
    /// From titles and artists.
    pub fn new<'a>(songs: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
        let entry = |(title, artist): (&str, &str)| {
            let (title, artist) = (plain(title), plain(artist));
            let words = |text: &str| text.split(' ').map(String::from).collect();
            Entry {
                title: without_the(&title).into(),
                artist: without_the(&artist).into(),
                title_words: words(&title),
                artist_words: words(&artist),
                dense: [title.replace(' ', ""), artist.replace(' ', "")],
            }
        };
        Self(songs.into_iter().map(entry).collect())
    }

    /// The places in the list of the songs that fit, best first. Nothing typed finds nothing.
    pub fn find(&self, typed: &str) -> Vec<usize> {
        let query = plain(typed);
        let query = without_the(&query);
        if query.is_empty() {
            return vec![];
        }
        let words: Vec<Vec<char>> = query.split(' ').map(|w| w.chars().collect()).collect();
        let look = |letters_per_slip| {
            let songs = self.0.iter().enumerate();
            let scored = songs.map(|(i, song)| (score(song, query, &words, letters_per_slip), i));
            scored.filter(|(score, _)| *score > 0).collect()
        };
        let mut found: Vec<(u8, usize)> = look(STRICT);
        if found.is_empty() {
            found = look(FORGIVING);
        }
        found.sort_by_key(|(score, i)| (std::cmp::Reverse(*score), *i));
        found.into_iter().map(|(_, i)| i).collect()
    }
}

fn score(song: &Entry, query: &str, words: &[Vec<char>], letters_per_slip: usize) -> u8 {
    if song.title == query {
        return 100;
    }
    if song.title.starts_with(query) {
        return 80;
    }
    let worst = words
        .iter()
        .map(|w| word_score(song, w, letters_per_slip))
        .min();
    let worst = worst.unwrap_or(0);
    if song.artist.starts_with(query) {
        worst.max(50)
    } else {
        worst
    }
}

fn word_score(song: &Entry, letters: &[char], letters_per_slip: usize) -> u8 {
    let word: String = letters.iter().collect();
    let begins = |words: &[String]| words.iter().any(|w| w.starts_with(&word));
    if begins(&song.title_words) {
        return 60;
    }
    if begins(&song.artist_words) {
        return 40;
    }
    if song.dense.iter().any(|text| text.contains(&word)) {
        return 30;
    }
    let allowed = letters.len() / letters_per_slip;
    let slips = if letters.len() < STRICT {
        slips_to_whole
    } else {
        slips
    };
    let mut all = song.title_words.iter().chain(&song.artist_words);
    if allowed > 0 && all.any(|w| slips(letters, w) <= allowed) {
        20
    } else {
        0
    }
}

/// How many slips lie between what was typed and the best beginning of a word: a letter wrong, missing,
/// too many, or two swapped.
fn slips(typed: &[char], word: &str) -> usize {
    last_row(typed, word).into_iter().min().unwrap_or(0)
}

/// The same to all of the word.
fn slips_to_whole(typed: &[char], word: &str) -> usize {
    last_row(typed, word).last().copied().unwrap_or(0)
}

fn last_row(typed: &[char], word: &str) -> Vec<usize> {
    let word: Vec<char> = word.chars().collect();
    let mut before: Vec<usize> = vec![];
    let mut last: Vec<usize> = (0..=word.len()).collect();
    for i in 1..=typed.len() {
        let mut row = vec![i];
        for k in 1..=word.len() {
            let wrong = usize::from(typed[i - 1] != word[k - 1]);
            let mut best = (last[k] + 1).min(row[k - 1] + 1).min(last[k - 1] + wrong);
            let swapped =
                i > 1 && k > 1 && typed[i - 1] == word[k - 2] && typed[i - 2] == word[k - 1];
            if swapped {
                best = best.min(before[k - 2] + 1);
            }
            row.push(best);
        }
        before = std::mem::replace(&mut last, row);
    }
    last
}

fn without_the(text: &str) -> &str {
    let rest = text.strip_prefix("the ");
    rest.filter(|rest| !rest.is_empty()).unwrap_or(text)
}

/// Lower case, no accents, no punctuation, single spaces.
pub fn plain(text: &str) -> String {
    let lower = text.to_lowercase();
    let is_accent = |c: &char| ('\u{300}'..='\u{36f}').contains(c);
    let letters: Vec<char> = lower.chars().filter(|c| !is_accent(c)).collect();
    let near = |i: Option<usize>, is: fn(char) -> bool| {
        i.and_then(|i| letters.get(i)).is_some_and(|c| is(*c))
    };
    let between =
        |i: usize, is: fn(char) -> bool| near(i.checked_sub(1), is) && near(Some(i + 1), is);
    let mut out = String::with_capacity(text.len());
    for (i, c) in letters.iter().copied().enumerate() {
        match c {
            // An exclamation mark inside a word is a letter that dressed up.
            '!' if between(i, char::is_alphabetic) => out.push('i'),
            // These join what is on both sides, everything else keeps it apart.
            '\'' | '’' | '‘' | '`' | '´' | '.' | '!' | '?' | '"' | '“' | '”' => {}
            ':' if between(i, char::is_numeric) => {}
            '&' => out.push_str(" and "),
            c => match without_accent(c) {
                Some(letters) => out.push_str(letters),
                None if c.is_alphanumeric() => out.push(c),
                None => out.push(' '),
            },
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The plain letters of an accented or joined one, as they are found on keyboards in Europe.
fn without_accent(c: char) -> Option<&'static str> {
    Some(match c {
        'à'..='å' | 'ā' | 'ă' | 'ą' | 'ǎ' => "a",
        'æ' => "ae",
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => "c",
        'ď' | 'đ' | 'ð' => "d",
        'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => "e",
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => "g",
        'ĥ' => "h",
        'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => "i",
        'ĵ' => "j",
        'ķ' => "k",
        'ĺ' | 'ļ' | 'ľ' | 'ł' => "l",
        'ñ' | 'ń' | 'ņ' | 'ň' => "n",
        'ò'..='ö' | 'ø' | 'ō' | 'ŏ' | 'ő' | 'ơ' => "o",
        'œ' => "oe",
        'ŕ' | 'ŗ' | 'ř' => "r",
        'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => "s",
        'ß' => "ss",
        'ţ' | 'ť' | 'ț' => "t",
        'þ' => "th",
        'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' | 'ư' => "u",
        'ŵ' => "w",
        'ý' | 'ÿ' | 'ŷ' => "y",
        'ź' | 'ż' | 'ž' => "z",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SONGS: [(&str, &str); 14] = [
        ("Electric Feel", "MGMT"),
        ("Feels Good", "Tony! Toni! Toné!"),
        ("Dr. Feelgood", "Mötley Crüe"),
        ("No Rain, No Flowers", "The Black Keys"),
        ("Lean On", "Major Lazer, DJ Snake & MØ"),
        ("T-Shirt", "Migos"),
        ("FE!N", "Travis Scott, Playboi Carti"),
        ("6:45", "Naïka"),
        (
            "Rebelión (No Le Pegue a la Negra)",
            "Joe Arroyo y La Verdad",
        ),
        ("The Attention Deficit Track", "Skream & Jackmaster"),
        ("Erlkönig", "Schubert"),
        ("I Guess That's Why They Call It the Blues", "Elton John"),
        ("Star Chasers", "4hero"),
        ("Black Star", "Skream & Jackmaster"),
    ];

    fn find(typed: &str) -> Vec<&'static str> {
        let found = Index::new(SONGS).find(typed);
        found.into_iter().map(|i| SONGS[i].0).collect()
    }

    #[test]
    fn letters_lose_everything_that_people_leave_out() {
        for (written, expected) in [
            ("  Mötley   CRÜE ", "motley crue"),
            ("Dr. Feelgood", "dr feelgood"),
            ("I Guess That's Why", "i guess thats why"),
            ("Simon & Garfunkel", "simon and garfunkel"),
            ("Jessica w/ J Balvin", "jessica w j balvin"),
            ("DJ Snake & MØ", "dj snake and mo"),
            ("Erlko\u{308}nig", "erlkonig"),
            ("Weiß, Łódź, Œuvre", "weiss lodz oeuvre"),
            ("Toné!", "tone"),
            ("FE!N", "fein"),
            ("6:45", "645"),
            ("#1 Stunna", "1 stunna"),
            ("One Night/All Night", "one night all night"),
            ("...", ""),
        ] {
            assert_eq!(plain(written), expected, "{written}");
        }
    }

    #[test]
    fn the_better_it_fits_the_higher_it_stands() {
        // The title begins with it, then a word of the title; "Dr. Feelgood" as well.
        assert_eq!(
            find("feel"),
            ["Feels Good", "Electric Feel", "Dr. Feelgood"]
        );
        assert_eq!(find("feels good")[0], "Feels Good");
        // A word of a title goes before the beginning of an artist.
        assert_eq!(
            find("black"),
            ["Black Star", "No Rain, No Flowers"],
            "the artist begins with it, without The"
        );
        assert_eq!(find("star"), ["Star Chasers", "Black Star"]);
        let words: Vec<char> = "chasers".chars().collect();
        let index = Index::new(SONGS);
        let entry = |i: usize| &index.0[i];
        let one = |i, typed: &str| {
            let words: Vec<Vec<char>> = typed.split(' ').map(|w| w.chars().collect()).collect();
            score(entry(i), typed, &words, STRICT)
        };
        assert_eq!(word_score(entry(12), &words, STRICT), 60);
        assert_eq!(one(0, "electric feel"), 100);
        assert_eq!(one(0, "elec"), 80);
        assert_eq!(one(0, "feel"), 60);
        assert_eq!(one(3, "black keys"), 50);
        assert_eq!(one(4, "snake"), 40);
        assert_eq!(one(5, "shir"), 60);
        assert_eq!(one(5, "tshirt"), 30);
        assert_eq!(one(0, "elektric"), 20);
        assert_eq!(one(0, "nothing"), 0);
    }

    #[test]
    fn accents_punctuation_and_the_do_not_matter() {
        assert_eq!(find("motley crue"), ["Dr. Feelgood"]);
        assert_eq!(find("the black keys"), ["No Rain, No Flowers"]);
        assert_eq!(find("BLACK KEYS"), ["No Rain, No Flowers"]);
        assert_eq!(find("attention deficit"), ["The Attention Deficit Track"]);
        assert_eq!(find("Rebelion"), ["Rebelión (No Le Pegue a la Negra)"]);
        assert_eq!(find("tshirt"), ["T-Shirt"]);
        assert_eq!(find("t shirt"), ["T-Shirt"]);
        assert_eq!(find("fein"), ["FE!N"]);
        assert_eq!(find("6 45"), ["6:45"], "in the middle of it");
        assert_eq!(find("thats why")[0], SONGS[11].0);
    }

    #[test]
    fn every_word_counts_wherever_it_is() {
        assert_eq!(find("feel mgmt"), ["Electric Feel"]);
        assert_eq!(find("mgmt electric"), ["Electric Feel"]);
        assert!(find("feel metallica").is_empty());
    }

    #[test]
    fn small_slips_are_forgiven_in_long_words_only() {
        assert_eq!(find("elecrtic feel"), ["Electric Feel"], "two swapped");
        assert_eq!(
            find("skreem"),
            ["The Attention Deficit Track", "Black Star"]
        );
        assert_eq!(find("shubert"), ["Erlkönig"], "one missing");
        assert_eq!(find("schubbert"), ["Erlkönig"], "one too many");
        // The second look, only when the first finds nothing.
        assert!(!find("mgmd").is_empty(), "one letter wrong of four");
        assert!(find("mgxx").is_empty(), "two of four");
        assert!(find("mgmdx").is_empty(), "not a beginning");
        let slips = |typed: &str, word| slips(&typed.chars().collect::<Vec<_>>(), word);
        assert_eq!(slips("eletric", "electricity"), 1, "a beginning is enough");
        assert_eq!(slips("", "word"), 0);
        assert_eq!(slips("abc", ""), 3);
    }

    #[test]
    fn nothing_typed_finds_nothing_and_many_stay_in_order() {
        assert!(find("").is_empty() && find("  !? ").is_empty());
        let begun = find("the");
        assert_eq!(
            begun,
            [SONGS[9].0, SONGS[11].0, SONGS[3].0],
            "only a word so far"
        );
        let many: Vec<(String, String)> = (0..90)
            .map(|i| (format!("Song {i}"), "Somebody".into()))
            .collect();
        let index = Index::new(many.iter().map(|(t, a)| (t.as_str(), a.as_str())));
        let found = index.find("song");
        assert_eq!(found, (0..90).collect::<Vec<_>>(), "all of them, in order");
    }

    #[test]
    fn every_song_in_the_list_is_found_by_its_title_and_by_its_artist() {
        let songs = &rh_session::catalog().songs;
        let index = Index::new(songs.iter().map(|s| (s.title.as_str(), s.artist.as_str())));
        for (i, song) in songs.iter().enumerate() {
            let by_title = index.find(&song.title);
            assert_eq!(by_title.first(), Some(&i), "{}", song.title);
            let both = format!("{} {}", song.artist, song.title);
            assert!(index.find(&both).contains(&i), "{both}");
        }
    }
}
