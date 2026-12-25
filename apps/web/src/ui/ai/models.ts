import type { ModelInfo } from '../../core/ai';

export interface Choice {
  id: string;
  /** What to know about it, or its full name. */
  word: string;
}

/** Words that come in the middle of a sentence, put on a line of their own. */
export const capitalized = (text: string): string => text.charAt(0).toUpperCase() + text.slice(1);

/**
 * What to offer for what is typed: recommended ones first, each model once, and the typed text itself when no
 * model is called that.
 */
export function listModels(
  recommended: readonly (readonly [id: string, word: string])[],
  found: readonly ModelInfo[],
  typed: string,
): { choices: Choice[]; own: string } {
  const all = new Map<string, string>(recommended);
  for (const { id, name } of found) if (!all.has(id)) all.set(id, name === id ? '' : name);
  const wanted = typed.trim();
  const words = wanted.toLowerCase().split(/\s+/);
  const choices = [...all]
    .filter(([id, word]) => words.every((part) => `${id} ${word}`.toLowerCase().includes(part)))
    .map(([id, word]) => ({ id, word: capitalized(word) }));
  return { choices, own: all.has(wanted) ? '' : wanted };
}
