//! Icons in thin lines, sharp at every scale.
//!
//! They are written as the paths of a 24 x 24 grid that SVG uses, so that the browser version can draw the very same
//! ones. A path that begins with `f` is filled and has to be convex.

use eframe::egui::{pos2, vec2, Color32, Painter, Pos2, Rect, Shape, Stroke};
use rh_model::Category;
use std::{
    collections::HashMap,
    f32::consts::{PI, TAU},
    sync::{Arc, LazyLock, Mutex},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    // Transport
    Play,
    Stop,
    Rewind,
    /// Keep what was just played.
    Capture,
    /// Repeat signs, as in sheet music.
    Loop,
    /// The metronome.
    Click,
    // History
    Undo,
    Redo,
    /// Back to where the sound has it.
    Reset,
    // Editing
    Pencil,
    /// Remember it, for `Paste`.
    Copy,
    Paste,
    /// Scissors.
    Cut,
    /// Put another one beside it.
    Duplicate,
    Split,
    /// Tidy timing.
    Clock,
    Transpose,
    Mute,
    /// A loudspeaker that sounds; the counterpart of `Mute`.
    Speaker,
    /// Headphones, for solo.
    Solo,
    Trash,
    Plus,
    Minus,
    /// Where something can be taken to move it.
    Grip,
    // Things
    Drum,
    Guitar,
    /// The tuner.
    Fork,
    /// A session.
    People,
    Settings,
    Folder,
    Save,
    /// Send out of the app.
    Export,
    /// Say something in words.
    Speech,
    // Navigation
    Search,
    Close,
    Check,
    More,
    ChevronLeft,
    ChevronRight,
    ChevronUp,
    ChevronDown,
    // Sound categories; Guitar and Drum are above.
    Keys,
    Organ,
    Bass,
    Pads,
    Leads,
}

impl Icon {
    /// The icon of a sound category.
    pub fn of(category: Category) -> Self {
        match category {
            Category::Keys => Self::Keys,
            Category::Organ => Self::Organ,
            Category::Guitar => Self::Guitar,
            Category::Bass => Self::Bass,
            Category::Pads => Self::Pads,
            Category::Leads => Self::Leads,
            Category::Drums => Self::Drum,
        }
    }

    /// Draw it as large as fits into the middle of `rect`. The lines are equally thin at every size.
    pub fn paint(self, painter: &Painter, rect: Rect, color: Color32) {
        draw_paths(painter, rect, color, self.pen(), &shapes(self));
    }
}

/// The same artwork as the web tuner, parsed once for the whole station list.
pub fn station_mark(painter: &Painter, rect: Rect, station: &str, selected: bool) {
    #[derive(serde::Deserialize)]
    struct Mark {
        color: u8,
        paths: Vec<String>,
    }
    static MARKS: LazyLock<HashMap<String, (Color32, Vec<Part>)>> = LazyLock::new(|| {
        let data = include_str!("../../../../../assets/station-marks.json");
        let marks: HashMap<String, Mark> = serde_json::from_str(data).expect("station marks");
        marks
            .into_iter()
            .map(|(id, mark)| {
                let parts = mark.paths.iter().map(|path| parse(path)).collect();
                (id, (crate::theme::string_color(mark.color), parts))
            })
            .collect()
    });
    let Some((color, parts)) = MARKS.get(station) else {
        Icon::Speaker.paint(painter, rect, crate::theme::QUIET);
        return;
    };
    let radius = rect.width() / 2.0;
    if selected {
        painter.circle_stroke(
            rect.center(),
            radius + 3.0,
            Stroke::new(1.5, crate::theme::IVORY),
        );
    }
    painter.circle_filled(rect.center(), radius, *color);
    draw_paths(painter, rect.shrink(2.0), crate::theme::LOW, 2.2, parts);
}

fn draw_paths(painter: &Painter, rect: Rect, color: Color32, width: f32, parts: &[Part]) {
    let side = rect.width().min(rect.height());
    let (origin, unit) = (rect.center() - vec2(side, side) / 2.0, side / 24.0);
    let at = |p: &Pos2| origin + p.to_vec2() * unit;
    let pen = Stroke::new(width, color);
    for part in parts {
        let points: Vec<Pos2> = part.points.iter().map(at).collect();
        if part.filled {
            painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
            continue;
        }
        // Round ends and corners.
        for i in &part.joints {
            painter.circle_filled(points[*i], pen.width / 2.0, color);
        }
        painter.add(if part.closed {
            Shape::closed_line(points, pen)
        } else {
            Shape::line(points, pen)
        });
    }
}

