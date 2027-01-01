//! Search a copy of the player's guide built into the app. No index to download or keep in sync.
//! Guide text is only ever displayed, never interpreted as commands.
//!
//! A question finds the section that has most of its words, where a rare word says more than a common one and a word
//! in a heading more than one below it. [`Found::is_sure`] is false when too much of the question is nowhere in it.

use std::{collections::HashMap, sync::OnceLock};

macro_rules! chapters {
    ($($file:literal),* $(,)?) => {
        &[$(include_str!(concat!("../../../../docs/guide/", $file, ".md"))),*]
    };
}

// Embed the player chapters so local help also works offline.
const GUIDE: &[&str] = chapters![
    "record-and-loop",
    "arrange-and-mix",
    "play-and-change-sounds",
    "layout-and-clips",
    "play-a-song",
    "scores-and-tabs",
    "connect-a-guitar",
    "tune",
    "real-guitar",
    "song-tones",
    "pedalboard",
    "showroom",
    "play-along",
    "live-sessions",
    "when-notes-feel-late",
    "troubleshooting",
    "privacy",
    "ask-for-a-sound",
    "let-an-ai-app-do-it",
    "create-a-song",
    "get-roadie",
    "what-roadie-is",
    "credits",
];

/// These have a word for everything, so they are only for people who say one of the words behind them.
const LISTS: &[(&str, &[&str])] = &[
    (
        "Let an AI app do it",
        &[
            "ai", "mcp", "claude", "chatgpt", "codex", "gemini", "cursor",
        ],
    ),
    ("Local commands", &["command", "commands"]),
    ("What has not been tried", &["tried", "tested"]),
    // Only the way to other chapters.
    ("Next", &[]),
];

/// Up to so many words are shown as a whole.
const SHORT: usize = 160;

struct Guide {
    sections: Vec<Section>,
    /// In how many sections a word is.
    spread: HashMap<String, usize>,
    /// Words in a section, on average.
    length: f32,
}

/// What stands below one heading. Before the first one, that is empty.
struct Section {
    title: String,
    heading: String,
    blocks: Vec<Block>,
    /// How often a word is in it.
    terms: HashMap<String, f32>,
    length: f32,
}

struct Block {
    lines: Vec<String>,
    /// Steps, points or the rows of a table, of which a few can be shown.
    is_list: bool,
    /// What the rows of a table are, like "Mode".
    rows: String,
}

/// What somebody wants to know, in the words of the guide.
#[derive(Clone)]
struct Question {
    terms: Vec<String>,
    /// "How do I …" asks for steps.
    is_how: bool,
}

/// A place in the guide.
pub struct Found {
    section: &'static Section,
    question: Question,
    /// How much of the question is in it, from 0 to 1.
    share: f32,
}

impl Found {
    pub fn is_sure(&self) -> bool {
        self.share >= 0.6
    }

    /// Its heading is about little else.
    pub fn is_about_it(&self) -> bool {
        self.is_sure() && self.question.share_of(self.section.name()) >= 0.5
    }

    /// Its heading has every word that counts, like "Record, loop and capture" for "record".
    pub fn names_it(&self) -> bool {
        let named = terms(self.section.name());
        self.question.terms.iter().all(|t| named.contains(t))
    }

    /// As it can be asked for with [`page`].
    pub fn source(&self) -> String {
        self.section.source()
    }

    /// What is needed of it, and where it is from.
    pub fn answer(&self) -> String {
        let section = self.section;
        let count: usize = section.blocks.iter().map(Block::count).sum();
        let text = match count <= SHORT {
            true => section.text(),
            false => section.part(&self.question),
        };
        format!("{text}\n\n{}", section.source())
    }
}

