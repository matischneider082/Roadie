//! The window: a [`Studio`] and a [`Ui`], and the few things only the window knows.

use crate::{
    host::system::OnlyOne,
    moving::{self, OldPlaces},
    studio::Studio,
    theme,
    ui::Ui,
};
use eframe::{egui, CreationContext, Frame, NativeOptions};
use std::{path::PathBuf, time::Instant};

pub const TITLE: &str = "Roadie";
const FIRST_SIZE: [f32; 2] = [1400.0, 860.0];
/// The top bar needs this width.
const SMALLEST_SIZE: [f32; 2] = [1140.0, 660.0];

/// Something to do on every frame besides showing the interface; used by the checks.
pub trait Companion {
    fn frame(&mut self, ctx: &egui::Context, frame: &Frame, studio: &mut Studio, ui: &mut Ui);
}

pub struct App {
    studio: Studio,
    ui: Ui,
    companion: Option<Box<dyn Companion>>,
}

impl App {
    pub fn new(
        cc: &CreationContext,
        mut studio: Studio,
        companion: Option<Box<dyn Companion>>,
    ) -> Self {
        theme::install(&cc.egui_ctx);
        studio.set_window(cc);
        Self {
            studio,
            ui: Ui::new(),
            companion,
        }
    }

    fn remember_size(&mut self, ctx: &egui::Context) {
        let (size, resting) = ctx.input(|i| {
            let v = i.viewport();
            let filled = v.maximized.unwrap_or(true)
                || v.fullscreen.unwrap_or(false)
                || v.minimized.unwrap_or(false);
            (
                v.inner_rect
                    .map(|r| [r.width().round(), r.height().round()]),
                !filled,
            )
        });
        if let Some(size) = size.filter(|_| resting) {
            if self.studio.window_size() != Some(size) {
                self.studio.remember_window_size(size);
            }
        }
    }
}

impl eframe::App for App {
    /// Also runs while the window is minimised, so recording and saving carry on.
    fn logic(&mut self, ctx: &egui::Context, frame: &mut Frame) {
        theme::picture_begins(ctx);
        self.studio.tick();
        self.remember_size(ctx);
        match &mut self.companion {
            // Its fingers are not real, so the safety net would lift them.
            Some(companion) => companion.frame(ctx, frame, &mut self.studio, &mut self.ui),
            None => self.studio.release_lost_touches(Instant::now()),
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut Frame) {
        self.ui.show(ui, &mut self.studio);
    }
}

/// Window options. `size` is the remembered size for when the window is not maximised.
pub fn options(size: Option<[f32; 2]>, maximized: bool) -> NativeOptions {
    let size = size.unwrap_or(FIRST_SIZE);
    let size = [size[0].max(SMALLEST_SIZE[0]), size[1].max(SMALLEST_SIZE[1])];
    let viewport = egui::ViewportBuilder::default()
        .with_title(TITLE)
        .with_app_id("roadie")
        .with_icon(icon())
        .with_inner_size(size)
        .with_min_inner_size(SMALLEST_SIZE)
        .with_maximized(maximized);
    let mut options = NativeOptions {
        viewport,
        centered: true,
        ..NativeOptions::default()
    };
    // Waiting for the screen costs several refreshes per frame when other programs keep the graphics
    // chip busy, and fingers on the neck would feel it. Windows, macOS and Wayland prevent tearing by
    // themselves, and `theme::keep_moving` sets the pace.
    options.glow_options.vsync = false;
    options
}

/// The picture for the window and the taskbar. An app on macOS has a better one in its own folder, which an
/// empty picture leaves in place.
fn icon() -> egui::IconData {
    let in_a_bundle =
        || std::env::current_exe().is_ok_and(|p| p.to_string_lossy().contains(".app/"));
    if cfg!(target_os = "macos") && in_a_bundle() {
        return egui::IconData::default();
    }
    let rgba = include_bytes!(concat!(env!("OUT_DIR"), "/icon.rgba")).to_vec();
    let side = ((rgba.len() / 4) as f64).sqrt() as u32;
    egui::IconData {
        rgba,
        width: side,
        height: side,
    }
}

/// Open the window and stay until it is closed. `song` was given on the command line.
pub fn run(song: Option<PathBuf>) -> eframe::Result {
    let Some(mut only) = OnlyOne::claim() else {
        OnlyOne::show_other(TITLE);
        return Ok(());
    };
    // Kept until the window is closed, everything is written and the guitar is free again.
    let only = &mut only;
    let _old_places = match OldPlaces::take() {
        Ok(places) => places,
        Err(name) => {
            moving::say_that_it_is_open(name);
            return Ok(());
        }
    };
    let places = crate::files::Places::standard();
    // Before anything is read from the new places.
    let brought = moving::bring_over(&places);
    let size = crate::files::Settings::load(&places).window;
    eframe::run_native(
        TITLE,
        options(size, true),
        Box::new(move |cc| {
            let ctx = cc.egui_ctx.clone();
            only.answer(move || {
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                ctx.request_repaint();
            });
            let mut studio = Studio::with_places(cc.egui_ctx.clone(), places);
            if let Some(words) = brought.and_then(|b| b.notice()) {
                studio.notify(words);
            }
            let mut app = App::new(cc, studio, None);
            if let Some(path) = song {
                // The last song is back already, and may have changes that are nowhere else.
                app.ui.songs.ask_to_open(from_here(path));
            }
            Ok(Box::new(app))
        }),
    )
}

/// The whole way to a file. The song remembers it, and the next start may be in another folder.
fn from_here(path: PathBuf) -> PathBuf {
    std::path::absolute(&path).unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_song_from_the_command_line_is_found_again_from_everywhere() {
        let path = from_here("Rainy day.roadie.json".into());
        assert!(path.is_absolute() && path.ends_with("Rainy day.roadie.json"));
    }

    #[test]
    fn the_icon_is_a_square_picture() {
        let icon = icon();
        assert_eq!(icon.rgba.len() as u32, icon.width * icon.height * 4);
        assert!(icon.width >= 32);
        assert!(
            icon.rgba.chunks(4).any(|p| p[3] == 255) && icon.rgba[3] == 0,
            "opaque with round corners"
        );
    }
}
