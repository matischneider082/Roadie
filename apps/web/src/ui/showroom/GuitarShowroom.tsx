import { useEffect, useId, useLayoutEffect, useRef, useState, type KeyboardEvent } from 'react';
import { useStudio, useView } from '../../core/react';
import { SoundEdit } from '../board/soundEdit';
import { Button, Icon, IconButton, useReducedMotion } from '../controls';
import { bodyOutline } from './geometry';
import { GUITARS, guitarPatch, previewStrum, type Guitar } from './guitars';
import { CAMERAS, createRenderer, cssColor, type Camera } from './renderer';
import './showroom.css';

// Draft thumbnails from the instrument profiles so even the picker shows the correct cutaways.
const silhouettes = GUITARS.map(({ id }) =>
  bodyOutline(id)
    .map(([x, y]) => x.toFixed(3) + ',' + (-y).toFixed(3))
    .join(' '),
);

// A small, front-facing instrument with its own lacquer, neck and pickup layout.
function Miniature({ guitar, index }: { guitar: Guitar; index: number }) {
  // Scope each gradient to one picker, including when two showrooms exist in a transition.
  const gradient = useId(),
    finish = guitar.finishes[0];
  const acoustic = guitar.id === 'dreadnought' || guitar.id === 'classical';
  return (
    <svg viewBox="-2.3 -3.7 4.6 6.1" aria-hidden="true" className="showroom-mini">
      <defs>
        <radialGradient id={gradient}>
          <stop stopColor={cssColor(finish.body, 1.2)} />
          <stop offset=".56" stopColor={cssColor(finish.body)} />
          <stop offset="1" stopColor={cssColor(finish.edge)} />
        </radialGradient>
      </defs>
      <g transform="rotate(16)">
        <polygon
          points={silhouettes[index]}
          fill={'url(#' + gradient + ')'}
          stroke={cssColor(finish.body)}
          strokeWidth=".055"
        />
        <path
          d="M-.3 -1 L-.2 -3.5 H.2 L.3 -1Z"
          fill={cssColor(finish.fretboard)}
          stroke={cssColor(finish.neck)}
          strokeWidth=".055"
        />
        {acoustic ? (
          <circle cy="-.24" r=".44" fill="currentColor" />
        ) : (
          <path d="M-.39 -.5h.78M-.39 .25h.78" stroke={cssColor(finish.pickguard)} strokeWidth=".27" />
        )}
        <path d="M-.45 .79h.9M-.17 -2h.34M-.17 -2.6h.34" stroke={cssColor(finish.hardware)} strokeWidth=".09" />
      </g>
    </svg>
  );
}

// An isolated preview can be cancelled while the core loads or while a chord is ringing.
function useAudition() {
  // Allocate audio only from a player gesture and cache the compiled program for the next guitar.
  const studio = useStudio(),
    context = useRef<AudioContext | null>(null);
  const source = useRef<AudioBufferSourceNode | null>(null),
    module = useRef<Promise<WebAssembly.Module> | null>(null);
  const generation = useRef(0);
  const [playing, setPlaying] = useState(false),
    [error, setError] = useState('');

  // Invalidate pending work before stopping a source, so a previous callback cannot end a new chord.
  function stop(): void {
    generation.current++;
    source.current?.stop();
    source.current = null;
    setPlaying(false);
    setError('');
  }

  // Fetch the same versioned offline resource as the main studio, keeping its live engine independent.
  async function play(guitar: Guitar, pluck: () => void): Promise<void> {
    stop();
    // Remember this request so a later stop or model change cancels it.
    const ticket = generation.current;
    setPlaying(true);
    try {
      // The reference patch supplies the rest of the signal chain even in an empty project.
      const patch = studio.catalog.patches.find((p) => p.category === (guitar.id === 'studioBass' ? 'bass' : 'guitar'));
      if (!patch) throw new Error('Missing guitar sound');
      // Resume the context during the gesture so the browser permits playback.
      const audio = (context.current ??= new AudioContext());
      const version = import.meta.env.PROD ? '?v=' + __CORE_VERSION__ : '';
      module.current ??= WebAssembly.compileStreaming(fetch(import.meta.env.BASE_URL + 'roadie.wasm' + version));
      // Start rendering only after both the audio device and core are ready.
      const [program] = await Promise.all([module.current, audio.resume()]);
      if (ticket !== generation.current) return;
      // The preview uses its own buffer, so it cannot enter a recording or alter the undo history.
      const samples = previewStrum(program, patch, guitar, audio.sampleRate);
      const buffer = audio.createBuffer(1, samples.length, audio.sampleRate),
        node = audio.createBufferSource();
      buffer.copyToChannel(samples, 0);
      node.buffer = buffer;
      node.connect(audio.destination);
      source.current = node;
      // Release this buffer without disturbing a newer audition.
      node.onended = () => {
        node.disconnect();
        if (generation.current === ticket) {
          source.current = null;
          setPlaying(false);
        }
      };
      node.start();
      pluck();
    } catch {
      if (ticket !== generation.current) return;
      module.current = null;
      setPlaying(false);
      setError('Could not play the preview. Check audio and try again.');
    }
  }

  // Stop playback even if the player leaves while the module is loading.
  useEffect(
    () => () => {
      generation.current++;
      source.current?.stop();
      void context.current?.close();
      context.current = null;
    },
    [],
  );
  return { playing, error, play, stop };
}