/// The places that fit a question best, and none at all when nothing does.
pub fn search(input: &str) -> Vec<Found> {
    let guide = guide();
    let said = words(input);
    let is_wanted = |section: &&Section| {
        let names = [section.title.as_str(), section.heading.as_str()];
        let list = LISTS.iter().find(|(name, _)| names.contains(name));
        list.is_none_or(|(_, by)| said.iter().any(|w| by.contains(&w.as_str())))
    };
    let question = Question::new(input);
    let sections = guide.sections.iter().filter(is_wanted);
    let mut found: Vec<(f32, Found)> = sections
        .map(|section| {
            let (score, share) = guide.score(section, &question);
            let question = question.clone();
            let found = Found {
                section,
                question,
                share,
            };
            (score, found)
        })
        .filter(|(_, found)| found.share >= 0.3)
        .collect();
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    found.truncate(3);
    found.into_iter().map(|(_, found)| found).collect()
}

/// Whether a word means something in Roadie.
pub fn knows(word: &str) -> bool {
    terms(word)
        .iter()
        .any(|term| guide().spread.contains_key(term))
}

/// "The guide", "Guide · Troubleshooting" and "Guide · Troubleshooting · No sound" open what they name.
pub fn page(input: &str) -> Option<String> {
    let said = words(input);
    let said: Vec<&str> = said.iter().map(String::as_str).collect();
    let rest = match said.as_slice() {
        ["guide", rest @ ..]
        | ["the", "guide", rest @ ..]
        | ["open" | "show" | "read", "the", "guide", rest @ ..] => rest,
        _ => return None,
    };
    let sections = &guide().sections;
    let is_named = |name: &str| words(name) == rest;
    if rest.is_empty() {
        let first = sections.iter().filter(|s| s.heading.is_empty());
        let chapters: Vec<String> = first.map(Section::source).collect();
        return Some(format!(
            "The guide has these chapters.\n{}",
            chapters.join("\n")
        ));
    }
    if let Some(chapter) = sections
        .iter()
        .find(|s| s.heading.is_empty() && is_named(&s.title))
    {
        let below = sections
            .iter()
            .filter(|s| s.title == chapter.title && !s.heading.is_empty());
        let below: Vec<String> = below.map(Section::source).collect();
        return Some(format!("{}\n\n{}", chapter.text(), below.join("\n")));
    }
    let section = sections
        .iter()
        .find(|s| is_named(&format!("{} {}", s.title, s.heading)))?;
    Some(format!("{}\n\nGuide · {}", section.text(), section.title))
}

fn guide() -> &'static Guide {
    static READ: OnceLock<Guide> = OnceLock::new();
    READ.get_or_init(|| {
        let sections: Vec<Section> = GUIDE.iter().flat_map(|chapter| read(chapter)).collect();
        let mut spread = HashMap::new();
        for term in sections.iter().flat_map(|s| s.terms.keys()) {
            *spread.entry(term.clone()).or_default() += 1;
        }
        let length = sections.iter().map(|s| s.length).sum::<f32>() / sections.len() as f32;
        Guide {
            sections,
            spread,
            length,
        }
    })
}

impl Guide {
    /// How much a word says: little when it is everywhere, and most when it is nowhere.
    fn weight(&self, term: &str) -> f32 {
        let (all, with) = (
            self.sections.len(),
            self.spread.get(term).copied().unwrap_or(0),
        );
        (1.0 + (all - with) as f32 / (with as f32 + 0.5)).ln()
    }

    /// How well a section fits, and how much of the question is in it at all.
    ///
    /// Okapi BM25: a second mention says less than the first, and any mention less in a long text. A heading that is
    /// about nothing else counts for more.
    fn score(&self, section: &Section, question: &Question) -> (f32, f32) {
        let long = 0.3 + 0.9 * section.length / self.length;
        let (mut score, mut there, mut all) = (0.0, 0.0, f32::MIN_POSITIVE);
        for term in &question.terms {
            let weight = self.weight(term);
            all += weight;
            if let Some(times) = section.terms.get(term) {
                there += weight;
                score += weight * times / (times + long);
            }
        }
        let share = there / all;
        let kind = if question.is_how {
            section.blocks.iter().any(Block::is_steps)
        } else {
            // Whoever is in trouble says what is wrong, and not that it is trouble.
            section.title == "Troubleshooting"
        };
        let heading = question.share_of(section.name())
            + 0.2 * question.share_of(&section.title)
            + if kind { 0.2 } else { 0.0 };
        (score * (1.0 + 0.5 * heading) * (0.5 + 0.5 * share), share)
    }
}

