import { useMemo } from 'react';
import { useStudio } from '../../core/react';
import { chosen, tell, wishOf } from './choices';
import { description } from './state';

/** The same wish in both forms: the words, what they mean, what was chosen over them, and what comes of it all. */
export function useWish() {
  const studio = useStudio();
  const words = description.use();
  const choices = chosen.use();
  const told = useMemo(() => tell(studio, words), [studio, words]);
  return { choices, told, words, wish: told && wishOf(told, choices) };
}
