/**
 * React's window onto the `Studio`.
 *
 *     <StudioProvider studio={studio}>...</StudioProvider>
 *
 *     const studio = useStudio();                       // to dispatch, play and save
 *     const tempo = useView((view) => view.project.tempo);
 *     const link = useLink();
 *     const tuner = useTuner();                         // open, source, microphone; not the needle
 *     const ai = useAi();                               // the sound designer; opens it when first used
 *     const piano = useInstrument('upright-piano');     // loading, ready, missing
 *     const exporting = useExporting();                 // null, or which track it makes now
 *     const song = useCurrentSong();                    // the id of the open song, for lists of songs
 *     const opened = useOpened();                       // another value for each song that is opened
 *     const jam = useJam();                             // null, unless a guest in somebody else's song
 *     useFrame((status, playhead) => { meter.current!.style.scale = `1 ${status.masterPeak[0]}`; });
 *
 * Select as little as possible: a component redraws only when what it selected changes. Meters,
 * strings, the playhead and `studio.tuner.reading` change 60 times a second and belong in `useFrame`,
 * not in state.
 */
import { createContext, use, useEffect, useLayoutEffect, useMemo, useRef, useSyncExternalStore, type ReactNode } from 'react';
import { isIn, type Jam } from './jam';
import type { EngineStatus, SessionView } from './model';
import { memoizeSelector, shallowEqual } from './select';
import type { AiState, AudioState, Exporting, InstrumentState, MidiLink, Studio, TunerState } from './studio';

const StudioContext = createContext<Studio | null>(null);

export interface StudioProviderProps {
  studio: Studio;
  children: ReactNode;
  /** What guests see until they are let in, and when it is over. Without one they see the interface all the time. */
  door?: ReactNode;
}

export function StudioProvider({ studio, children, door = null }: StudioProviderProps) {
  return (
    <StudioContext value={studio}>
      <Door door={door}>{children}</Door>
    </StudioContext>
  );
}

function Door({ door, children }: { door: ReactNode; children: ReactNode }) {
  const jam = useJam();
  return jam && !isIn(jam) && door !== null ? door : children;
}

export function useStudio(): Studio {
  const studio = use(StudioContext);
  if (!studio) throw new Error('useStudio needs a <StudioProvider> above it');
  return studio;
}

/** Optional studio access for components that also render standalone in tests. */
export function useOptionalStudio(): Studio | null {
  return use(StudioContext);
}

/**
 * Part of the song or session state. Redraws when the selected value changes; objects and arrays
 * built by the selector are compared one level deep, so `(v) => ({ a: v.x, b: v.y })` is fine.
 */
export function useView<T>(
  select: (view: SessionView) => T,
  isEqual: (a: T, b: T) => boolean = shallowEqual,
): T {
  const studio = useStudio();
  const latest = useRef({ select, isEqual });
  latest.current = { select, isEqual };
  // One memory per component, so that an inline selector does not look new on every render.
  const selection = useMemo(() => memoizeSelector<SessionView, T>(() => latest.current), []);
  return useSyncExternalStore(studio.subscribe, () => selection(studio.view));
}

export function useAudio(): AudioState {
  const studio = useStudio();
  return useSyncExternalStore(studio.subscribe, () => studio.audio);
}

/** Subscribe to the current tab's live MCP connection state for status badges and controls. */
export function useLivePlayer() {
  const studio = useStudio();
  return useSyncExternalStore(studio.subscribe, () => studio.live?.state ?? null);
}

export function useLink(): MidiLink {
  const studio = useStudio();
  return useSyncExternalStore(studio.subscribe, () => studio.link);
}

/** Sound that is being made into files at the moment, or null. */
export function useExporting(): Exporting | null {
  const studio = useStudio();
  return useSyncExternalStore(studio.subscribe, () => studio.exporting);
}

/** The id of the open song among those kept in this browser. */
export function useCurrentSong(): string {
  const studio = useStudio();
  return useSyncExternalStore(studio.subscribe, () => studio.currentSong);
}

/** Another value for each song that is opened, for what belongs to the song on the screen. */
export function useOpened(): string {
  const studio = useStudio();
  return useSyncExternalStore(studio.subscribe, () => studio.opened);
}

/** The session this page is a guest in, or null when the song is one's own. */
export function useJam(): Jam | null {
  const studio = useStudio();
  return useSyncExternalStore(studio.subscribe, () => studio.jam);
}

export function useTuner(): TunerState {
  const { tuner } = useStudio();
  return useSyncExternalStore(tuner.subscribe, () => tuner.state);
}

/** Use it in the panel only: the designer is made ready when the first component asks for it. */
export function useAi(): AiState {
  const { ai } = useStudio();
  useEffect(() => {
    ai.open().catch((error: unknown) => console.error('The sound designer did not start', error));
  }, [ai]);
  return useSyncExternalStore(ai.subscribe, () => ai.state);
}

/** How far a recorded instrument is; undefined when no sound has needed it yet. */
export function useInstrument(id: string): InstrumentState | undefined {
  const studio = useStudio();
  return useSyncExternalStore(studio.subscribe, () => studio.instruments.get(id));
}

/** Draws one frame. `playhead` is the smoothed song position in ticks, `now` is in milliseconds. */
export type FrameCallback = (status: EngineStatus, playhead: number, now: number) => void;

const frameCallbacks = new Set<(now: number) => void>();
let frameRequest = 0;

function runFrame(now: number): void {
  frameRequest = requestAnimationFrame(runFrame);
  for (const callback of frameCallbacks) callback(now);
}

/**
 * Runs before every screen refresh while the component is shown, with the latest engine status.
 * Write to the DOM or a canvas through refs; do not set state.
 */
export function useFrame(callback: FrameCallback): void {
  const studio = useStudio();
  const latest = useRef(callback);
  latest.current = callback;
  // A layout effect, so that it is gone before React clears the refs the callback draws through.
  useLayoutEffect(() => {
    const draw = (now: number) => latest.current(studio.status, studio.playheadTick(), now);
    frameCallbacks.add(draw);
    if (frameCallbacks.size === 1) frameRequest = requestAnimationFrame(runFrame);
    return () => {
      frameCallbacks.delete(draw);
      if (frameCallbacks.size === 0) cancelAnimationFrame(frameRequest);
    };
  }, [studio]);
}
