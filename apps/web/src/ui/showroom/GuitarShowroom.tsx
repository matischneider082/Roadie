import { useCallback, useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent } from 'react';
import lockFile from '../../../../../crates/rh-dsp/presets/lock.json';
import { download, fileName } from '../../core/download';
import {
  hashConfig,
  loadSavedProfiles,
  saveProfiles,
  serializeProfile,
  type SoundProfile,
} from '../../core/measureProfile';
import type { AmpKind, CabKind, DirtKind, MicKind, MotionKind, Patch } from '../../core/model';
import { useStudio, useView } from '../../core/react';
import { withAmp, withCab, withDirt, withMic, withMode, withMotion } from '../board/pedals';
import { SoundEdit } from '../board/soundEdit';
import { Button, Icon, IconButton, useReducedMotion, type IconName } from '../controls';
import { showroomTarget } from '../frame/state';
import {
  ampHistoryOf,
  cabHistoryOf,
  micHistoryOf,
  searchCatalog,
  type AmpEntry,
  type CatalogHit,
  type FxEntry,
  type InstrumentEntry,
  type InstrumentFamily,
  type SourceRef,
} from './catalog';
import { bodyOutline, type ShowcaseModel } from './geometry';
import { GUITARS, guitarPatch, previewStrum, type Finish, type Guitar, type RGB } from './guitars';
import { ProfileStudio } from './ProfileStudio';
import { CAMERAS, createRenderer, cssColor, type Camera } from './renderer';
import './showroom.css';

// Narrow the embedded preset lockfile once so every card can show reproducible hashes and metrics.
interface LockDerivation {
  format: string;
  id: string;
  name: string;
  category: string;
  stimulus: string;
  sampleRate: number;
  configHash: string;
  metricsHash: string;
  config: Patch;
  metrics: {
    loudness: number;
    peakDb: number;
    attackMs: number;
    decaySecs: number;
    brightnessHz: number;
  };
  stats: Record<string, number>;
}

const LOCK = lockFile as unknown as { derivations: readonly LockDerivation[] };
const LOCK_BY_ID = new Map(LOCK.derivations.map((entry) => [entry.id, entry]));
const LOCK_BY_INSTRUMENT = new Map<string, LockDerivation>();
const LOCK_BY_AMP = new Map<string, LockDerivation>();
const LOCK_BY_CAB = new Map<string, LockDerivation>();
const LOCK_BY_MIC = new Map<string, LockDerivation>();
const LOCK_BY_FX = new Map<string, LockDerivation>();
for (const entry of LOCK.derivations) {
  const voice = entry.config.layers[0]?.voice;
  if (voice?.type === 'sampled' && !LOCK_BY_INSTRUMENT.has(voice.instrument)) {
    LOCK_BY_INSTRUMENT.set(voice.instrument, entry);
  }
  const { amp, cab, mic, comp, echoKind, spaceKind } = entry.config.shape;
  if (!LOCK_BY_AMP.has(amp)) LOCK_BY_AMP.set(amp, entry);
  if (!LOCK_BY_CAB.has(cab)) LOCK_BY_CAB.set(cab, entry);
  if (!LOCK_BY_MIC.has(mic)) LOCK_BY_MIC.set(mic, entry);
  if (entry.config.dirt.kind !== 'none' && !LOCK_BY_FX.has(`dirt:${entry.config.dirt.kind}`)) {
    LOCK_BY_FX.set(`dirt:${entry.config.dirt.kind}`, entry);
  }
  if (entry.config.motion !== 'none' && !LOCK_BY_FX.has(`motion:${entry.config.motion}`)) {
    LOCK_BY_FX.set(`motion:${entry.config.motion}`, entry);
  }
  if (!LOCK_BY_FX.has(`comp:${comp}`)) LOCK_BY_FX.set(`comp:${comp}`, entry);
  if (!LOCK_BY_FX.has(`echo:${echoKind}`)) LOCK_BY_FX.set(`echo:${echoKind}`, entry);
  if (!LOCK_BY_FX.has(`space:${spaceKind}`)) LOCK_BY_FX.set(`space:${spaceKind}`, entry);
}