impl Icon {
    /// Width of the lines in logical pixels.
    fn pen(self) -> f32 {
        match self {
            Self::Rewind => 2.4,
            Self::ChevronLeft | Self::ChevronRight => 2.0,
            Self::Undo | Self::Redo | Self::ChevronUp | Self::ChevronDown => 1.75,
            Self::Close | Self::Plus | Self::Minus => 1.75,
            _ => 1.5,
        }
    }

    fn paths(self) -> &'static [&'static str] {
        match self {
            Self::Play => &["fM7.33 5V19L18.74 12Z"],
            Self::Stop => &["fM6.8 6.8h10.4v10.4h-10.4z"],
            Self::Rewind => &["M4 3v18", "fM21 3v18L8 12z"],
            Self::Capture => &[
                "M12 3.5v9.5",
                "M8 9.5l4 4 4-4",
                "M4 14.5v4a1.5 1.5 0 0 0 1.5 1.5h13a1.5 1.5 0 0 0 1.5-1.5v-4",
            ],
            Self::Loop => &[
                "M4.5 5v14",
                "M8 5v14",
                "M16 5v14",
                "M19.5 5v14",
                "fM10.3 9.5a1 1 0 1 0 2 0a1 1 0 1 0-2 0z",
                "fM10.3 14.5a1 1 0 1 0 2 0a1 1 0 1 0-2 0z",
                "fM11.7 9.5a1 1 0 1 0 2 0a1 1 0 1 0-2 0z",
                "fM11.7 14.5a1 1 0 1 0 2 0a1 1 0 1 0-2 0z",
            ],
            Self::Click => &["M9 4h6l3.5 16h-13z", "M12 15l6-9.5", "M6.7 15h10.6"],
            Self::Undo => &["M8.5 3.5L3.5 8.5L8.5 13.5", "M4 8.5H15a5.5 5.5 0 0 1 0 11H9"],
            Self::Redo => &["M15.5 3.5L20.5 8.5L15.5 13.5", "M20 8.5H9a5.5 5.5 0 0 0 0 11H15"],
            Self::Reset => &["M5 5v4.5h4.5", "M5.3 9.3a7.5 7.5 0 1 1-.8 4.7"],
            Self::Pencil => &[
                "M4 20l1-4.5 11-11a1.8 1.8 0 0 1 2.5 0l1 1a1.8 1.8 0 0 1 0 2.5l-11 11z",
                "M14 6.5l3.5 3.5",
            ],
            // A sheet with writing on it, and the clipboard it goes to.
            Self::Copy => &[
                "M6 5a1.5 1.5 0 0 1 1.5-1.5H14L18.5 8v11a1.5 1.5 0 0 1-1.5 1.5H7.5A1.5 1.5 0 0 1 6 19z",
                "M13.5 3.8V8.5h4.7",
                "M9 12.5h6.5",
                "M9 16h6.5",
            ],
            Self::Paste => &[
                "M8.5 5H7a1.5 1.5 0 0 0-1.5 1.5V19A1.5 1.5 0 0 0 7 20.5h10a1.5 1.5 0 0 0 1.5-1.5V6.5A1.5 1.5 0 0 0 17 5h-1.5",
                "M8.5 3.5h7v3.5h-7z",
                "M12 10.5v6.5",
                "M9 14l3 3 3-3",
            ],
            Self::Cut => &[
                "M6 4a2.5 2.5 0 1 0 .01 0z",
                "M6 15a2.5 2.5 0 1 0 .01 0z",
                "M8 8L20 17.5",
                "M8 16L20 6.5",
            ],
            Self::Duplicate => &[
                "M6 8h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2v-8a2 2 0 0 1 2-2z",
                "M9 4.5h9A1.5 1.5 0 0 1 19.5 6v9",
            ],
            Self::Split => &[
                "M12 3v3",
                "M12 8.5v3",
                "M12 14v3",
                "M12 19.5v1.5",
                "M8 7H5a1.5 1.5 0 0 0-1.5 1.5v7A1.5 1.5 0 0 0 5 17h3",
                "M16 7h3a1.5 1.5 0 0 1 1.5 1.5v7A1.5 1.5 0 0 1 19 17h-3",
            ],
            Self::Clock => &["M12 4a8 8 0 1 0 .01 0z", "M12 7.5V12l3 2"],
            Self::Transpose => &[
                "M8 20V5",
                "M4.5 8.5L8 5l3.5 3.5",
                "M16 4v15",
                "M12.5 15.5L16 19l3.5-3.5",
            ],
            Self::Mute => &["M4 9.5v5h3.5l4.5 4v-13l-4.5 4z", "M16 9.5l5 5", "M21 9.5l-5 5"],
            Self::Speaker => &[
                "M4 9.5v5h3.5l4.5 4v-13l-4.5 4z",
                "M15.5 9a4.5 4.5 0 0 1 0 6",
                "M18 6.5a8 8 0 0 1 0 11",
            ],
            Self::Solo => &[
                "M4 16v-3a8 8 0 0 1 16 0v3",
                "M5.5 14h1A1.5 1.5 0 0 1 8 15.5v3A1.5 1.5 0 0 1 6.5 20h-1A1.5 1.5 0 0 1 4 18.5v-3A1.5 1.5 0 0 1 5.5 14z",
                "M17.5 14h1a1.5 1.5 0 0 1 1.5 1.5v3a1.5 1.5 0 0 1-1.5 1.5h-1a1.5 1.5 0 0 1-1.5-1.5v-3a1.5 1.5 0 0 1 1.5-1.5z",
            ],
            Self::Trash => &[
                "M4 7h16",
                "M9 7V5a1 1 0 0 1 1-1h4a1 1 0 0 1 1 1v2",
                "M6 7l1 12a1.5 1.5 0 0 0 1.5 1.5h7A1.5 1.5 0 0 0 17 19l1-12",
            ],
            Self::Plus => &["M12 5v14", "M5 12h14"],
            Self::Minus => &["M5 12h14"],
            Self::Grip => &[
                "fM7.85 7a1.4 1.4 0 1 0 2.8 0a1.4 1.4 0 1 0-2.8 0z",
                "fM7.85 12a1.4 1.4 0 1 0 2.8 0a1.4 1.4 0 1 0-2.8 0z",
                "fM7.85 17a1.4 1.4 0 1 0 2.8 0a1.4 1.4 0 1 0-2.8 0z",
                "fM13.35 7a1.4 1.4 0 1 0 2.8 0a1.4 1.4 0 1 0-2.8 0z",
                "fM13.35 12a1.4 1.4 0 1 0 2.8 0a1.4 1.4 0 1 0-2.8 0z",
                "fM13.35 17a1.4 1.4 0 1 0 2.8 0a1.4 1.4 0 1 0-2.8 0z",
            ],
            Self::Drum => &[
                "M4 10c0-1.93 3.58-3.5 8-3.5s8 1.57 8 3.5-3.58 3.5-8 3.5S4 11.93 4 10z",
                "M4 10v6c0 2 3.6 3.5 8 3.5s8-1.5 8-3.5v-6",
                "M14 9.5l6-6",
            ],
            // A headstock with its pegs.
            Self::Guitar => &[
                "M9.5 21v-7.5l-1.5-1.5L9 3h6l1 9-1.5 1.5V21",
                "M8.6 5.5H5.5",
                "M8.3 9H5.2",
                "M15.4 5.5h3.1",
                "M15.7 9h3.1",
            ],
            Self::Fork => &["M8 3v7a4 4 0 0 0 8 0V3", "M12 14v7"],
            Self::People => &[
                "M9 5a3.5 3.5 0 1 0 .01 0z",
                "M2.5 19.5a6.5 6.5 0 0 1 13 0",
                "M15.5 5.3a3.5 3.5 0 0 1 0 6.4",
                "M18 14.3a6.5 6.5 0 0 1 3.5 5.2",
            ],
            Self::Settings => &[
                "M4 7.5h8",
                "M17 7.5h3",
                "M4 16.5h3",
                "M12 16.5h8",
                "M14.5 5a2.5 2.5 0 1 0 .01 0z",
                "M9.5 14a2.5 2.5 0 1 0 .01 0z",
            ],
            Self::Folder => &["M3.5 18V6.5a1.5 1.5 0 0 1 1.5-1.5h4l2 2.5h8a1.5 1.5 0 0 1 1.5 1.5v9a1.5 1.5 0 0 1-1.5 1.5H5a1.5 1.5 0 0 1-1.5-1.5z"],
            Self::Save => &[
                "M5.5 4h11L20 7.5v11a1.5 1.5 0 0 1-1.5 1.5h-13A1.5 1.5 0 0 1 4 18.5v-13A1.5 1.5 0 0 1 5.5 4z",
                "M8 4v4.5h7V4",
                "M8 20v-6h8v6",
            ],
            Self::Export => &[
                "M12 14V3.5",
                "M8 7.5l4-4 4 4",
                "M4 14.5v4a1.5 1.5 0 0 0 1.5 1.5h13a1.5 1.5 0 0 0 1.5-1.5v-4",
            ],
            Self::Speech => &[
                "M5.5 5h13A1.5 1.5 0 0 1 20 6.5v8a1.5 1.5 0 0 1-1.5 1.5H12l-4.5 4v-4h-2A1.5 1.5 0 0 1 4 14.5v-8A1.5 1.5 0 0 1 5.5 5z",
            ],
            Self::Search => &["M10.5 4a6.5 6.5 0 1 0 .01 0z", "M15.5 15.5l5 5"],
            Self::Close => &["M5.5 5.5L18.5 18.5", "M18.5 5.5L5.5 18.5"],
            Self::Check => &["M5 12.5l4.5 4.5L19 7.5"],
            Self::More => &[
                "fM3.8 12a1.7 1.7 0 1 0 3.4 0a1.7 1.7 0 1 0-3.4 0z",
                "fM10.3 12a1.7 1.7 0 1 0 3.4 0a1.7 1.7 0 1 0-3.4 0z",
                "fM16.8 12a1.7 1.7 0 1 0 3.4 0a1.7 1.7 0 1 0-3.4 0z",
            ],
            Self::ChevronLeft => &["M15.46 3L7.85 12L15.46 21"],
            Self::ChevronRight => &["M8.54 3L16.15 12L8.54 21"],
            Self::ChevronUp => &["M7 14.5L12 9.5L17 14.5"],
            Self::ChevronDown => &["M7 9.5L12 14.5L17 9.5"],
            Self::Keys => &[
                "M5 5h14a1.5 1.5 0 0 1 1.5 1.5v11A1.5 1.5 0 0 1 19 19H5a1.5 1.5 0 0 1-1.5-1.5v-11A1.5 1.5 0 0 1 5 5z",
                "M9.2 12.5V19",
                "M14.8 12.5V19",
                "fM8 5v7.5h2.4V5z",
                "fM13.6 5v7.5H16V5z",
            ],
            // Drawbars pulled to different lengths.
            Self::Organ => &[
                "M5.5 4v10",
                "M12 4v4.5",
                "M18.5 4v7.5",
                "M3.8 14h3.4v4h-3.4z",
                "M10.3 8.5h3.4v4h-3.4z",
                "M16.8 11.5h3.4v4h-3.4z",
            ],
            Self::Bass => &[
                "M6.5 10.5a4.5 4.5 0 1 1 8.7 1.5c-.9 3.6-3.9 6.3-8.2 8",
                "fM18 8a1 1 0 1 0 2 0a1 1 0 1 0-2 0z",
                "fM18 13a1 1 0 1 0 2 0a1 1 0 1 0-2 0z",
            ],
            Self::Pads => &[
                "M3.5 8c2.8-3 5.7-3 8.5 0s5.7 3 8.5 0",
                "M3.5 16c2.8-3 5.7-3 8.5 0s5.7 3 8.5 0",
            ],
            Self::Leads => &["M3 16.5L9 7v9.5L15 7v9.5L21 7v9.5"],
        }
    }
}

