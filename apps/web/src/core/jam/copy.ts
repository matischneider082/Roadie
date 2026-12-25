/**
 * This guest's copy of the song, kept up to date with small edits. The other side of
 * `crates/rh-jam/src/delta.rs`.
 *
 * A copy is never changed: every edit makes a new one that shares everything untouched with the old.
 * So `===` tells a component whether its part of the song needs redrawing, as it does in one's own song.
 */
import type { Edit } from './messages';

type Step = string | number;
type Container = unknown[] | Record<string, unknown>;

/** Throws when an edit leads to a place that is not there. */
export function applyEdits<T>(document: T, edits: readonly Edit[]): T {
  return edits.reduce(applyEdit, document as unknown) as T;
}

function applyEdit(document: unknown, edit: Edit): unknown {
  const { path } = edit;
  if (edit.op === 'splice') return changeAt(document, path, (list) => splice(list, edit.at, edit.remove, edit.insert));
  const last = path.at(-1);
  if (last === undefined) {
    if (edit.op === 'remove') throw new Error('The whole song cannot be removed');
    return edit.value;
  }
  const change = edit.op === 'set' ? put : without;
  return changeAt(document, path.slice(0, -1), (inside) => change(inside, last, edit.op === 'set' ? edit.value : undefined));
}

/** Replace what `path` leads to, and everything on the way there. */
function changeAt(value: unknown, path: readonly Step[], change: (value: unknown) => unknown): unknown {
  const [step, ...further] = path;
  if (step === undefined) return change(value);
  if (!Object.hasOwn(container(value), step)) throw new Error(`There is no ${step} to change`);
  return put(value, step, changeAt((value as Record<Step, unknown>)[step], further, change));
}

function put(value: unknown, step: Step, inner: unknown): Container {
  const into = container(value);
  if (!Array.isArray(into)) {
    if (typeof step !== 'string') throw new Error('This is not a list');
    return { ...into, [step]: inner };
  }
  if (typeof step !== 'number' || step >= into.length) throw new Error(`There is no item ${step}`);
  return into.with(step, inner);
}

function without(value: unknown, step: Step): Container {
  const from = container(value);
  if (Array.isArray(from) || !Object.hasOwn(from, step)) throw new Error(`There is no ${step} to remove`);
  return Object.fromEntries(Object.entries(from).filter(([key]) => key !== step));
}

function splice(value: unknown, at: number, remove: number, insert: readonly unknown[]): unknown[] {
  if (!Array.isArray(value) || at + remove > value.length) throw new Error('The list is not that long');
  return [...value.slice(0, at), ...insert, ...value.slice(at + remove)];
}

function container(value: unknown): Container {
  if (typeof value !== 'object' || value === null) throw new Error('There is nothing inside this');
  return value as Container;
}
