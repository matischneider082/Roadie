import { GIFEncoder } from 'gifenc';
import type { Studio } from './studio';
import { fileName } from './download';

export const CLIP_SECONDS = 15;
export type ClipFormat = 'video' | 'gif';
export interface Take {
  stop(): void;
  file: Promise<File>;
}

export function videoType(): string | undefined {
  if (typeof MediaRecorder !== 'function' || !HTMLCanvasElement.prototype.captureStream) return;
  return ['video/mp4;codecs=avc1.42E01E,mp4a.40.2', 'video/webm;codecs=vp8,opus', 'video/mp4']
    .find((type) => MediaRecorder.isTypeSupported(type));
}

/** A flat neck gets a margin above and below rather than be a mere stripe. */
const LEAST = 96;

/** The largest clip in the proportions of an instrument, which on a phone held upright is upright too. */
export function clipSize(width: number, height: number, most: number): [width: number, height: number] {
  const scale = most / Math.max(width, height);
  // Some videos cannot have an odd number of lines or columns.
  const even = (side: number) => Math.max(LEAST, 2 * Math.round(side * scale / 2));
  return [even(width), even(height)];
}

/** Only copy the instrument canvas, never the surrounding page, panels or desktop. */
export function recordClip(studio: Studio, source: () => HTMLCanvasElement | null, format: ClipFormat): Take {
  const instrument = source();
  if (!instrument?.width) throw new Error('Show the neck or keys to record a clip.');
  const canvas = document.createElement('canvas');
  const video = format === 'video';
  const [w, h] = clipSize(instrument.width, instrument.height, video ? 800 : 480);
  canvas.width = w;
  canvas.height = h;
  const ctx = canvas.getContext('2d', { alpha: false, willReadFrequently: !video });
  if (!ctx) throw new Error('This browser cannot draw a clip.');
  const tracks = studio.view.project.tracks;
  const name = tracks.find((track) => track.id === studio.view.armed)?.patch.name ?? 'Roadie';
  const encoder = video ? movie(studio, canvas, name) : animation(ctx, name);
  const draw = () => {
    const frame = source();
    if (!frame?.width) return stop();
    ctx.fillStyle = 'rgb(27 32 31)';
    ctx.fillRect(0, 0, w, h);
    // It may have been turned or changed since.
    const scale = Math.min(w / frame.width, h / frame.height);
    ctx.drawImage(frame, (w - frame.width * scale) / 2, (h - frame.height * scale) / 2, frame.width * scale, frame.height * scale);
    encoder.frame();
  };
  const interval = setInterval(draw, video ? 50 : 100);
  const limit = setTimeout(stop, CLIP_SECONDS * 1000);
  function clear() {
    clearInterval(interval);
    clearTimeout(limit);
    document.removeEventListener('visibilitychange', hidden);
  }
  function hidden() {
    if (document.hidden) stop();
  }
  function stop() {
    clear();
    encoder.stop();
  }
  document.addEventListener('visibilitychange', hidden);
  draw();
  return { stop, file: encoder.file.finally(clear) };
}

function movie(studio: Studio, canvas: HTMLCanvasElement, name: string) {
  const mimeType = videoType();
  if (!mimeType) throw new Error('Video recording is unavailable here. Try a silent GIF.');
  const stream = canvas.captureStream(20);
  let mix: ReturnType<Studio['captureMix']> | undefined;
  const close = () => {
    stream.getVideoTracks().forEach((track) => track.stop());
    mix?.close();
  };
  try {
    mix = studio.captureMix();
    stream.addTrack(mix.stream.getAudioTracks()[0]!);
    const recorder = new MediaRecorder(stream, { mimeType, videoBitsPerSecond: 480_000, audioBitsPerSecond: 96_000 });
    const chunks: Blob[] = [];
    const file = new Promise<File>((resolve, reject) => {
      recorder.ondataavailable = (e) => { if (e.data.size) chunks.push(e.data); };
      recorder.onerror = () => reject(new Error('Video recording failed. Try a silent GIF.'));
      recorder.onstop = () => {
        if (!chunks.length) return reject(new Error('The clip was empty. Try a longer take.'));
        const type = mimeType.split(';')[0]!;
        resolve(new File(chunks, fileName(name, type === 'video/mp4' ? 'mp4' : 'webm'), { type }));
      };
    });
    recorder.start();
    return {
      frame() {},
      stop() { if (recorder.state !== 'inactive') recorder.stop(); },
      file: file.finally(close),
    };
  } catch (error) {
    close();
    throw error;
  }
}

// A shared palette keeps the fret colours steady and avoids re-quantizing the whole picture on every beat.
const palette = [
  ...Array.from({ length: 216 }, (_, i) => [Math.floor(i / 36) * 51, Math.floor(i / 6) % 6 * 51, i % 6 * 51]),
  // Extra near-neutral steps keep neighbouring key faces, wires and the dark board distinct.
  ...Array.from({ length: 40 }, (_, i) => {
    const level = Math.round(i * 255 / 39);
    return [Math.max(0, level - 4), level, Math.max(0, level - 1)];
  }),
];

function animation(ctx: CanvasRenderingContext2D, name: string) {
  const gif = GIFEncoder();
  const { width, height } = ctx.canvas;
  const pixels = new Uint8Array(width * height);
  let first = true;
  let done = false;
  let finish: (file: File) => void;
  const file = new Promise<File>((resolve) => { finish = resolve; });
  return {
    frame() {
      const { data } = ctx.getImageData(0, 0, width, height);
      for (let j = 0, i = 0; j < pixels.length; j++, i += 4) {
        const r = data[i]!, g = data[i + 1]!, b = data[i + 2]!;
        pixels[j] = Math.max(r, g, b) - Math.min(r, g, b) < 20
          ? 216 + Math.round(g * 39 / 255)
          : 36 * Math.round(r / 51) + 6 * Math.round(g / 51) + Math.round(b / 51);
      }
      gif.writeFrame(pixels, width, height, first ? { palette, delay: 100 } : { delay: 100 });
      first = false;
    },
    stop() {
      if (done) return;
      done = true;
      gif.finish();
      finish(new File([gif.bytes()], fileName(name, 'gif'), { type: 'image/gif' }));
    },
    file,
  };
}