/// One stroke or one filled shape of an icon.
struct Part {
    points: Vec<Pos2>,
    /// The points where lines meet at an angle or end.
    joints: Vec<usize>,
    closed: bool,
    filled: bool,
}

/// Every icon is read once.
fn shapes(icon: Icon) -> Arc<Vec<Part>> {
    static READ: LazyLock<Mutex<HashMap<Icon, Arc<Vec<Part>>>>> = LazyLock::new(Mutex::default);
    let mut read = READ.lock().unwrap_or_else(|e| e.into_inner());
    let make = || Arc::new(icon.paths().iter().map(|p| parse(p)).collect());
    read.entry(icon).or_insert_with(make).clone()
}

/// The part of SVG's path language that the icons use, for one line without gaps.
fn parse(path: &str) -> Part {
    let filled = path.starts_with('f');
    let mut words = Words(path.trim_start_matches('f'));
    let (mut points, mut joints): (Vec<Pos2>, Vec<usize>) = (vec![], vec![]);
    let (mut at, mut command, mut closed) = (Pos2::ZERO, 'M', false);
    // The second handle of the last curve, for `s`.
    let mut handle = None;
    loop {
        match words.command() {
            Some(next) => command = next,
            None if words.is_over() => break,
            None => {}
        }
        let near = command.is_ascii_lowercase();
        let from = if near { at.to_vec2() } else { vec2(0.0, 0.0) };
        let last = handle.take();
        let mut corner = |points: &mut Vec<Pos2>, to: Pos2| {
            joints.push(points.len());
            points.push(to);
        };
        match command.to_ascii_uppercase() {
            'Z' => {
                closed = true;
                break;
            }
            'M' | 'L' => {
                at = words.point() + from;
                corner(&mut points, at);
                if command.eq_ignore_ascii_case(&'M') {
                    command = if near { 'l' } else { 'L' };
                }
            }
            'H' => {
                at.x = words.number() + from.x;
                corner(&mut points, at);
            }
            'V' => {
                at.y = words.number() + from.y;
                corner(&mut points, at);
            }
            'A' => {
                let radius = words.number();
                let (_, _) = (words.number(), words.number());
                let (large, sweep) = (words.flag(), words.flag());
                let to = words.point() + from;
                points.extend(arc(at, to, radius, large, sweep));
                at = to;
                corner(&mut points, at);
            }
            'C' | 'S' => {
                let first = if command.eq_ignore_ascii_case(&'C') {
                    words.point() + from
                } else {
                    last.map_or(at, |last: Pos2| at + (at - last))
                };
                let (second, to) = (words.point() + from, words.point() + from);
                const STEPS: usize = 14;
                points.extend((1..STEPS).map(|i| {
                    let t = i as f32 / STEPS as f32;
                    let u = 1.0 - t;
                    let part = |p: Pos2, share: f32| p.to_vec2() * share;
                    let sum = part(at, u * u * u)
                        + part(first, 3.0 * u * u * t)
                        + part(second, 3.0 * u * t * t)
                        + part(to, t * t * t);
                    sum.to_pos2()
                }));
                (at, handle) = (to, Some(second));
                corner(&mut points, at);
            }
            other => unreachable!("icons do not use {other}"),
        }
    }
    let same = |a: Pos2, b: Pos2| a.distance(b) < 0.02;
    if closed && points.len() > 2 && same(points[0], points[points.len() - 1]) {
        points.pop();
        joints.retain(|i| *i < points.len());
    }
    // Where a curve runs on into a line there is no corner to round.
    let smooth = |i: &usize| {
        let n = points.len();
        let (before, after) = match closed {
            true => (points[(i + n - 1) % n], points[(i + 1) % n]),
            false if *i == 0 || i + 1 == n => return false,
            false => (points[i - 1], points[i + 1]),
        };
        let (a, b) = (
            (points[*i] - before).normalized(),
            (after - points[*i]).normalized(),
        );
        a.dot(b) > 0.93
    };
    joints.retain(|i| !smooth(i));
    Part {
        points,
        joints,
        closed,
        filled,
    }
}