impl Question {
    fn new(input: &str) -> Self {
        let said = words(input);
        let has = |all: &[&str]| all.iter().any(|w| said.iter().any(|s| s == w));
        // Whoever hears nothing has no sound. Any other "no" is one that nobody looks for.
        let is_silent = has(&["hear", "silent", "silence", "nothing", "sound"]);
        let is_real =
            has(&["guitar"]) && has(&["electric", "acoustic", "normal", "ordinary", "regular"]);
        let is_late = has(&["delay"]) && has(&["between", "hear", "hearing"]);
        // The other keys are for AI services, or on a keyboard.
        let is_music =
            has(&["key"]) && !has(&["ai", "api", "service", "press", "keyboard", "computer"]);
        let is_lost = said.first().is_some_and(|w| w == "where") && has(&["song", "songs"]);
        // A song leaves Roadie as WAV, whatever else somebody asks for.
        let is_export = has(&["export", "bounce", "render", "save", "share", "download"]);
        let meant = said.iter().map(|w| match w.as_str() {
            "hear" | "hearing" if is_late => "",
            "delay" if is_late => "late",
            "hear" | "silent" | "silence" | "nothing" => "no sound",
            "no" if !is_silent => "",
            "electric" | "acoustic" | "normal" | "ordinary" | "regular" if is_real => "real",
            "key" if is_music && has(&["change"]) => "transpose",
            "key" if is_music => "scale",
            "songs" | "song" if is_lost => "save song",
            // "The next track" is another one. "What do I do next?" says nothing about what.
            "next" if said.last() == Some(w) => "",
            "mp3" | "flac" | "m4a" | "ogg" if is_export => "wav",
            w => meant(w),
        });
        let mut terms = terms(&meant.collect::<Vec<_>>().join(" "));
        terms.sort();
        terms.dedup();
        Self {
            terms,
            is_how: said.first().is_some_and(|w| w == "how"),
        }
    }

    /// How much of a heading was asked about.
    fn share_of(&self, name: &str) -> f32 {
        let name = terms(name);
        let there = name.iter().filter(|t| self.terms.contains(t)).count();
        there as f32 / name.len().max(1) as f32
    }
}

impl Section {
    fn new(title: &str, heading: &str) -> Self {
        let mut section = Self {
            title: title.into(),
            heading: heading.into(),
            blocks: vec![],
            terms: HashMap::new(),
            length: 0.0,
        };
        section.count(title, if heading.is_empty() { 6.0 } else { 2.0 });
        section.count(heading, 6.0);
        section
    }

    fn count(&mut self, text: &str, times: f32) {
        for term in terms(text) {
            *self.terms.entry(term).or_default() += times;
            self.length += 1.0;
        }
    }

    fn name(&self) -> &str {
        match self.heading.as_str() {
            "" => &self.title,
            heading => heading,
        }
    }

    fn source(&self) -> String {
        match self.heading.as_str() {
            "" => format!("Guide · {}", self.title),
            heading => format!("Guide · {} · {heading}", self.title),
        }
    }

    fn text(&self) -> String {
        let blocks: Vec<String> = self.blocks.iter().map(|b| b.lines.join("\n")).collect();
        blocks.join("\n\n")
    }

