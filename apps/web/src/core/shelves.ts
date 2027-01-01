/** The order in which the sounds of the factory lie on their shelves. Draws nothing. */
import type { Category, Patch } from './model';

/** The kinds in the order of their shelves. */
export const KINDS: readonly Category[] = ['keys', 'organ', 'guitar', 'bass', 'pads', 'leads', 'drums'];

/**
 * Where the arrows beside a sound lead: from the end of a kind to the next kind. The drums are gone round by themselves, as
 * their patterns would end up on a piano. Beside a sound that lies on no shelf are the first and the last of its kind.
 */
export function soundBeside({ id, category }: Pick<Patch, 'id' | 'category'>, step: 1 | -1, sounds: readonly Patch[]): Patch {
  const ofKind = (kind: Category) => sounds.filter((sound) => sound.category === kind);
  const row = category === 'drums' ? ofKind('drums') : KINDS.filter((kind) => kind !== 'drums').flatMap(ofKind);
  const at = row.findIndex((sound) => sound.id === id);
  if (at < 0) return ofKind(category).at(step > 0 ? 0 : -1) ?? row[0]!;
  return row[(at + step + row.length) % row.length]!;
}

/** The sounds that the two arrows beside one lead to, for what is to be fetched ahead. What the player kept is gone round. */
export function neighbours(sound: Patch, mySounds: readonly Patch[], sounds: readonly Patch[]): Patch[] {
  const at = mySounds.findIndex(({ id }) => id === sound.id);
  if (at < 0) return [soundBeside(sound, 1, sounds), soundBeside(sound, -1, sounds)];
  return [mySounds[(at + 1) % mySounds.length]!, mySounds.at(at - 1)!];
}
