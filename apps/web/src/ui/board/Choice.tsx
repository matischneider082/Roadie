import { createContext, use } from 'react';
import { MenuButton, type MenuItem } from '../controls';
import { kindOf, type Kind } from './kinds';

/** For a guest at the board of somebody else, who reads what stands there and changes nothing. */
export const BoardIsFixed = createContext(false);

interface ChoiceProps<T> {
  /** The name of the place, over what stands there. */
  name: string;
  /** Read aloud, for the menu. */
  label?: string;
  kinds: readonly Kind<T>[];
  kind: T;
  onChoose: (kind: T) => void;
  /** Written instead of the name of the kind. */
  shown?: string;
  /** It can be exchanged, but nothing is heard of it. */
  isIdle?: boolean;
}

/** What stands in a place of the board: a word that opens everything that could. */
export function Choice<T extends string>({ name, label = `Kind of ${name.toLowerCase()}`, kinds, kind, onChoose, shown, isIdle }: ChoiceProps<T>) {
  const disabled = use(BoardIsFixed);
  return (
    <MenuButton
      className="board-unit-kind"
      label={label}
      columns={columnsFor(kinds)}
      items={asItems(kinds, onChoose, kind)}
      disabled={disabled}
      data-idle={isIdle || undefined}
    >
      <small>{name}</small>
      <b>{shown ?? kindOf(kinds, kind).name}</b>
    </MenuButton>
  );
}

export const columnsFor = (kinds: readonly unknown[]): 1 | 2 => (kinds.length > 6 ? 2 : 1);

export const asItems = <T extends string>(kinds: readonly Kind<T>[], onChoose: (kind: T) => void, chosen?: T): MenuItem[] =>
  kinds.map(({ value, name, about, group }) => ({
    label: name,
    detail: about,
    group,
    checked: chosen === undefined ? undefined : value === chosen,
    onSelect: () => value !== chosen && onChoose(value),
  }));