    /// The passage that says most about these words, with what it cannot be read without.
    fn part(&self, question: &Question) -> String {
        // All of the section is about what its heading says.
        let named = terms(&format!("{} {}", self.title, self.heading));
        let fits = |text: &str| {
            let there = terms(text);
            let asked = question.terms.iter();
            let open = asked.filter(|t| !named.contains(t) && there.contains(t));
            open.map(|t| guide().weight(t)).sum::<f32>()
        };
        let mut first = 0;
        let mut best = 0.0;
        for (i, block) in self.blocks.iter().enumerate() {
            // Steps say how it is done.
            let steps = if question.is_how && block.is_steps() {
                0.5
            } else {
                0.0
            };
            let score = fits(&format!("{} {}", block.rows, block.lines.join("\n"))) + steps;
            if score > best {
                (first, best) = (i, score);
            }
        }
        let leads_on = |i: usize| {
            self.blocks[i]
                .lines
                .last()
                .is_some_and(|l| l.ends_with(':'))
        };
        let mut last = first;
        while last + 1 < self.blocks.len() && leads_on(last) {
            last += 1;
        }
        while first > 0 && leads_on(first - 1) {
            first -= 1;
        }
        let shown = self.blocks[first..=last].iter().map(|block| {
            if !block.is_list || block.count() <= SHORT {
                return block.lines.join("\n");
            }
            let mut lines: Vec<&str> = block.lines.iter().map(String::as_str).collect();
            if lines.iter().any(|line| fits(line) > 0.0) {
                lines.retain(|line| fits(line) > 0.0);
            }
            lines.truncate(4);
            lines.join("\n")
        });
        shown.collect::<Vec<_>>().join("\n\n")
    }
}

impl Block {
    fn count(&self) -> usize {
        self.lines
            .iter()
            .map(|l| l.split_whitespace().count())
            .sum()
    }

    fn is_steps(&self) -> bool {
        self.is_list && self.lines[0].starts_with("1. ")
    }
}

fn read(chapter: &str) -> Vec<Section> {
    let mut sections: Vec<Section> = vec![];
    let mut paragraph: Vec<&str> = vec![];
    // What is to be typed into a terminal helps nobody here.
    let mut is_code = false;
    for line in chapter.lines().chain([""]) {
        if line.starts_with("```") {
            is_code = !is_code;
        } else if !is_code && !line.trim().is_empty() {
            paragraph.push(line);
        }
        if paragraph.is_empty() || !line.trim().is_empty() {
            continue;
        }
        let lines = std::mem::take(&mut paragraph);
        if lines[0].starts_with('#') {
            let heading = plain(lines[0].trim_start_matches('#').trim());
            sections.push(match sections.first() {
                None => Section::new(&heading, ""),
                Some(first) => Section::new(&first.title, &heading),
            });
            // The beginning of a chapter stands for all of it.
            sections[0].count(&heading, 1.0);
        } else if let (Some(section), Some(block)) = (sections.last_mut(), block(&lines)) {
            section.count(&block.lines.join("\n"), 1.0);
            section.count(&block.rows, 3.0);
            section.blocks.push(block);
        }
    }
    sections
}

/// A paragraph without its Markdown. `None` for a picture.
fn block(lines: &[&str]) -> Option<Block> {
    let is_item = |line: &str| {
        let line = line.trim_start();
        let number = line.trim_start_matches(|c: char| c.is_ascii_digit());
        line.starts_with("- ") || number.len() < line.len() && number.starts_with(". ")
    };
    if lines[0].starts_with("![") {
        return None;
    }
    if lines[0].starts_with('|') {
        let cells = |line: &str| -> Vec<String> {
            let row = line.trim().trim_matches('|').split('|');
            row.map(|cell| plain(cell.trim())).collect()
        };
        let names = cells(lines[0]);
        let row = |line: &&str| match cells(line).as_slice() {
            [first, second] => format!("{first}: {second}"),
            all => {
                let named = all.iter().zip(&names).skip(1);
                let rest = named.map(|(cell, name)| format!(" · {name}: {cell}"));
                all[0].clone() + &rest.collect::<String>()
            }
        };
        // The second line only draws one.
        let lines = lines.iter().skip(2).map(row).collect();
        return Some(Block {
            lines,
            is_list: true,
            rows: names[0].clone(),
        });
    }
    if is_item(lines[0]) {
        let point = |line: &&str| match line.trim_start().strip_prefix("- ") {
            Some(point) => format!("• {}", plain(point)),
            None => plain(line.trim_start()),
        };
        return Some(Block {
            lines: lines.iter().map(point).collect(),
            is_list: true,
            rows: String::new(),
        });
    }
    let text = lines.iter().map(|line| line.trim_start_matches('>').trim());
    // "> [!NOTE]" is only the colour of what follows.
    let text: Vec<&str> = text.filter(|line| !line.starts_with("[!")).collect();
    Some(Block {
        lines: vec![plain(&text.join(" "))],
        is_list: false,
        rows: String::new(),
    })
}

