import { useState } from 'react';
import { useFrame, useStudio } from '../../core/react';
import type { EngineStatus } from '../../core/model';
import { Loudness } from './meter';

/** A slowly changing part of the engine status, such as the transport state. Redraws when it changes. */
export function useStatus<T extends string | number | boolean>(select: (status: EngineStatus) => T): T {
  const studio = useStudio();
  const [value, setValue] = useState(() => select(studio.status));
  useFrame((status) => setValue(select(status)));
  return value;
}

/** Whether the song is too loud, until so many milliseconds after the last of it. */
export function useTooLoud(stays?: number): boolean {
  const [loudness] = useState(() => new Loudness(stays));
  const [isTooLoud, setTooLoud] = useState(false);
  useFrame((status, _, now) => setTooLoud(loudness.update(status.masterPeak, now)));
  return isTooLoud;
}