/// The points between the ends of a part of a circle.
fn arc(from: Pos2, to: Pos2, radius: f32, large: bool, sweep: bool) -> Vec<Pos2> {
    let half = (to - from) / 2.0;
    let radius = radius.max(half.length());
    let away = (radius * radius - half.length_sq()).max(0.0).sqrt();
    let side = if large == sweep { -1.0 } else { 1.0 };
    let across = vec2(-half.y, half.x).normalized() * side;
    let middle = from + half + across * away;
    let start = (from - middle).angle();
    let mut turn = (to - middle).angle() - start;
    if sweep && turn <= 0.0 {
        turn += TAU;
    } else if !sweep && turn >= 0.0 {
        turn -= TAU;
    }
    let steps = (turn.abs() / (PI / 14.0)).ceil().max(2.0) as usize;
    let point = |i: usize| {
        let a = start + turn * i as f32 / steps as f32;
        pos2(middle.x + radius * a.cos(), middle.y + radius * a.sin())
    };
    (1..steps).map(point).collect()
}

/// What is left to read of a path.
struct Words<'a>(&'a str);

impl Words<'_> {
    fn skip(&mut self) {
        self.0 = self.0.trim_start_matches([' ', ',']);
    }
    fn is_over(&mut self) -> bool {
        self.skip();
        self.0.is_empty()
    }
    fn command(&mut self) -> Option<char> {
        self.skip();
        let next = self.0.chars().next().filter(char::is_ascii_alphabetic)?;
        self.0 = &self.0[1..];
        Some(next)
    }
    fn number(&mut self) -> f32 {
        self.skip();
        let mut point = false;
        // The first character that no longer belongs to it.
        let end = self.0.char_indices().find(|(i, c)| match c {
            '-' => *i > 0,
            '.' => std::mem::replace(&mut point, true),
            c => !c.is_ascii_digit(),
        });
        let (word, rest) = self.0.split_at(end.map_or(self.0.len(), |(i, _)| i));
        self.0 = rest;
        word.parse().unwrap_or(0.0)
    }
    /// 0 or 1, which need no space after them.
    fn flag(&mut self) -> bool {
        self.skip();
        let (word, rest) = self.0.split_at(1);
        self.0 = rest;
        word == "1"
    }
    fn point(&mut self) -> Pos2 {
        let x = self.number();
        pos2(x, self.number())
    }
}

