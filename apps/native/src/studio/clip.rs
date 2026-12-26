//! A short take of the instrument and the output mix. The audio callback only writes to a bounded ring.
//! The window is cropped before retaining a frame. Dialogs, temporary files and FFmpeg run on a worker.
use super::{EngineId, Studio};
use eframe::egui::{self, Rect};
use std::{
    fs,
    io::{self, Write},
    path::Path,
    process::{Command, Stdio},
    sync::mpsc::{self, Receiver, SyncSender, TryRecvError},
    time::{Duration, Instant},
};

const LIMIT: u32 = 15;
const FPS: u32 = 15;
type Frame = (u32, Vec<u8>);

#[derive(Default)]
pub(super) struct Recorder {
    active: Option<Take>,
    saving: Option<Receiver<Option<String>>>,
}

struct Take {
    start: Instant,
    next: u32,
    tx: SyncSender<Frame>,
    rx: Receiver<Frame>,
    movie: Movie,
}

struct Movie {
    // GIF has no sound, and can also be made without an output device.
    audio: Option<EngineId>,
    samples: Vec<u8>,
    frames: Vec<Frame>,
    width: usize,
    height: usize,
}

impl Studio {
    pub(crate) fn clip_remaining(&self) -> Option<u32> {
        self.clip
            .active
            .as_ref()
            .map(|t| LIMIT.saturating_sub(t.start.elapsed().as_secs() as u32))
    }

    pub(crate) fn start_clip(&mut self, video: bool, rect: Rect) {
        if self.clip.active.is_some() || self.clip.saving.is_some() || self.jam().is_live() {
            self.notify("Finish sharing the other clip or session first.");
            return;
        }
        let audio = if video {
            let Some(engine) = self.bridge.engine() else {
                self.notify("Start sound before recording a video.");
                return;
            };
            self.bridge.tap_mix(true);
            Some(engine)
        } else {
            None
        };
        let width = if video { 640 } else { 480 };
        let height = (width as f32 / rect.aspect_ratio())
            .round()
            .clamp(96.0, 320.0) as usize
            & !1;
        let (tx, rx) = mpsc::sync_channel(2);
        self.clip.active = Some(Take {
            start: Instant::now(),
            next: 0,
            tx,
            rx,
            movie: Movie {
                audio,
                width,
                height,
                samples: Vec::new(),
                frames: Vec::new(),
            },
        });
        self.ctx.request_repaint();
    }

    /// Called after drawing menus and sheets. Hold the previous frame while anything covers the instrument.
    pub(crate) fn capture_instrument(&mut self, rect: Rect, layer: egui::LayerId) {
        let Some(take) = self.clip.active.as_mut() else {
            return;
        };
        let index = (take.start.elapsed().as_secs_f64() * f64::from(FPS)) as u32;
        if index < take.next || index >= LIMIT * FPS || !rect.is_positive() {
            return;
        }
        take.next = index + 1;
        let covered = self.ctx.memory(|m| {
            m.layer_ids().any(|id| {
                id != layer
                    && id.order >= layer.order
                    && m.areas().is_visible(&id)
                    && m.area_rect(id.id).is_some_and(|area| area.intersects(rect))
            })
        });
        if covered {
            return;
        }
        let crop = rect * self.ctx.pixels_per_point();
        let (width, height) = (take.movie.width, take.movie.height);
        let tx = take.tx.clone();
        self.ctx.request_screenshot(move |image| {
            let [w, h] = image.resolution();
            let (x, y) = (crop.left().ceil() as usize, crop.top().ceil() as usize);
            let (right, bottom) = (
                crop.right().floor() as usize,
                crop.bottom().floor() as usize,
            );
            if right > w || bottom > h || right <= x || bottom <= y {
                return;
            }
            let mut rgb = Vec::with_capacity(width * height * 3);
            for row in 0..height {
                let line = (y + row * (bottom - y) / height) * w;
                for col in 0..width {
                    let pixel = image.pixels()[line + x + col * (right - x) / width];
                    rgb.extend_from_slice(&[pixel.r(), pixel.g(), pixel.b()]);
                }
            }
            let _ = tx.try_send((index, rgb));
        });
    }

    pub(super) fn poll_clip(&mut self) {
        if let Some(rx) = &self.clip.saving {
            let message = match rx.try_recv() {
                Ok(msg) => msg,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => Some("Could not save the clip.".into()),
            };
            self.clip.saving = None;
            self.disk.dialog_open = false;
            if let Some(message) = message {
                self.notify(message);
            }
        }
        let Some(take) = &mut self.clip.active else {
            return;
        };
        take.movie.frames.extend(take.rx.try_iter());
        if let Some(engine) = take.movie.audio {
            if Some(engine) != self.bridge.engine()
                || !self.bridge.read_mix(&mut take.movie.samples)
            {
                self.bridge.tap_mix(false);
                self.clip.active = None;
                self.notify("Audio was interrupted. Try the clip again.");
                return;
            }
        }
        if self.clip_remaining() == Some(0) || self.jam().is_live() {
            self.stop_clip();
        } else {
            self.ctx.request_repaint_after(Duration::from_millis(24));
        }
    }