// Navigation tabs covering all six instrument families, rig hardware, FX, and saved user profiles.
const TABS = [
  { id: 'guitar', label: 'Guitars' },
  { id: 'bass', label: 'Basses' },
  { id: 'drums', label: 'Drums' },
  { id: 'keyboard', label: 'Keys' },
  { id: 'trumpet', label: 'Trumpets' },
  { id: 'saxophone', label: 'Sax' },
  { id: 'amp', label: 'Amps' },
  { id: 'cab', label: 'Cabs' },
  { id: 'mic', label: 'Mics' },
  { id: 'fx', label: 'FX' },
  { id: 'profile', label: 'My Profiles' },
] as const;
type TabId = (typeof TABS)[number]['id'];

// Shared finish defaults for non-guitar 3D models tinted from encyclopedia RGB tuples.
const neutralTrim: RGB = [0.76, 0.77, 0.75];
const darkTrim: RGB = [0.14, 0.13, 0.12];
const warmWood: RGB = [0.46, 0.25, 0.13];

// Build a PBR finish tint for non-guitar 3D gear from encyclopedia RGB colors.
function tintFinish(name: string, color: RGB, metal = false): Finish {
  const edge: RGB = [color[0] * 0.45, color[1] * 0.45, color[2] * 0.45];
  return {
    name,
    body: color,
    edge,
    neck: warmWood,
    fretboard: darkTrim,
    pickguard: darkTrim,
    hardware: metal ? color : neutralTrim,
    metalness: metal ? 0.85 : 0.18,
    roughness: metal ? 0.26 : 0.42,
    clearcoat: metal ? 0.35 : 0.65,
    grain: metal ? 'metallic' : 'solid',
  };
}

// Cache guitar silhouette SVG polygons once at module load for crisp picker thumbnails.
const guitarById = new Map(GUITARS.map((g) => [g.id, g]));
const silhouettes = new Map(
  GUITARS.map(({ id }) => [
    id,
    bodyOutline(id)
      .map(([x, y]) => x.toFixed(3) + ',' + (-y).toFixed(3))
      .join(' '),
  ]),
);

// Convert a user-measured profile into a searchable catalog hit matching the shared shape.
function profileToHit(profile: SoundProfile): CatalogHit {
  return {
    kind: 'profile',
    id: profile.configHash,
    name: profile.name,
    family: profile.family as InstrumentFamily,
    tags: ['custom', 'measured', profile.family, profile.matchedRig.amp],
    era: profile.era,
    maker: profile.maker,
    color: profile.finish.body,
    stats: profile.stats,
    source: profile.source,
    specs: {
      'Config hash': `${profile.configHash.slice(0, 19)}…`,
      'Matched amp': profile.matchedRig.amp,
      'Matched cab': profile.matchedRig.cab,
      Centroid: profile.measurements.durationSecs ? `${Math.round(profile.measurements.centroidHz)} Hz` : 'Imported',
    },
  };
}

// Single-speaker and dual-speaker cabinet sets so each cab renders its actual driver count.
const SINGLE_SPEAKER_CABS = new Set(['combo1x8', 'combo1x12Tweed', 'combo1x12American', 'pocketRadio']);
const PAIR_SPEAKER_CABS = new Set(['combo2x12Open', 'combo2x12Alnico', 'cab2x12Closed']);

// Map any catalog hit to its corresponding 3D model, finish, and optional guitar record.
function modelForHit(hit: CatalogHit, profile?: SoundProfile): { model: ShowcaseModel; finish: Finish; guitar?: Guitar } {
  if (hit.kind === 'profile' && profile) {
    return { model: profile.model, finish: profile.finish };
  }
  if (hit.kind === 'instrument') {
    const guitar = guitarById.get(hit.id as Guitar['id']);
    return {
      model: hit.model,
      finish: guitar?.finishes[0] ?? tintFinish(hit.name, hit.color, hit.family === 'trumpet' || hit.family === 'saxophone'),
      guitar,
    };
  }
  if (hit.kind === 'amp') {
    return { model: hit.id === 'none' ? 'signalDirect' : 'ampHead', finish: tintFinish(hit.name, hit.color) };
  }
  if (hit.kind === 'cab') {
    const cabModel: ShowcaseModel =
      hit.id === 'direct' || hit.id === 'matched'
        ? 'signalDirect'
        : SINGLE_SPEAKER_CABS.has(hit.id)
          ? 'cabCombo'
          : PAIR_SPEAKER_CABS.has(hit.id)
            ? 'cab2x12'
            : 'cabStack';
    return { model: cabModel, finish: tintFinish(hit.name, hit.color) };
  }
  if (hit.kind === 'mic') return { model: 'studioMic', finish: tintFinish(hit.name, hit.color, true) };
  return {
    model: hit.id === 'none' ? 'signalDirect' : 'pedalFx',
    finish: tintFinish(hit.name, hit.color ?? neutralTrim),
  };
}

