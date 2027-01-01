// The neck on the front page. Press a string or strum a chord to hear one of Roadie's own sounds:
// six open strings, rendered by the app (site/tools/sounds.mjs) and sped up to reach the frets.
const OPEN = [64, 59, 55, 50, 45, 40]; // high e first, as drawn
const NAMES = ['C', 'C♯', 'D', 'E♭', 'E', 'F', 'F♯', 'G', 'A♭', 'A', 'B♭', 'B'];
const EVERY = 3; // seconds from one string to the next in the sound file, low E first

const neck = document.getElementById('neck');
const amp = document.getElementById('amp');
const strum = document.getElementById('strum');
const status = strum.querySelector('[role=status]');
const strings = [...neck.querySelectorAll('.string')];
const frets = [...neck.querySelectorAll('.board i')];
const sounding = [];
const files = new Map();
const sounds = new Map();
let speakers;
let cooling;
let waiting;
let fading;
let asked = 0;

const chosen = () => strum.querySelector('input:checked').value;

/** What is on its way or here is not asked for twice. What did not arrive is forgotten, so that the next press asks again. */
function once(kept, id, get) {
  if (!kept.has(id)) {
    const coming = get();
    kept.set(id, coming);
    coming.catch(() => kept.delete(id));
  }
  return kept.get(id);
}
/** The file is fetched when somebody reaches for the neck, not before. */
const file = (id) => once(files, id, () => fetch(`assets/sounds/${id}.aac`).then((got) => (got.ok ? got.arrayBuffer() : Promise.reject(got.status))));
const decoded = (id) =>
  once(sounds, id, async () => {
    const bytes = await file(id);
    files.delete(id); // decoding leaves nothing of them
    const buffer = await speakers.decodeAudioData(bytes);
    // Browsers put different amounts of silence before the first sound of such a file.
    const start = buffer.getChannelData(0).findIndex((x) => Math.abs(x) > 0.003) / buffer.sampleRate;
    return { buffer, start };
  });

/** The frets of a chord, low E first, with x for a string that stays quiet, as strings and frets. */
const chord = (key) => [...key.dataset.shape].flatMap((fret, i) => (fret === 'x' ? [] : [[5 - i, Number(fret)]]));
const first = strum.querySelector('button');
let last = [chord(first), first];

/** Strikes one string after the other, once the sound is here. Until then the neck stays as it is. `key` is that of a chord. */
async function play(notes, key) {
  last = [notes, key];
  const mine = ++asked;
  speakers ??= new AudioContext({ latencyHint: 'interactive' });
  speakers.resume();
  clearTimeout(waiting);
  waiting = setTimeout(say, 150, 'Loading the sound');
  const sound = await decoded(chosen()).catch(() => undefined);
  // Somebody was faster than the sound. Only what they pressed last is played.
  if (mine !== asked) return;
  clearTimeout(waiting);
  say(sound ? '' : 'The sound could not be loaded. Check your connection and try again.');
  if (!sound) return;
  if (key) strings.forEach((line) => line.classList.add('rests'));
  notes.forEach(([string, fret], i) => pluck(sound, string, fret, i * 0.035));
  light(key);
}

function say(text) {
  status.textContent = text;
}

function pluck({ buffer, start }, string, fret, later) {
  const at = speakers.currentTime + later;
  sounding[string]?.gain.setTargetAtTime(0, at, 0.015);
  const source = new AudioBufferSourceNode(speakers, { buffer, playbackRate: 2 ** (fret / 12) });
  const loudness = new GainNode(speakers, { gain: 0.55 });
  source.connect(loudness).connect(speakers.destination);
  source.start(at, Math.max(0, start - 0.002) + (5 - string) * EVERY, EVERY - 0.05);
  sounding[string] = loudness;
  setTimeout(show, later * 1000, string, fret);
}

function show(string, fret) {
  const line = strings[string];
  line.querySelector('b').textContent = NAMES[(OPEN[string] + fret) % 12];
  line.classList.remove('at2', 'rests', 'rings');
  line.style.setProperty('--at', fret === 0 ? 0 : (share(fret - 1) + share(fret)) / 2);
  void line.offsetWidth; // so that the animation starts again
  line.classList.add('rings');
  amp.classList.add('hot');
  clearTimeout(cooling);
  cooling = setTimeout(() => amp.classList.remove('hot'), 350);
}

/** The key of the chord that sounds, for as long as its strings swing. */
function light(key) {
  clearTimeout(fading);
  strum.querySelector('.sounds')?.classList.remove('sounds');
  if (!key) return;
  key.classList.add('sounds');
  fading = setTimeout(light, 2400);
}

/** How far along the drawn half of the neck a fret is, from 0 at the nut. */
const share = (fret) => 2 - 2 ** (1 - fret / 12);
/** Where a fret is, in pixels from the left of the neck. Fret 0 is the nut. */
function place(fret) {
  const board = neck.querySelector('.board');
  return board.offsetLeft + (fret === 0 ? 0 : frets[fret - 1].offsetLeft);
}
function under({ clientX, clientY }) {
  const box = neck.getBoundingClientRect();
  const string = Math.min(5, Math.max(0, Math.floor(((clientY - box.top) / box.height) * 6)));
  const x = clientX - box.left;
  const fret = x < place(0) ? 0 : 1 + frets.findIndex((_, i) => x < place(i + 1));
  return [string, fret === 0 && x >= place(0) ? frets.length : fret];
}

let touched;
neck.addEventListener('pointerdown', (event) => {
  const note = under(event);
  [touched] = note;
  play([note]);
});
neck.addEventListener('pointermove', (event) => {
  if (touched === undefined || event.buttons === 0) return (touched = undefined);
  const note = under(event);
  if (note[0] === touched) return;
  [touched] = note;
  play([note]);
});
for (const end of ['pointerup', 'pointercancel']) window.addEventListener(end, () => (touched = undefined));
// A finger may only make a page sound once it has let go.
neck.addEventListener('click', () => speakers?.resume());

strum.addEventListener('click', ({ target }) => {
  if (target.dataset.shape) play(chord(target), target);
});
// Another sound answers with the same notes, so that the two can be compared.
strum.addEventListener('change', () => play(...last));
for (const reach of ['pointerenter', 'focusin']) for (const part of [neck, strum]) part.addEventListener(reach, () => sounds.has(chosen()) || file(chosen()), { once: true });
strum.hidden = false;
