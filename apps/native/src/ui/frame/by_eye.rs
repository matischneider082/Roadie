//! What can be read in the window, for tests: every piece of text that is painted, where it stands, and whether it is
//! whole. What is said aloud can be right while the eye finds three dots.

use crate::{theme, ui::tests::Stage};
use eframe::egui::{
    accesskit::Node, vec2, Color32, Event, FullOutput, Modifiers, MouseWheelSource, MouseWheelUnit,
    Pos2, RawInput, Rect, Shape, TouchPhase,
};

/// A piece of text as it stands in the window.
#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    /// As it can be read, its lines joined by spaces.
    pub words: String,
    pub lines: usize,
    pub size: f32,
    pub ink: Color32,
    pub place: Rect,
    /// As much of it as is not cut off by what it stands in.
    pub seen: Rect,
    /// Dots stand for the rest, or a part of it lies outside of what is shown.
    pub cut: bool,
    /// Something was painted over it.
    pub covered: bool,
}

/// How many of Roadie's picks stand in this place.
pub fn picks(output: &FullOutput, place: Rect) -> usize {
    let is_one = |shape: &Shape| match shape {
        Shape::Path(it) => {
            it.fill == theme::PICK && place.contains_rect(shape.visual_bounding_rect())
        }
        _ => false,
    };
    output.shapes.iter().filter(|it| is_one(&it.shape)).count()
}

impl Stage {
    /// Draw once more with these events, and hand over everything that comes of it. `front` is whether the window has
    /// the keys.
    pub fn drawn(&mut self, front: bool, events: Vec<Event>) -> FullOutput {
        self.time += 1.0 / 60.0;
        let mut input = RawInput {
            time: Some(self.time),
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.screen)),
            focused: front,
            events,
            ..RawInput::default()
        };
        let window = input.viewports.entry(input.viewport_id).or_default();
        window.focused = Some(front);
        let studio = self.studio.as_mut().unwrap();
        studio.tick();
        let ui = &mut self.ui;
        let mut output = self.ctx.run_ui(input, |root| ui.show(root, studio));
        output.textures_delta.clear();
        output
    }

    /// Draw once more, and read what is written.
    pub fn read(&mut self) -> Vec<Text> {
        let output = self.drawn(true, vec![]);
        let window = Rect::from_min_size(Pos2::ZERO, self.screen);
        let mut all = vec![];
        for shape in &output.shapes {
            read(&shape.shape, shape.clip_rect.intersect(window), &mut all);
        }
        all
    }

    /// What is said about a control after its name, once it has been said.
    pub fn described(&mut self, name: &str) -> String {
        let output = self.drawn(true, vec![]);
        let update = output.platform_output.accesskit_update.unwrap();
        let mut nodes = update.nodes.iter();
        let node = nodes.find(|(_, node)| node.label() == Some(name));
        let node = &node.unwrap_or_else(|| panic!("nothing is called {name}")).1;
        node.description().unwrap_or_default().into()
    }

    /// What a screen reader knows about the control with this name.
    #[track_caller]
    pub fn node(&mut self, name: &str) -> Node {
        self.known(name, |label| label == name)
    }

    /// The same for something of which only the first words are known.
    #[track_caller]
    pub fn said(&mut self, begins: &str) -> Node {
        self.known(begins, |label| label.starts_with(begins))
    }

    #[track_caller]
    fn known(&mut self, name: &str, is_it: impl Fn(&str) -> bool) -> Node {
        let node = self.the_one(|node| node.label().is_some_and(&is_it));
        node.unwrap_or_else(|| panic!("nothing is called {name}"))
    }

    /// The first thing that a screen reader knows of this kind.
    pub fn the_one(&mut self, is_it: impl Fn(&Node) -> bool) -> Option<Node> {
        let output = self.drawn(true, vec![]);
        let update = output.platform_output.accesskit_update.unwrap();
        let mut nodes = update.nodes.into_iter().map(|(_, node)| node);
        nodes.find(is_it)
    }

    /// Turn the wheel over this place, by so many points. Down the page is less than nothing.
    pub fn roll(&mut self, over: Pos2, by: f32) {
        self.frame(vec![
            Event::PointerMoved(over),
            Event::MouseWheel {
                unit: MouseWheelUnit::Point,
                delta: vec2(0.0, by),
                phase: TouchPhase::Move,
                source: MouseWheelSource::Unknown,
                modifiers: Modifiers::NONE,
            },
        ]);
        // It glides to a halt.
        self.rest(60);
    }

    /// The name of what has the keys.
    pub fn focused(&mut self) -> String {
        let output = self.drawn(true, vec![]);
        let update = output.platform_output.accesskit_update.unwrap();
        let mut nodes = update.nodes.iter();
        let node = nodes.find(|(id, _)| *id == update.focus);
        node.and_then(|n| n.1.label()).unwrap_or_default().into()
    }
}

fn read(shape: &Shape, seen: Rect, all: &mut Vec<Text>) {
    match shape {
        Shape::Text(it) => {
            let own = &it.galley.job.sections[0].format;
            // A row keeps the space it ends with, and a long word may go on in the next one.
            let rows = it.galley.rows.iter().map(|row| {
                let end = if row.ends_with_newline { " " } else { "" };
                row.text() + end
            });
            let words = rows.collect::<String>().replace("  ", " ");
            let place = it.galley.rect.translate(it.pos.to_vec2());
            all.push(Text {
                cut: it.galley.elided
                    || words.ends_with('…')
                    || !seen.expand(1.0).contains_rect(place),
                words,
                lines: it.galley.rows.len(),
                size: own.font_id.size,
                ink: it.override_text_color.unwrap_or(own.color),
                place,
                seen: place.intersect(seen),
                covered: false,
            });
        }
        Shape::Rect(it) if it.fill.a() == 255 => cover(it.rect.intersect(seen), all),
        // The ground of a sheet or a panel.
        Shape::Mesh(it) if it.vertices.iter().all(|v| v.color.a() == 255) => {
            cover(it.calc_bounds().intersect(seen), all);
        }
        Shape::Vec(shapes) => shapes.iter().for_each(|shape| read(shape, seen, all)),
        _ => {}
    }
}

/// What was painted before is under this now.
fn cover(over: Rect, all: &mut [Text]) {
    for text in all {
        let both = over.intersect(text.place);
        text.covered |= both.is_positive() && both.area() > text.place.area() * 0.2;
    }
}

/// All that stands in this part of the window, from above and from the left, in one line.
pub fn inside(all: &[Text], part: Rect) -> String {
    let mut here: Vec<_> = all
        .iter()
        .filter(|text| !text.covered && part.contains(text.place.center()))
        .collect();
    here.sort_by_key(|text| (text.place.top() as i32 / 8, text.place.left() as i32));
    let words: Vec<_> = here.into_iter().map(|text| text.words.as_str()).collect();
    words.join(" ")
}
