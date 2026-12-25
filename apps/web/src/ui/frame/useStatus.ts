import { useState } from 'react';
import { useFrame, useStudio } from '../../core/react';
import type { EngineStatus } from '../../core/model';

/** A slowly changing part of the engine status, such as the transport state. Redraws when it changes. */
export function useStatus<T extends string | number | boolean>(select: (status: EngineStatus) => T): T {
  const studio = useStudio();
  const [value, setValue] = useState(() => select(studio.status));
  useFrame((status) => setValue(select(status)));
  return value;
}
