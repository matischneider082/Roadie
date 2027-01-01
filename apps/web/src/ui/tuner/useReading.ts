import { useState } from 'react';
import { useFrame, useStudio } from '../../core/react';
import type { Studio } from '../../core/studio';
import type { TunerReading } from '../../core/tuner';
import { heldString, unlessSure } from './words';

/** What the tuner hears now. Nothing by guitar until it is known how the guitar talks. */
export const readingOf = ({ tuner, status }: Pick<Studio, 'tuner' | 'status'>): TunerReading =>
  tuner.state.source === 'guitar' ? unlessSure(tuner.reading, status.modeKnown, heldString(tuner.state.config.choice)) : tuner.reading;

/** A slowly changing part of what the tuner hears, such as the note. Redraws when it changes. */
export function useReading<T extends string | number | boolean>(select: (reading: TunerReading) => T): T {
  const studio = useStudio();
  const [value, setValue] = useState(() => select(readingOf(studio)));
  useFrame(() => setValue(select(readingOf(studio))));
  return value;
}
