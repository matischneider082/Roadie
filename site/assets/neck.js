// The neck on the front page. Press a string or strum a chord to hear one of Roadie's own sounds:
// six open strings, rendered by the app (site/tools/sounds.mjs) and sped up to reach the frets.
const OPEN = [64, 59, 55, 50, 45, 40]; // high e first, as drawn
const NAMES = ['C', 'C♯', 'D', 'E♭', 'E', 'F', 'F♯', 'G', 'A♭', 'A', 'B♭', 'B'];
const EVERY = 3; // seconds from one string to the next in the sound file, low E first

const neck = document.getElementById('neck');
const amp = document.getElementById('amp');
const strum = document.getElementById('strum');
const strings = [...neck.querySelectorAll('.string')];
const frets = [...neck.querySelectorAll('.board i')];
const sounding = [];
const files = new Map();
const sounds = new Map();
let speakers;
let cooling;

const chosen = () => strum.querySelector('input:checked').value;

/** The file is fetched when somebody reaches for the neck, not before. */
function sound(id = chosen()) {
  if (!files.has(id)) files.set(id, fetch(`assets/sounds/${id}.aac`).then((file) => file.arrayBuffer()));
  return files.get(id);
}
function decoded(id) {
  if (!sounds.has(id)) {
    const decoding = sound(id).then((file) => speakers.decodeAudioData(file));
    // Browsers put different amounts of silence before the first sound of such a file.
    const start = (buffer) => buffer.getChannelData(0).findIndex((x) => Math.abs(x) > 0.003) / buffer.sampleRate;
    sounds.set(id, decoding.then((buffer) => ({ buffer, start: start(buffer) })));
  }
  return sounds.get(id);
}

async function pluck(string, fret, later = 0) {
  speakers ??= new AudioContext({ latencyHint: 'interactive' });
  speakers.resume();
  const { buffer, start } = await decoded(chosen());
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
  return { string, fret: fret === 0 && x >= place(0) ? frets.length : fret };
}

let last;
neck.addEventListener('pointerdown', (event) => {
  const { string, fret } = under(event);
  last = string;
  pluck(string, fret);
});
neck.addEventListener('pointermove', (event) => {
  if (last === undefined || event.buttons === 0) return (last = undefined);
  const { string, fret } = under(event);
  if (string !== last) pluck((last = string), fret);
});
for (const end of ['pointerup', 'pointercancel']) window.addEventListener(end, () => (last = undefined));

strum.addEventListener('click', ({ target }) => {
  const shape = target.dataset?.shape; // low E first, x for a string that stays quiet
  if (!shape) return;
  strings.forEach((line) => line.classList.add('rests'));
  let played = 0;
  [...shape].forEach((fret, i) => fret !== 'x' && pluck(5 - i, Number(fret), played++ * 0.035));
});
strum.addEventListener('change', () => speakers && strum.querySelector('button').click());
for (const reach of ['pointerenter', 'focusin']) for (const part of [neck, strum]) part.addEventListener(reach, () => sound(), { once: true });
strum.hidden = false;
