/** The order in which the sounds of the factory lie on their shelves. Draws nothing. */
import type { Category, Patch } from './model';

/** The kinds in the order of their shelves. */
export const KINDS: readonly Category[] = ['keys', 'organ', 'guitar', 'bass', 'pads', 'leads', 'drums'];

/**
 * Where the arrows beside a sound lead, as an id: round some of them while these lie open, or along the shelves, from the end
 * of a kind to the next kind. The drums are gone round by themselves, as their patterns would end up on a piano. Beside a
 * sound that lies on no shelf are the first and the last of its kind.
 */
export function soundBeside(
  { id, category }: Pick<Patch, 'id' | 'category'>,
  step: 1 | -1,
  round: readonly string[] | null,
  sounds: readonly Patch[],
): string {
  if (round?.includes(id)) return round[(round.indexOf(id) + step + round.length) % round.length]!;
  const ofKind = (kind: Category) => sounds.filter((sound) => sound.category === kind);
  const row = category === 'drums' ? ofKind('drums') : KINDS.filter((kind) => kind !== 'drums').flatMap(ofKind);
  const at = row.findIndex((sound) => sound.id === id);
  if (at < 0) return (ofKind(category).at(step > 0 ? 0 : -1) ?? row[0]!).id;
  return row[(at + step + row.length) % row.length]!.id;
}