fn plain(s: &str) -> String {
    let mut text = s.replace(['*', '`'], "").replace("->", "→");
    while let Some(start) = text.find("](") {
        let Some(end) = text[start..].find(')') else {
            break;
        };
        text.replace_range(start..=start + end, "");
    }
    text.replace('[', "")
}

fn words(text: &str) -> Vec<String> {
    let text = text.to_lowercase().replace("hands-free", "handsfree");
    let words = text.split(|c: char| !c.is_alphanumeric());
    words.filter(|w| !w.is_empty()).map(str::to_owned).collect()
}

/// Say nothing about what somebody is looking for.
#[rustfmt::skip]
const SMALL: &[&str] = &[
    "about", "again", "all", "also", "am", "an", "and", "any", "anything", "are", "as", "at", "be", "been",
    "between", "but", "by", "can", "change", "come", "comes", "could", "did", "do", "does", "doing", "don",
    "for", "from", "get", "gets", "getting", "go", "got", "had", "has", "have", "help", "here", "how", "if",
    "in", "into", "is", "isn", "it", "its", "just", "know", "let", "like", "ll", "make", "makes", "match",
    "matched", "matches", "matching", "me", "mean", "meaning", "means", "more", "much", "must", "my",
    "need", "needs", "not", "now", "of", "off", "on", "one", "only", "or", "our", "out", "please", "re",
    "really", "roadie", "see", "should", "so", "some", "somebody", "someone", "something", "switch", "tell",
    "than", "that", "the", "their", "them", "then", "there", "these", "they", "thing", "things", "this",
    "to", "turn", "up", "use", "used", "using", "ve", "very", "want", "was", "way", "we", "were", "what",
    "when", "where", "which", "who", "why", "will", "with", "work", "working", "works", "would", "you",
    "your",
];

/// The words that count, in one form for all that mean the same.
fn terms(text: &str) -> Vec<String> {
    let all = words(text);
    let all = all.iter().map(String::as_str);
    all.filter(|w| w.len() > 1 && !SMALL.contains(w))
        .map(|w| stem(same(w)))
        .collect()
}

/// What has two names in the guide.
fn same(word: &str) -> &str {
    match word {
        "cycle" => "loop",
        "drums" | "drum" | "backing" => "drummer",
        "tuner" | "tuning" => "tune",
        "metronome" => "click",
        "latency" => "late",
        // One click is the metronome. Several are what a computer does that cannot keep up.
        "clicks" | "crackles" | "dropouts" => "gap",
        w => w,
    }
}

/// What players say, as the guide says it.
fn meant(word: &str) -> &str {
    match word {
        "looper" => "loop",
        "beat" => "drummer",
        "lag" | "delayed" => "late",
        "crackle" | "crackling" | "dropout" | "glitches" | "stutters" | "stuttering" => "gap",
        "hotkey" | "hotkeys" => "shortcut",
        "price" | "free" | "pay" | "expensive" => "cost",
        "mobile" | "iphone" | "android" => "phone",
        "mic" => "microphone",
        "difference" | "different" => "versions",
        "erase" | "remove" => "delete",
        "gone" | "lost" | "disappeared" | "vanished" => "missing",
        "install" | "download" => "install app",
        "jam" | "multiplayer" => "session",
        "private" | "spy" | "spying" => "privacy",
        "quantize" | "quantise" => "tidy timing",
        "copy" => "duplicate",
        "export" | "bounce" | "render" => "export save",
        "stem" | "stems" => "separate tracks",
        w => w,
    }
}