/// A square of side `size` around a point, for [`Icon::paint`].
pub fn square(center: Pos2, size: f32) -> Rect {
    Rect::from_center_size(center, vec2(size, size))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_read_like_a_browser_does() {
        let undo = parse("M4 8.5H15a5.5 5.5 0 0 1 0 11H9");
        assert_eq!(undo.points[..2], [pos2(4.0, 8.5), pos2(15.0, 8.5)]);
        assert_eq!(undo.points.last(), Some(&pos2(9.0, 19.5)));
        let far = undo.points.iter().map(|p| p.x).fold(0.0, f32::max);
        assert!((far - 20.5).abs() < 0.05, "around the right side: {far}");
        assert_eq!(undo.joints.len(), 2, "only its ends are round");

        // Flags and numbers may stand without spaces, and a second point ends the first number.
        let reset = parse("M5.3 9.3a7.5 7.5 0 1 1-.8 4.7");
        let end = *reset.points.last().unwrap();
        assert!(end.distance(pos2(4.5, 14.0)) < 1e-3, "{end:?}");
        let wave = parse("M3.5 8c2.8-3 5.7-3 8.5 0s5.7 3 8.5 0");
        assert_eq!(wave.points.last(), Some(&pos2(20.5, 8.0)));
        let low = wave.points.iter().map(|p| p.y).fold(0.0, f32::max);
        assert!((low - 10.25).abs() < 0.05, "{low}");

        let circle = parse("M12 4a8 8 0 1 0 .01 0z");
        assert!(circle.closed && circle.joints.is_empty());
        let round = |p: &Pos2| (p.distance(pos2(12.0, 12.0)) - 8.0).abs() < 0.05;
        assert!(circle.points.iter().all(round), "{:?}", circle.points);
    }

    #[test]
    fn every_icon_stays_on_its_grid() {
        use Icon::*;
        for icon in [
            Play,
            Stop,
            Rewind,
            Capture,
            Loop,
            Click,
            Undo,
            Redo,
            Reset,
            Pencil,
            Copy,
            Paste,
            Cut,
            Duplicate,
            Split,
            Clock,
            Transpose,
            Mute,
            Speaker,
            Solo,
            Trash,
            Plus,
            Minus,
            Grip,
            Drum,
            Guitar,
            Fork,
            People,
            Settings,
            Folder,
            Save,
            Export,
            Speech,
            Search,
            Close,
            Check,
            More,
            ChevronLeft,
            ChevronRight,
            ChevronUp,
            ChevronDown,
            Keys,
            Organ,
            Bass,
            Pads,
            Leads,
        ] {
            for part in shapes(icon).iter() {
                assert!(part.points.len() >= 2, "{icon:?}");
                let inside = |p: &Pos2| (1.0..=23.0).contains(&p.x) && (1.0..=23.0).contains(&p.y);
                assert!(
                    part.points.iter().all(inside),
                    "{icon:?}: {:?}",
                    part.points
                );
            }
        }
    }
}
