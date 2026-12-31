//! Search a copy of the player's guide built into the app. No index to download or keep in sync.
//! Guide text is only ever displayed, never interpreted as commands.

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
    "play-a-song",
    "connect-a-guitar",
    "tune",
    "real-guitar",
    "song-tones",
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

fn words(s: &str) -> impl Iterator<Item = &str> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| {
            w.len() > 1
                && !matches!(
                    *w,
                    "how"
                        | "can"
                        | "do"
                        | "does"
                        | "what"
                        | "where"
                        | "is"
                        | "my"
                        | "the"
                        | "this"
                        | "and"
                        | "with"
                        | "to"
                        | "for"
                        | "about"
                        | "it"
                        | "you"
                        | "in"
                        | "roadie"
                        | "please"
                        | "help"
                        | "me"
                        | "on"
                        | "why"
                        | "use"
                )
        })
        .map(|w| match w {
            "looping" | "loops" => "loop",
            "recording" | "recordings" => "record",
            "pedal" => "pedals",
            "tuning" | "tuner" => "tune",
            "mixing" => "mix",
            "drums" => "drummer",
            "latency" => "late",
            w => w,
        })
}

fn plain(s: &str) -> String {
    let mut text = s.replace(['*', '`'], "");
    while let Some(start) = text.find("](") {
        let Some(end) = text[start..].find(')') else {
            break;
        };
        text.replace_range(start..=start + end, "");
    }
    text.replace('[', "").replace('\n', " ")
}

pub fn answer(query: &str) -> Option<String> {
    let terms: Vec<_> = words(query).take(12).collect();
    if terms.is_empty() {
        return None;
    }
    let mut best = 0;
    let mut result = None;
    for chapter in GUIDE {
        let mut title = "";
        let mut heading = "";
        let mut first = true;
        for block in chapter.split("\n\n").map(str::trim) {
            if block.starts_with('#') {
                heading = block.trim_start_matches('#').trim();
                if title.is_empty() {
                    title = heading;
                }
                first = true;
                continue;
            }
            if block.is_empty() || block.starts_with(['!', '|', '>', '`']) {
                continue;
            }
            let lower = block.to_lowercase();
            let heading_lower = heading.to_lowercase();
            let score: usize = terms
                .iter()
                .map(|term| {
                    let in_heading = words(&heading_lower).any(|w| w == *term);
                    let in_text = words(&lower).any(|w| w == *term);
                    usize::from(in_heading && first) * 6
                        + usize::from(in_text) * 4
                        + usize::from(in_heading && in_text) * 2
                })
                .sum();
            first = false;
            if score > best {
                best = score;
                let source = if title == heading {
                    title.to_owned()
                } else {
                    format!("{title} · {heading}")
                };
                result = Some(format!("{}\n\nGuide · {}", plain(block), plain(&source)));
            }
        }
    }
    result
}