/// "Recordings", "recorded" and "record" are one word.
fn stem(word: &str) -> String {
    // Tape is no tap, and timing no time.
    if ["tape", "timing"].contains(&word) {
        return word.to_owned();
    }
    let mut stem = word;
    for (end, shortest) in [("ings", 4), ("ing", 3), ("ies", 3), ("ed", 3), ("s", 3)] {
        if let Some(rest) = word.strip_suffix(end) {
            if rest.len() >= shortest && !(end == "s" && rest.ends_with('s')) {
                stem = rest;
                break;
            }
        }
    }
    // "Stopped" and "stop".
    let mut letters = stem.chars().rev();
    if let (Some(last), Some(before)) = (letters.next(), letters.next()) {
        if stem.len() < word.len() && last == before && !"dls".contains(last) {
            stem = &stem[..stem.len() - last.len_utf8()];
        }
    }
    match stem.strip_suffix(['e', 'y']) {
        Some(rest) if rest.len() >= 3 => rest.to_owned(),
        _ => stem.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn best(question: &str) -> String {
        let found = search(question);
        found
            .first()
            .map(Found::source)
            .unwrap_or_default()
            .replace("Guide · ", "")
    }

    #[test]
    fn a_question_finds_the_place_that_answers_it() {
        let table = [
            // As players ask, of whom most do not know what it is called here.
            (
                "how do I connect my electric guitar",
                "Play your real guitar · What you need",
            ),
            ("how do I use a real guitar", "Play your real guitar"),
            (
                "which midi mode do I need",
                "Connect a controller or guitar · MIDI guitars",
            ),
            (
                "the guitar is not found",
                "Troubleshooting · The MIDI controller or guitar is not found",
            ),
            ("how do I tune my guitar", "Tune"),
            ("my guitar is out of tune", "Tune"),
            (
                "can I use a microphone",
                "Tune · With a microphone or audio input",
            ),
            ("Why is there no sound?", "Troubleshooting · No sound"),
            ("I can't hear anything", "Troubleshooting · No sound"),
            ("the notes come late", "When notes feel late"),
            ("why is there latency", "When notes feel late"),
            (
                "there is a delay between playing and hearing",
                "When notes feel late",
            ),
            (
                "there are dropouts",
                "When notes feel late · Clicks and gaps",
            ),
            (
                "the sound crackles",
                "When notes feel late · Clicks and gaps",
            ),
            ("how do I record", "Record, loop and capture"),
            ("How do I loop?", "Record, loop and capture · Loop"),
            ("What is capture?", "Record, loop and capture · Capture"),
            (
                "how do I use a pedal",
                "Record, loop and capture · Pedals and knobs",
            ),
            (
                "how do I add drums",
                "Arrange and mix · Add tracks and a drummer",
            ),
            ("how do I transpose", "Arrange and mix · Move things around"),
            (
                "how do I change key",
                "Arrange and mix · Move things around",
            ),
            ("how do I quantize", "Arrange and mix · Move things around"),
            (
                "how do I copy a block",
                "Arrange and mix · Copy and paste blocks",
            ),
            (
                "how do I paste the chorus once more",
                "Arrange and mix · Work with verse and chorus",
            ),
            ("can I export stems", "Arrange and mix · Separate tracks"),
            ("next track", "Play and change sounds · Shortcuts"),
            ("How do I save my song?", "Arrange and mix · Save and share"),
            (
                "how do I export my song as audio",
                "Arrange and mix · Save and share",
            ),
            ("export mp3", "Arrange and mix · Save and share"),
            (
                "where are my songs saved",
                "Arrange and mix · Save and share",
            ),
            ("my song is gone", "Troubleshooting · A song is missing"),
            (
                "my song will not open",
                "Troubleshooting · A song will not open",
            ),
            ("keyboard shortcuts", "Play and change sounds · Shortcuts"),
            (
                "which key do I press to make a note louder",
                "Play and change sounds · Shortcuts for notes",
            ),
            (
                "what does the space slider do",
                "Play and change sounds · The six sliders",
            ),
            (
                "how do I learn chords",
                "Play and change sounds · Learn a chord or scale",
            ),
            (
                "How do I share a GIF?",
                "Move panels and make clips · Share a video or GIF",
            ),
            (
                "How do I reset the layout?",
                "Move panels and make clips · Move panels and reset the layout",
            ),
            (
                "how do I put the sliders in another order",
                "Move panels and make clips · Put sliders and commands in your order",
            ),
            (
                "How do I check my longest streak?",
                "Play a song · Try four bars",
            ),
            ("How do I add reverb?", "The pedalboard · The seven units"),
            ("which amps are there", "The pedalboard · The amps"),
            (
                "how do I measure a sound of my own",
                "Showroom · Measure a sound",
            ),
            ("how do I import a score", "Import a score or tab"),
            (
                "how do I invite a friend",
                "Live sessions with friends · Invite people",
            ),
            (
                "is it safe to invite people",
                "Live sessions with friends · Is it safe",
            ),
            ("write me a song", "Create a song from words"),
            (
                "where is my api key stored",
                "Roadie and Sound design · Your key",
            ),
            ("is it free", "What Roadie is · What it costs"),
            ("can I record vocals", "What Roadie is · What it is not"),
            ("how do I update", "Get Roadie · Updates"),
        ];
        let missed: Vec<String> = table
            .iter()
            .map(|(question, place)| (question, place, best(question)))
            .filter(|(_, place, found)| *place != found)
            .map(|(question, place, found)| format!("“{question}” found “{found}”, not “{place}”"))
            .collect();
        assert!(
            missed.is_empty(),
            "{} missed:\n{}",
            missed.len(),
            missed.join("\n")
        );
    }

    #[test]
    fn what_the_guide_does_not_know_is_not_answered_from_somewhere() {
        for question in [
            "",
            "?!",
            "what can you do",
            "what should I do next",
            "who won the match",
            "Ünïcødé 🎸",
        ] {
            assert_eq!(best(question), "", "{question}");
        }
        // A word of it is somewhere. That is no answer.
        for question in [
            "what is the red light",
            "which strings should I buy for my violin",
        ] {
            assert!(!search(question)[0].is_sure(), "{question}");
        }
    }

    #[test]
    fn a_word_is_never_cut_inside_a_letter() {
        // Both of these letters end in two equal bytes.
        assert_eq!(stem("丸s"), "丸");
        assert_eq!(stem("ỻed"), "ỻ");
        assert_eq!(stem("stopped"), "stop");
    }

    #[test]
    fn an_answer_is_whole() {
        let answer = |question: &str| search(question)[0].answer();
        // Steps with their numbers, a table without its lines, and what a colon announces.
        let silent = answer("no sound");
        for step in ["1. ", "\n2. ", "\n3. "] {
            assert!(silent.contains(step), "{silent}");
        }
        let keys = answer("keyboard shortcuts");
        assert!(keys.contains("R: Record") && !keys.contains('|'), "{keys}");
        let modes = answer("which midi mode do I need");
        assert!(modes.contains("III (MPE)"), "{modes}");
        for section in &guide().sections {
            let question = format!("how {}", section.name());
            for found in search(&question) {
                let told = found.answer();
                let (text, source) = told.rsplit_once("\n\n").unwrap();
                assert!(
                    !text.trim().ends_with(':') && !text.is_empty(),
                    "{question}: {told}"
                );
                assert!(source.starts_with("Guide · "), "{question}: {told}");
                for mark in ["**", "](", "```", "[!", "| "] {
                    assert!(!text.contains(mark), "{question}: {told}");
                }
            }
        }
    }

    #[test]
    fn every_place_that_is_named_can_be_opened() {
        let chapters = page("The guide").unwrap();
        assert_eq!(chapters.lines().count(), GUIDE.len() + 1, "{chapters}");
        for section in &guide().sections {
            let source = section.source();
            let text = page(&source).unwrap_or_else(|| panic!("{source} does not open"));
            for named in text.lines().filter(|line| line.starts_with("Guide · ")) {
                assert!(page(named).is_some(), "{source} names {named}");
            }
        }
        assert_eq!(page("guide · nowhere"), None);
        assert_eq!(page("no sound"), None);
    }
}