    pub(crate) fn stop_clip(&mut self) {
        let Some(take) = self.clip.active.take() else {
            return;
        };
        self.bridge.tap_mix(false);
        let mut movie = take.movie;
        movie.frames.extend(take.rx.try_iter());
        if movie.frames.is_empty() || (movie.audio.is_some() && movie.samples.is_empty()) {
            self.notify("The clip was empty. Try a longer take.");
            return;
        }
        if !self.disk.dialog_free() {
            self.notify("Close the file dialog before recording another clip.");
            return;
        }
        let count = ((take.start.elapsed().as_secs_f64() * f64::from(FPS)).ceil() as u32)
            .clamp(1, LIMIT * FPS);
        let (tx, rx) = mpsc::channel();
        self.clip.saving = Some(rx);
        let dialog = self.disk.dialog.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let ext = if movie.audio.is_some() { "mp4" } else { "gif" };
            let path = dialog
                .add_filter("Roadie clip", &[ext])
                .set_file_name(format!("Roadie.{ext}"))
                .save_file();
            let notice = path.map(|path| match movie.encode(&path, count) {
                Ok(()) => format!("Saved the clip to {}.", path.display()),
                Err(e) => format!("Could not save the clip. {e}"),
            });
            let _ = tx.send(notice);
            ctx.request_repaint();
        });
    }
}

impl Movie {
    fn encode(&self, path: &Path, count: u32) -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let mut command = Command::new("ffmpeg");
        command
            .args(["-v", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s"])
            .arg(format!("{}x{}", self.width, self.height))
            .args(["-r", &FPS.to_string(), "-i", "pipe:0"]);
        let output = if let Some(engine) = self.audio {
            let pcm = dir.path().join("mix.pcm");
            fs::write(&pcm, &self.samples)?;
            command
                .args([
                    "-f",
                    "s16le",
                    "-ar",
                    &engine.sample_rate.to_string(),
                    "-ac",
                    "1",
                    "-i",
                ])
                .arg(pcm)
                .args([
                    "-c:v",
                    "libx264",
                    "-crf",
                    "25",
                    "-pix_fmt",
                    "yuv420p",
                    "-c:a",
                    "aac",
                    "-b:a",
                    "96k",
                    "-shortest",
                    "-movflags",
                    "+faststart",
                ]);
            dir.path().join("clip.mp4")
        } else {
            command.args([
                "-vf",
                "fps=10,split[a][b];[a]palettegen[p];[b][p]paletteuse",
                "-loop",
                "0",
            ]);
            dir.path().join("clip.gif")
        };
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut command, 0x08000000);
        let mut child = command
            .arg(&output)
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|e| {
                if e.kind() == io::ErrorKind::NotFound {
                    io::Error::other("Install FFmpeg to export desktop clips.")
                } else {
                    e
                }
            })?;
        let mut input = child.stdin.take().unwrap();
        let mut frame = 0;
        let written = (0..count).try_for_each(|i| {
            while frame + 1 < self.frames.len() && self.frames[frame + 1].0 <= i {
                frame += 1;
            }
            input.write_all(&self.frames[frame].1)
        });
        drop(input);
        if !child.wait()?.success() {
            return Err(io::Error::other(
                "FFmpeg could not encode the clip. Check its codecs.",
            ));
        }
        written?;
        fs::copy(output, path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::studio::tests::Bench;

    #[test]
    fn output_tap_hears_live_notes_and_keeps_its_own_time() {
        let mut bench = Bench::new("clip-audio");
        let instrument = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(960.0, 300.0));
        bench.studio().start_clip(true, instrument);
        bench.studio().touch_on(1, 60, 100, 0);
        bench.run(50);
        let movie = &bench.studio().clip.active.as_ref().unwrap().movie;
        assert_eq!(movie.samples.len(), 50 * 128 * 2);
        assert!(movie.samples.iter().any(|b| *b != 0));
        bench.studio().stop_clip();
        assert!(bench.studio().clip.active.is_none());
        bench.studio().start_clip(false, instrument);
        bench.run(10);
        assert!(bench
            .studio()
            .clip
            .active
            .as_ref()
            .unwrap()
            .movie
            .samples
            .is_empty());
    }

    #[test]
    #[ignore = "requires FFmpeg with H.264 and AAC, and ffprobe"]
    fn clip_formats_have_the_requested_streams() {
        let dir = tempfile::tempdir().unwrap();
        let mut movie = Movie {
            audio: Some(EngineId {
                epoch: 1,
                sample_rate: 48_000.0,
            }),
            samples: (0..48000)
                .flat_map(|i| (((i as f32 * 0.05).sin() * 2000.0) as i16).to_le_bytes())
                .collect(),
            frames: vec![(0, vec![21; 96 * 320 * 3]), (8, vec![120; 96 * 320 * 3])],
            width: 320,
            height: 96,
        };
        for (ext, codecs) in [("mp4", vec!["h264", "aac"]), ("gif", vec!["gif"])] {
            let path = dir.path().join(format!("take.{ext}"));
            movie.encode(&path, FPS).unwrap();
            let out = Command::new("ffprobe")
                .args([
                    "-v",
                    "error",
                    "-show_entries",
                    "stream=codec_name",
                    "-of",
                    "csv=p=0",
                ])
                .arg(path)
                .output()
                .unwrap();
            assert!(out.status.success());
            assert_eq!(
                String::from_utf8_lossy(&out.stdout)
                    .lines()
                    .collect::<Vec<_>>(),
                codecs
            );
            movie.audio = None;
        }
    }
}