// Keep browsing independent of the armed track until a player explicitly chooses an instrument.
export function GuitarShowroom({ onClose }: { onClose?: () => void }) {
  // Select only the track identity; SoundEdit reads the latest patch at the instant of the edit.
  const studio = useStudio(),
    reduced = useReducedMotion(),
    preview = useAudition();
  const track = useView((view) => view.project.tracks.find(({ id }) => id === view.armed)?.id);
  const [index, setIndex] = useState(0),
    [swatch, setSwatch] = useState(0);
  const [preset, setPreset] = useState<Camera>('full'),
    [notice, setNotice] = useState('');
  const guitar = GUITARS[index]!,
    finish = guitar.finishes[swatch]!;
  const stage = useRef<HTMLDivElement>(null),
    panel = useRef<HTMLDivElement>(null),
    picker = useRef<HTMLDivElement>(null);
  const dialog = useRef<HTMLDialogElement>(null),
    renderer = useRef<ReturnType<typeof createRenderer> | null>(null);
  const title = useId(),
    modal = !!onClose;

  // Native modal focus containment protects the studio underneath, while an embedded view remains non-modal.
  useLayoutEffect(() => {
    // Keep the mounted node available to the cleanup even after its ref clears.
    const element = dialog.current!;
    if (modal) element.showModal();
    else element.show();
    return () => element.close();
  }, [modal]);

  // Keep one renderer per visit, including through finish and camera changes.
  useLayoutEffect(() => {
    // One canvas pair owns both the WebGL renderer and its software fallback.
    const view = createRenderer(stage.current!, guitar.id, finish, reduced);
    renderer.current = view;
    view.camera(preset);
    return () => {
      renderer.current = null;
      view.dispose();
    };
  }, [reduced]);

  // Keep the active thumbnail visible without moving the window or the specification sheet.
  useLayoutEffect(() => {
    renderer.current?.select(guitar.id, finish);
    // Measure the selected thumbnail in the scroll container’s coordinate system.
    const strip = picker.current!,
      choice = strip.children[index] as HTMLElement;
    strip.scrollTo({
      left: choice.offsetLeft + (choice.clientWidth - strip.clientWidth) / 2,
      behavior: reduced ? 'instant' : 'smooth',
    });
  }, [index, guitar, finish, reduced]);

  // Wrap around both ends and avoid carrying an unsupported finish into the next model.
  function choose(next: number): void {
    preview.stop();
    renderer.current?.pluck(false);
    setNotice('');
    setSwatch(0);
    setIndex((next + GUITARS.length) % GUITARS.length);
    panel.current?.scrollTo(0, 0);
    panel.current?.parentElement?.scrollTo(0, 0);
  }

  // Leave the song unchanged if the track disappeared while a selection was being made.
  function equip(matched: boolean): void {
    if (track === undefined || studio.view.armed !== track) return;
    new SoundEdit(studio, track).step((patch) => guitarPatch(patch, guitar, matched));
    if (onClose) onClose();
    else setNotice(matched ? 'Guitar and amp applied.' : 'Guitar applied.');
  }

  // Keep transport shortcuts out of a modal showroom, including Space on a focussed button.
  function keys(event: KeyboardEvent<HTMLDialogElement>): void {
    if (modal) event.stopPropagation();
    if (event.altKey || event.ctrlKey || event.metaKey) return;
    if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') {
      event.preventDefault();
      // Keep focus on the new instrument when its swatches replace the previously focused button.
      const next = (index + (event.key === 'ArrowLeft' ? -1 : 1) + GUITARS.length) % GUITARS.length;
      choose(next);
      if (event.target instanceof Element && event.target.closest('.showroom-finishes, .showroom-strip')) {
        (picker.current?.children[next] as HTMLElement | undefined)?.focus({ preventScroll: true });
      }
    } else if (event.key === 'Escape' && onClose) {
      event.preventDefault();
      onClose();
    }
  }

  return (
    <dialog
      ref={dialog}
      className="guitar-showroom"
      aria-labelledby={title}
      onKeyDown={keys}
      onCancel={(event) => {
        event.preventDefault();
        onClose?.();
      }}
    >
      <div className="showroom-stage">
        <div className="showroom-tools">
          {onClose && <IconButton label="Close showroom" icon="close" onClick={onClose} />}
          <div className="showroom-cameras" role="group" aria-label="Camera view">
            {CAMERAS.map(({ value, label }) => (
              <Button
                key={value}
                aria-pressed={preset === value}
                onClick={() => {
                  setPreset(value);
                  renderer.current?.camera(value);
                }}
              >
                {label}
              </Button>
            ))}
          </div>
        </div>
        <div
          ref={stage}
          className="showroom-canvas"
          role="img"
          aria-label={guitar.name + ', ' + finish.name + '. Drag to rotate. Pinch or scroll to zoom.'}
        />
        <div className="showroom-zoom">
          <IconButton icon="reset" label="Turn guitar" onClick={() => renderer.current?.turn()} />
          <IconButton icon="plus" label="Zoom in" onClick={() => renderer.current?.magnify(1.22)} />
          <IconButton icon="minus" label="Zoom out" onClick={() => renderer.current?.magnify(1 / 1.22)} />
        </div>
        <nav className="showroom-carousel" aria-label="Guitars">
          <IconButton icon="left" label="Previous guitar" onClick={() => choose(index - 1)} />
          <div ref={picker} className="showroom-strip">
            {GUITARS.map((item, i) => (
              <button
                key={item.id}
                type="button"
                aria-label={item.name}
                title={item.name}
                aria-current={index === i ? 'true' : undefined}
                onClick={() => choose(i)}
              >
                <Miniature guitar={item} index={i} />
              </button>
            ))}
          </div>
          <span className="showroom-count">
            {index + 1} / {GUITARS.length}
          </span>
          <IconButton icon="right" label="Next guitar" onClick={() => choose(index + 1)} />
        </nav>
      </div>
      <section className="showroom-panel" aria-label="Instrument details">
        <div className="showroom-details scrolls" ref={panel}>
          <header aria-live="polite" aria-atomic="true">
            <h1 id={title}>{guitar.name}</h1>
            <p>{guitar.family}</p>
          </header>
          <div className="showroom-price">
            <strong>{guitar.priceLabel}</strong>
            <span>Illustrative studio reference</span>
          </div>
          <div className="showroom-finishes" role="group" aria-label="Finish">
            <div>
              <span>Finish</span>
              <strong aria-live="polite">{finish.name}</strong>
            </div>
            {guitar.finishes.map((color, i) => (
              <button
                type="button"
                key={color.name}
                aria-label={color.name}
                title={color.name}
                aria-pressed={swatch === i}
                onClick={() => setSwatch(i)}
              >
                <span
                  style={{
                    background:
                      'radial-gradient(ellipse at 38% 34%, ' +
                      cssColor(color.body, 1.32) +
                      ', ' +
                      cssColor(color.body) +
                      ' 32%, ' +
                      cssColor(color.edge) +
                      ' 88%)',
                  }}
                >
                  {swatch === i && <Icon name="check" size={18} />}
                </span>
              </button>
            ))}
          </div>
          <div className="showroom-stats" aria-label="Tone comparison" role="group">
            {Object.entries(guitar.stats).map(([name, value]) => (
              <div key={name}>
                <span>{name}</span>
                <span className="showroom-bar" aria-hidden="true">
                  <i style={{ transform: 'scaleX(' + value / 100 + ')' }} />
                </span>
                <strong>{value}</strong>
              </div>
            ))}
          </div>
          <dl>
            {Object.entries(guitar.specs).map(([name, value]) => (
              <div key={name}>
                <dt>{name}</dt>
                <dd>{value}</dd>
              </div>
            ))}
          </dl>
        </div>
        <footer className="showroom-actions">
          <div role="status">{preview.error || (track === undefined ? 'Arm a track to use this guitar.' : notice)}</div>
          <Button
            variant="second"
            icon={preview.playing ? 'stop' : 'play'}
            onClick={() => {
              if (preview.playing) {
                preview.stop();
                renderer.current?.pluck(false);
              } else void preview.play(guitar, () => renderer.current?.pluck());
            }}
          >
            {preview.playing ? 'Stop' : 'Audition'}
          </Button>
          <Button variant="answer" disabled={track === undefined} onClick={() => equip(false)}>
            Play this guitar
          </Button>
          <Button disabled={track === undefined} onClick={() => equip(true)}>
            Equip with matched amp
          </Button>
        </footer>
      </section>
    </dialog>
  );
}