// Resolve an exact locked factory derivation without blindly falling back to an unrelated family preset.
function lockForHit(hit: CatalogHit): LockDerivation | undefined {
  if (hit.kind === 'instrument') {
    const inst = hit as InstrumentEntry;
    if (inst.presetId && LOCK_BY_ID.has(inst.presetId)) return LOCK_BY_ID.get(inst.presetId);
    if (inst.instrumentId && LOCK_BY_INSTRUMENT.has(inst.instrumentId)) return LOCK_BY_INSTRUMENT.get(inst.instrumentId);
    return undefined;
  }
  if (hit.kind === 'amp') return LOCK_BY_AMP.get(hit.id);
  if (hit.kind === 'cab') return LOCK_BY_CAB.get(hit.id);
  if (hit.kind === 'mic') return LOCK_BY_MIC.get(hit.id);
  if (hit.kind === 'fx') {
    const fx = hit as FxEntry;
    return LOCK_BY_FX.get(`${fx.group}:${fx.id}`);
  }
  return undefined;
}

// Render a compact thumbnail for either a guitar silhouette or a non-guitar catalog item.
function Thumbnail({ hit, color }: { hit: CatalogHit; color: RGB }) {
  const gradient = useId();
  const guitar = hit.kind === 'instrument' ? guitarById.get(hit.id as Guitar['id']) : undefined;
  if (guitar) {
    const finish = guitar.finishes[0];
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
            points={silhouettes.get(guitar.id)}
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
  const icon: IconName =
    hit.kind === 'amp'
      ? 'sliders'
      : hit.kind === 'cab'
        ? 'layers'
        : hit.kind === 'mic'
          ? 'microphone'
          : hit.kind === 'fx'
            ? 'sparkle'
            : hit.kind === 'profile'
              ? 'keep'
              : 'guitar';
  return (
    <span className="showroom-chip-glyph" style={{ background: cssColor(color, 0.45), borderColor: cssColor(color, 0.9) }}>
      <Icon name={icon} size={18} />
    </span>
  );
}

// Keep preview playback isolated from the live studio engine and undo history.
function useAudition() {
  const studio = useStudio();
  const context = useRef<AudioContext | null>(null);
  const source = useRef<AudioBufferSourceNode | null>(null);
  const module = useRef<Promise<WebAssembly.Module> | null>(null);
  const generation = useRef(0);
  const [playing, setPlaying] = useState(false);
  const [error, setError] = useState('');

  // Stop any running preview buffer and bump the generation counter to cancel stale loads.
  function stop(): void {
    generation.current++;
    source.current?.stop();
    source.current = null;
    setPlaying(false);
    setError('');
  }

  // Compile WASM lazily and render a short isolated strum without touching the studio engine.
  async function play(guitar: Guitar, pluck: () => void): Promise<void> {
    stop();
    const ticket = generation.current;
    setPlaying(true);
    try {
      const patch = studio.catalog.patches.find((p) => p.category === (guitar.id === 'studioBass' ? 'bass' : 'guitar'));
      if (!patch) throw new Error('Missing guitar sound');
      const audio = (context.current ??= new AudioContext());
      const version = import.meta.env.PROD ? '?v=' + __CORE_VERSION__ : '';
      module.current ??= WebAssembly.compileStreaming(fetch(import.meta.env.BASE_URL + 'roadie.wasm' + version));
      const [program] = await Promise.all([module.current, audio.resume()]);
      if (ticket !== generation.current) return;
      const samples = previewStrum(program, patch, guitar, audio.sampleRate);
      const buffer = audio.createBuffer(1, samples.length, audio.sampleRate);
      const node = audio.createBufferSource();
      buffer.copyToChannel(samples, 0);
      node.buffer = buffer;
      node.connect(audio.destination);
      source.current = node;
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

// Unified 3D showroom, sourced encyclopedia retrieval surface, Nix-like derivation viewer, and profile uploader.
export function GuitarShowroom({ onClose }: { onClose?: () => void }) {
  const studio = useStudio();
  const reduced = useReducedMotion();
  const preview = useAudition();
  const track = useView((view) => view.project.tracks.find(({ id }) => id === view.armed)?.id);
  const basePatch = useView(
    (view) => view.project.tracks.find(({ id }) => id === view.armed)?.patch ?? studio.catalog.patches[0]!,
  );
  const target = showroomTarget.use();

  const [tab, setTab] = useState<TabId>(() =>
    target && TABS.some((item) => item.id === target.tab) ? (target.tab as TabId) : 'guitar',
  );
  const [query, setQuery] = useState('');
  const [profiling, setProfiling] = useState(false);
  const [profilePreview, setProfilePreview] = useState<{ model: ShowcaseModel; finish: Finish } | null>(null);
  const [profiles, setProfiles] = useState<SoundProfile[]>(loadSavedProfiles);
  const [index, setIndex] = useState(0);
  const [swatch, setSwatch] = useState(0);
  const [preset, setPreset] = useState<Camera>('full');
  const [notice, setNotice] = useState('');

  const stage = useRef<HTMLDivElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const picker = useRef<HTMLDivElement>(null);
  const dialog = useRef<HTMLDialogElement>(null);
  const renderer = useRef<ReturnType<typeof createRenderer> | null>(null);
  const title = useId();
  const modal = !!onClose;
  const handlePreviewChange = useCallback((model: ShowcaseModel, finish: Finish) => {
    setProfilePreview({ model, finish });
  }, []);

  // Apply an external tab + optional item jump (such as Pedalboard "About rig") when it arrives.
  useEffect(() => {
    if (target && TABS.some((item) => item.id === target.tab)) {
      const nextTab = target.tab as TabId;
      setTab(nextTab);
      setQuery('');
      const initialList =
        nextTab === 'amp' || nextTab === 'cab' || nextTab === 'mic' || nextTab === 'fx'
          ? searchCatalog({ kind: nextTab })
          : nextTab === 'profile'
            ? []
            : searchCatalog({ kind: 'instrument', family: nextTab });
      const foundIdx = target.itemId ? initialList.findIndex((item) => item.id === target.itemId) : -1;
      setIndex(foundIdx >= 0 ? foundIdx : 0);
      setSwatch(0);
      setProfiling(false);
      panel.current?.scrollTo(0, 0);
      showroomTarget.set(null);
    }
  }, [target]);

  // Filter catalog entries and user profiles through the shared Smart Search engine.
  const profileHits = useMemo(() => profiles.map(profileToHit), [profiles]);
  const profileById = useMemo(() => new Map(profiles.map((p) => [p.configHash, p])), [profiles]);
  const hits = useMemo(() => {
    const trimmed = query.trim();
    if (trimmed) return searchCatalog({ query: trimmed }, profileHits);
    if (tab === 'profile') return profileHits;
    if (tab === 'amp' || tab === 'cab' || tab === 'mic' || tab === 'fx') return searchCatalog({ kind: tab });
    return searchCatalog({ kind: 'instrument', family: tab });
  }, [tab, query, profileHits]);

  const safeIndex = hits.length > 0 ? Math.min(index, hits.length - 1) : 0;
  const activeHit = hits[safeIndex];
  const activeProfile = activeHit?.kind === 'profile' ? profileById.get(activeHit.id) : undefined;
  const resolved = activeHit ? modelForHit(activeHit, activeProfile) : undefined;
  const activeGuitar = resolved?.guitar;
  const activeFinish = activeGuitar ? activeGuitar.finishes[Math.min(swatch, activeGuitar.finishes.length - 1)]! : resolved?.finish;
  const activeModel: ShowcaseModel = profiling && profilePreview ? profilePreview.model : (resolved?.model ?? 'singleCut');
  const previewFinish = profiling && profilePreview ? profilePreview.finish : activeFinish;
  const activeLock = activeHit ? lockForHit(activeHit) : undefined;
  const guitarDerivation = useMemo(() => {
    if (!activeGuitar || activeLock) return undefined;
    const patch = guitarPatch(basePatch, activeGuitar, true);
    return {
      format: 'roadie-derivation/v1',
      id: activeGuitar.id,
      name: activeGuitar.name,
      category: 'guitar',
      configHash: hashConfig(patch),
      config: patch,
      ...(activeHit?.source ? { source: activeHit.source } : {}),
    };
  }, [activeGuitar, activeLock, basePatch, activeHit]);

  useLayoutEffect(() => {
    const element = dialog.current!;
    if (modal) element.showModal();
    else element.show();
    return () => element.close();
  }, [modal]);

  useLayoutEffect(() => {
    const view = createRenderer(stage.current!, activeModel, activeFinish ?? GUITARS[0]!.finishes[0], reduced);
    renderer.current = view;
    view.camera(preset);
    return () => {
      renderer.current = null;
      view.dispose();
    };
  }, [reduced]);

  useLayoutEffect(() => {
    if (!previewFinish) return;
    renderer.current?.setModel(activeModel, previewFinish);
    const strip = picker.current;
    const choice = strip?.children[safeIndex] as HTMLElement | undefined;
    if (strip && choice) {
      strip.scrollTo({
        left: choice.offsetLeft + (choice.clientWidth - strip.clientWidth) / 2,
        behavior: reduced ? 'instant' : 'smooth',
      });
    }
  }, [activeModel, previewFinish, safeIndex, reduced]);

  // Select a carousel index, stop preview audio, and reset the details scroll position.
  function choose(next: number): void {
    if (hits.length === 0) return;
    preview.stop();
    renderer.current?.pluck(false);
    setNotice('');
    setSwatch(0);
    setIndex((next + hits.length) % hits.length);
    panel.current?.scrollTo(0, 0);
  }

  // Switch gear category tab, clear any active query or profiler view, and reset details scroll.
  function changeTab(next: TabId): void {
    preview.stop();
    setQuery('');
    setProfiling(false);
    setTab(next);
    setIndex(0);
    setSwatch(0);
    setNotice('');
    panel.current?.scrollTo(0, 0);
  }

  // Equip the currently displayed guitar, family instrument, amp, cab, mic, FX, or user profile.
  function equipHit(matchedGuitarRig = false): void {
    if (track === undefined || studio.view.armed !== track || !activeHit) return;
    if (activeGuitar) {
      new SoundEdit(studio, track).step((patch) => guitarPatch(patch, activeGuitar, matchedGuitarRig));
      if (onClose) onClose();
      else setNotice(matchedGuitarRig ? 'Guitar and matched rig applied.' : 'Guitar applied.');
      return;
    }
    if (activeHit.kind === 'profile' && activeProfile) {
      studio.dispatch({ type: 'saveSound', patch: activeProfile.patch });
      new SoundEdit(studio, track).step(() => activeProfile.patch);
      if (onClose) onClose();
      else setNotice('Profile saved and equipped.');
      return;
    }
    if (activeHit.kind === 'instrument') {
      if (activeLock) {
        studio.dispatch({ type: 'setPreset', track, preset: activeLock.id });
        if (onClose) onClose();
        else setNotice(`${activeHit.name} equipped.`);
      }
      return;
    }
    if (activeHit.kind === 'amp') {
      new SoundEdit(studio, track).step((patch) => withAmp(patch, activeHit.id as AmpKind));
    } else if (activeHit.kind === 'cab') {
      new SoundEdit(studio, track).step((patch) => withCab(patch, activeHit.id as CabKind));
    } else if (activeHit.kind === 'mic') {
      new SoundEdit(studio, track).step((patch) => withMic(patch, activeHit.id as MicKind));
    } else if (activeHit.kind === 'fx') {
      const fx = activeHit as FxEntry;
      new SoundEdit(studio, track).step((patch) => {
        if (fx.group === 'dirt') return withDirt(patch, fx.id as DirtKind);
        if (fx.group === 'motion') return withMotion(patch, fx.id as MotionKind);
        if (fx.group === 'comp') return withMode(patch, 'comp', fx.id as Patch['shape']['comp']);
        if (fx.group === 'echo') return withMode(patch, 'echoKind', fx.id as Patch['shape']['echoKind']);
        return withMode(patch, 'spaceKind', fx.id as Patch['shape']['spaceKind']);
      });
    }
    if (onClose) onClose();
    else setNotice(`${activeHit.name} equipped.`);
  }

  // Copy the active profile, factory derivation, or live guitar derivation JSON to the clipboard.
  async function copyDerivation(): Promise<void> {
    const text = activeProfile
      ? serializeProfile(activeProfile)
      : activeLock
        ? JSON.stringify(activeLock, null, 2)
        : guitarDerivation
          ? JSON.stringify(guitarDerivation, null, 2)
          : '';
    if (!text) return;
    try {
      await navigator.clipboard.writeText(text);
      setNotice('Derivation JSON copied.');
    } catch {
      setNotice('Clipboard unavailable.');
    }
  }

  // Remove a saved user profile from localStorage and refresh the visible list.
  function removeProfile(hash: string): void {
    const next = profiles.filter((p) => p.configHash !== hash);
    if (!saveProfiles(next)) {
      setNotice('Could not update saved profiles.');
      return;
    }
    setProfiles(next);
    setIndex(0);
    setNotice('Profile deleted.');
  }

  // Support left/right item navigation and Escape close inside the showroom dialog.
  function keys(event: KeyboardEvent<HTMLDialogElement>): void {
    if (modal) event.stopPropagation();
    if (event.altKey || event.ctrlKey || event.metaKey) return;
    if (event.target instanceof HTMLElement && /^(INPUT|TEXTAREA|SELECT)$/.test(event.target.tagName)) return;
    if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') {
      event.preventDefault();
      choose(safeIndex + (event.key === 'ArrowLeft' ? -1 : 1));
    } else if (event.key === 'Escape' && onClose) {
      event.preventDefault();
      onClose();
    }
  }

  const citation = activeHit?.source as SourceRef | undefined;
  const stats = activeGuitar
    ? Object.entries(activeGuitar.stats)
    : activeHit?.stats
      ? Object.entries(activeHit.stats).map(([k, v]) => [k.replace(/([A-Z])/g, ' $1').replace(/^./, (c) => c.toUpperCase()), v] as const)
      : [];
  const specs = activeGuitar ? Object.entries(activeGuitar.specs) : Object.entries(activeHit?.specs ?? {});
  const ampEntry = activeHit?.kind === 'amp' ? (activeHit as AmpEntry) : undefined;
  const lockedHash = activeProfile?.configHash ?? activeLock?.configHash ?? guitarDerivation?.configHash;
  const isStringed =
    profiling ||
    activeHit?.kind === 'instrument' && (activeHit.family === 'guitar' || activeHit.family === 'bass');
  const stageHidden = !profiling && hits.length === 0;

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
        <div className="showroom-topbar">
          <div className="showroom-tools">
            {onClose && <IconButton label="Close showroom" icon="close" onClick={onClose} />}
            <div className="showroom-cameras" role="group" aria-label="Camera view" style={{ visibility: stageHidden ? 'hidden' : undefined }}>
              {CAMERAS.map(({ value, label }) => (
                <Button
                  key={value}
                  aria-pressed={preset === value}
                  onClick={() => {
                    setPreset(value);
                    renderer.current?.camera(value);
                  }}
                >
                  {isStringed ? label : value === 'full' ? 'Front' : value === 'pickups' ? 'Detail' : 'Angle'}
                </Button>
              ))}
            </div>
            <Button
              variant="switch"
              on={profiling}
              onClick={() => {
                preview.stop();
                setProfiling(!profiling);
              }}
            >
              Measure &amp; Upload
            </Button>
          </div>
          <div className="showroom-browse">
            <input
              type="search"
              className="showroom-search"
              placeholder="Search guitars, amps, cabs, mics, FX, tags…"
              aria-label="Search studio gear catalog"
              value={query}
              onChange={(event) => {
                setQuery(event.target.value);
                setIndex(0);
                setSwatch(0);
                setProfiling(false);
                panel.current?.scrollTo(0, 0);
              }}
            />
            <div className="showroom-tabs" role="tablist" aria-label="Gear categories">
              {TABS.map(({ id, label }) => (
                <button
                  key={id}
                  type="button"
                  role="tab"
                  aria-selected={!query.trim() && tab === id}
                  onClick={() => changeTab(id)}
                >
                  {label}
                </button>
              ))}
            </div>
          </div>
        </div>
        <div
          ref={stage}
          className="showroom-canvas"
          role="img"
          style={{ visibility: stageHidden ? 'hidden' : undefined }}
          aria-label={(activeHit?.name ?? 'Studio showroom') + '. Drag to rotate. Pinch or scroll to zoom.'}
        />
        <div className="showroom-zoom" style={{ visibility: stageHidden ? 'hidden' : undefined }}>
          <IconButton icon="reset" label="Turn model" onClick={() => renderer.current?.turn()} />
          <IconButton icon="plus" label="Zoom in" onClick={() => renderer.current?.magnify(1.22)} />
          <IconButton icon="minus" label="Zoom out" onClick={() => renderer.current?.magnify(1 / 1.22)} />
        </div>
        <nav className="showroom-carousel" aria-label="Catalog items">
          <IconButton icon="left" label="Previous item" onClick={() => choose(safeIndex - 1)} disabled={hits.length < 2} />
          <div ref={picker} className="showroom-strip">
            {hits.map((item, i) => (
              <button
                key={`${item.kind}:${item.id}`}
                type="button"
                aria-label={item.name}
                title={item.name}
                aria-current={safeIndex === i ? 'true' : undefined}
                onClick={() => choose(i)}
              >
                <Thumbnail hit={item} color={item.color ?? neutralTrim} />
              </button>
            ))}
          </div>
          <span className="showroom-count">{hits.length ? `${safeIndex + 1} / ${hits.length}` : '0 / 0'}</span>
          <IconButton icon="right" label="Next item" onClick={() => choose(safeIndex + 1)} disabled={hits.length < 2} />
        </nav>
      </div>

      {profiling ? (
        <ProfileStudio
          basePatch={basePatch}
          onPreviewChange={handlePreviewChange}
          onSave={(profile) => {
            setProfiles(loadSavedProfiles());
            setNotice(`Saved ${profile.name}.`);
          }}
          onEquip={(profile) => {
            setProfiles(loadSavedProfiles());
            if (track !== undefined && studio.view.armed === track) {
              studio.dispatch({ type: 'saveSound', patch: profile.patch });
              new SoundEdit(studio, track).step(() => profile.patch);
            }
            setProfiling(false);
            setQuery('');
            setTab('profile');
            setIndex(0);
            setNotice(`${profile.name} saved and equipped.`);
          }}
          onClose={() => setProfiling(false)}
        />
      ) : (
        <section className="showroom-panel" aria-label="Gear details">
          <div className="showroom-details scrolls" ref={panel}>
            {!activeHit ? (
              <div className="showroom-empty">
                <h1 id={title}>{query.trim() ? 'No matching gear' : tab === 'profile' ? 'No saved profiles yet' : 'No matching gear'}</h1>
                <p>
                  {query.trim()
                    ? 'Try another keyword, clear search, or pick a category tab.'
                    : tab === 'profile'
                      ? 'Measure your guitar or upload a .rhprofile.json / .rhsound.json file to add it here.'
                      : 'Try another keyword, clear search, or pick a category tab.'}
                </p>
                {!query.trim() && tab === 'profile' && (
                  <Button variant="answer" onClick={() => setProfiling(true)}>
                    Measure &amp; Upload
                  </Button>
                )}
              </div>
            ) : (
              <>
                <header aria-live="polite" aria-atomic="true">
                  <h1 id={title}>{activeHit.name}</h1>
                  <p>
                    {[activeHit.era, activeHit.maker].filter(Boolean).join(' · ') ||
                      activeGuitar?.family ||
                      activeHit.kind}
                  </p>
                </header>
                {activeHit.priceLabel && (
                  <div className="showroom-price">
                    <strong>{activeHit.priceLabel}</strong>
                    <span>Illustrative studio reference</span>
                  </div>
                )}
                {activeGuitar && (
                  <div className="showroom-finishes" role="group" aria-label="Finish">
                    <div>
                      <span>Finish</span>
                      <strong aria-live="polite">{activeFinish?.name}</strong>
                    </div>
                    {activeGuitar.finishes.map((color, i) => (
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
                )}
                {(('history' in activeHit && activeHit.history) || citation) && (
                  <div className="showroom-history">
                    {'history' in activeHit && activeHit.history && <p>{activeHit.history}</p>}
                    {citation && (
                      <a href={citation.url} target="_blank" rel="noopener noreferrer">
                        Source: {citation.label}
                      </a>
                    )}
                  </div>
                )}
                {ampEntry && (
                  <dl className="showroom-mods" aria-label="Circuit voicings">
                    <div>
                      <dt>Stock</dt>
                      <dd>{ampEntry.mods.stock}</dd>
                    </div>
                    <div>
                      <dt>Preamp Boost</dt>
                      <dd>{ampEntry.mods.preampBoost}</dd>
                    </div>
                    <div>
                      <dt>Hot Rod</dt>
                      <dd>{ampEntry.mods.hotRod}</dd>
                    </div>
                  </dl>
                )}
                {stats.length > 0 && (
                  <div className="showroom-stats" aria-label="Tone comparison" role="group">
                    {stats.map(([name, value]) => (
                      <div key={name}>
                        <span>{name}</span>
                        <span className="showroom-bar" aria-hidden="true">
                          <i style={{ transform: 'scaleX(' + value / 100 + ')' }} />
                        </span>
                        <strong>{value}</strong>
                      </div>
                    ))}
                  </div>
                )}
                {specs.length > 0 && (
                  <dl>
                    {specs.map(([name, value]) => (
                      <div key={name}>
                        <dt>{name}</dt>
                        <dd>{value}</dd>
                      </div>
                    ))}
                  </dl>
                )}
                {lockedHash && (
                  <div className="showroom-lock" aria-label="Reproducible specification">
                    <div>
                      <span>Reproducible derivation</span>
                      <code title={lockedHash}>{lockedHash.slice(0, 23)}…</code>
                    </div>
                    {activeLock && (
                      <p>
                        {activeLock.metrics.loudness.toFixed(1)} LUFS · {Math.round(activeLock.metrics.brightnessHz)} Hz ·{' '}
                        {activeLock.metrics.attackMs.toFixed(1)} ms · {activeLock.metrics.decaySecs.toFixed(1)} s
                      </p>
                    )}
                    <div className="showroom-lock-actions">
                      <Button onClick={() => void copyDerivation()}>Copy Derivation JSON</Button>
                      {activeProfile && (
                        <>
                          <Button
                            onClick={() =>
                              download(fileName(activeProfile.name, 'rhprofile.json'), serializeProfile(activeProfile), 'application/json')
                            }
                          >
                            Download
                          </Button>
                          <Button onClick={() => removeProfile(activeProfile.configHash)}>Delete</Button>
                        </>
                      )}
                    </div>
                  </div>
                )}
              </>
            )}
          </div>
          {activeHit && (
            <footer className="showroom-actions">
              <div role="status">{preview.error || (track === undefined ? 'Arm a track to equip.' : notice)}</div>
              {activeGuitar && (
                <>
                  <Button
                    variant="second"
                    icon={preview.playing ? 'stop' : 'play'}
                    onClick={() => {
                      if (preview.playing) {
                        preview.stop();
                        renderer.current?.pluck(false);
                      } else void preview.play(activeGuitar, () => renderer.current?.pluck());
                    }}
                  >
                    {preview.playing ? 'Stop' : 'Audition'}
                  </Button>
                  <Button variant="answer" disabled={track === undefined} onClick={() => equipHit(false)}>
                    Play this guitar
                  </Button>
                  <Button disabled={track === undefined} onClick={() => equipHit(true)}>
                    Equip with matched amp
                  </Button>
                </>
              )}
              {!activeGuitar && (
                <Button
                  variant="answer"
                  className="showroom-equip-wide"
                  disabled={track === undefined || (activeHit.kind === 'instrument' && !activeLock)}
                  onClick={() => equipHit(false)}
                >
                  Equip {activeHit.name}
                </Button>
              )}
            </footer>
          )}
        </section>
      )}
    </dialog>
  );
}

// Re-export catalog lookup helpers so Pedalboard and other surfaces share one module boundary.
export { ampHistoryOf, cabHistoryOf, micHistoryOf };
