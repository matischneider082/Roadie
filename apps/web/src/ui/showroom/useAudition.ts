import { useEffect, useRef, useState } from 'react';
import type { Patch } from '../../core/model';
import { useStudio } from '../../core/react';
import type { AuditionReply, AuditionRequest } from './audition.worker';

/** So many sounds are kept, because whoever compares two of them goes back and forth. */
const KEPT = 12;

interface Heard {
  buffer: AudioBuffer;
  isStandIn: boolean;
}

/** A few notes of any sound, for the ears only: neither the song nor what plays it hears of them. */
export function useAudition() {
  const studio = useStudio();
  const [state, setState] = useState<'still' | 'coming' | 'playing'>('still');
  const [share, setShare] = useState(0);
  /** What there is to say about it, if anything. */
  const [words, setWords] = useState('');
  const context = useRef<AudioContext | null>(null);
  const heard = useRef(new Map<string, Heard>());
  const running = useRef<AbortController | null>(null);

  function stop(): void {
    running.current?.abort();
    running.current = null;
    setState('still');
  }
  /** For another thing on the stage, of which the words are not true. */
  function leave(): void {
    stop();
    setWords('');
  }

  async function play(sound: Patch, began?: () => void): Promise<void> {
    leave();
    // The song would cover what is to be judged.
    if (studio.status.state === 'playing') studio.dispatch({ type: 'playStop' });
    const { signal } = (running.current = new AbortController());
    setState('coming');
    setShare(0);
    try {
      const audio = (context.current ??= new AudioContext());
      // At once, while the press still counts as one, or the browser keeps it silent.
      const awake = audio.resume();
      const bpm = studio.view.project.tempo;
      const key = JSON.stringify([bpm, sound]);
      const known = heard.current;
      const it = known.get(key) ?? (await render(studio.practice!.module, sound, bpm, audio, signal, setShare));
      // The latest goes to the end, so that the first is the one nobody asked for the longest. A stand-in is not
      // kept, or its recording would never be asked for again.
      known.delete(key);
      if (!it.isStandIn) known.set(key, it);
      if (known.size > KEPT) known.delete(known.keys().next().value!);
      await awake;
      if (signal.aborted) return;

      const node = audio.createBufferSource();
      node.buffer = it.buffer;
      node.connect(audio.destination);
      node.onended = () => {
        node.disconnect();
        if (!signal.aborted) stop();
      };
      signal.addEventListener('abort', () => node.stop());
      node.start();
      setState('playing');
      if (it.isStandIn) setWords('This is a stand-in, because its recording could not be fetched. Check the connection, then press Audition again.');
      began?.();
    } catch (reason) {
      if (signal.aborted) return;
      console.warn('Audition failed', reason);
      stop();
      setWords('Roadie could not play this. Check the sound output of this device, then press Audition again.');
    }
  }

  useEffect(
    () => () => {
      running.current?.abort();
      void context.current?.close();
      context.current = null;
    },
    [],
  );
  return { state, share, words, play, stop, leave };
}

/** In a worker of its own, which ends with it: its memory never shrinks, and a download stops when nobody waits. */
function render(
  module: WebAssembly.Module,
  sound: Patch,
  bpm: number,
  audio: AudioContext,
  signal: AbortSignal,
  progress: (share: number) => void,
): Promise<Heard> {
  const worker = new Worker(new URL('./audition.worker.ts', import.meta.url), { type: 'module' });
  return new Promise<Heard>((resolve, reject) => {
    signal.addEventListener('abort', () => reject(signal.reason));
    worker.onerror = (event) => reject(new Error(event.message || 'The worker stopped.'));
    worker.onmessage = ({ data }: MessageEvent<AuditionReply>) => {
      if ('share' in data) return progress(data.share);
      if ('error' in data) return reject(new Error(data.error));
      const buffer = audio.createBuffer(2, data.sides[0].length, audio.sampleRate);
      data.sides.forEach((side, i) => buffer.copyToChannel(side, i));
      resolve({ buffer, isStandIn: data.isStandIn });
    };
    worker.postMessage({ module, sound, sampleRate: audio.sampleRate, bpm } satisfies AuditionRequest);
  }).finally(() => worker.terminate());
}
