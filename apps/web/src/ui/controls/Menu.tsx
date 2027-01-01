import { Fragment, useEffect, useRef, useState, type KeyboardEvent } from 'react';
import { Button, type ButtonProps } from './Button';
import type { IconName } from './icons';
import { Popover, type Anchor } from './Popover';
import { Row } from './Row';

export interface MenuItem {
  label: string;
  onSelect: () => void;
  icon?: IconName;
  /** A second, smaller line. */
  detail?: string;
  /** Makes the item one of a choice; the one in use has a lamp. A deed leaves it out, also in a menu of choices. */
  checked?: boolean;
  /** Takes something away, so it stands apart from the others. */
  danger?: boolean;
  disabled?: boolean;
  /** The heading it stands under, together with its neighbours of the same group. */
  group?: string;
}

export interface MenuProps {
  label: string;
  items: readonly MenuItem[];
  anchor: Anchor;
  /** Side by side, for a list too long for the height of the screen. */
  columns?: 1 | 2;
  onClose: () => void;
}

/** The next entry after this one whose name starts with the letter, all the way round. */
const byLetter = (entries: readonly HTMLElement[], at: number, letter: string): number | undefined =>
  entries
    .map((_, i) => (at + 1 + i) % entries.length)
    .find((i) => entries[i]!.textContent!.trim().toLowerCase().startsWith(letter.toLowerCase()));

/** What takes something away stands below a line, and so does the first deed after a choice. */
const isApart = ({ danger, checked }: MenuItem, before: MenuItem | undefined): boolean =>
  Boolean(danger) || (checked === undefined && before?.checked !== undefined);

/** A list of actions next to what opened it. Render it only while it is open. */
export function Menu({ label, items, anchor, columns = 1, onClose }: MenuProps) {
  const list = useRef<HTMLDivElement>(null);
  // The panel has the focus by now, where no key is heard. It belongs to the entry in use, or to the first.
  useEffect(() => {
    const entry = (which: string) => list.current?.querySelector<HTMLButtonElement>(`button${which}:not(:disabled)`);
    const first = entry('[aria-checked="true"]') ?? entry('');
    first?.focus({ preventScroll: true });
    first?.scrollIntoView({ block: 'nearest' });
  }, []);

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const buttons = [...event.currentTarget.querySelectorAll<HTMLButtonElement>('button:not(:disabled)')];
    const at = buttons.indexOf(document.activeElement as HTMLButtonElement);
    const isLetter = event.key.length === 1 && event.key !== ' ' && !event.ctrlKey && !event.metaKey && !event.altKey;
    const to = isLetter
      ? byLetter(buttons, at, event.key)
      : {
          ArrowDown: (at + 1) % buttons.length,
          ArrowUp: (Math.max(at, 0) - 1 + buttons.length) % buttons.length,
          Home: 0,
          End: buttons.length - 1,
        }[event.key];
    // Even a letter that no name starts with: behind the menu it could begin a recording.
    if (to === undefined && !isLetter) return;
    event.preventDefault();
    event.stopPropagation();
    if (to !== undefined) buttons[to]?.focus();
  };

  return (
    <Popover anchor={anchor} onClose={onClose} label={label} role="menu" className={columns === 2 ? 'menu wide' : 'menu'}>
      <div ref={list} onKeyDown={onKeyDown} role="presentation">
        {items.map((item, i) => (
          <Fragment key={item.label}>
            {item.group !== undefined && item.group !== items[i - 1]?.group && <h3 className="menu-group">{item.group}</h3>}
            <Row
              role={item.checked === undefined ? 'menuitem' : 'menuitemradio'}
              icon={item.icon}
              detail={item.detail}
              current={item.checked}
              aria-checked={item.checked}
              disabled={item.disabled}
              data-apart={isApart(item, items[i - 1]) || undefined}
              onClick={() => {
                onClose();
                item.onSelect();
              }}
            >
              {item.label}
            </Row>
          </Fragment>
        ))}
      </div>
    </Popover>
  );
}

export interface MenuButtonProps extends Omit<ButtonProps, 'opens'> {
  /** Read aloud, for the menu, and for the button if that has no text. */
  label: string;
  items: readonly MenuItem[];
  columns?: 1 | 2;
}

/** A word that opens a menu. */
export function MenuButton({ label, items, columns, children, ...rest }: MenuButtonProps) {
  const button = useRef<HTMLButtonElement>(null);
  const [isOpen, setOpen] = useState(false);
  return (
    <>
      <Button
        {...rest}
        ref={button}
        opens={children !== undefined}
        aria-haspopup="menu"
        aria-expanded={isOpen}
        aria-label={children === undefined ? label : undefined}
        className={`${children === undefined ? 'icon-button ' : ''}${rest.className ?? ''}`}
        onClick={() => setOpen(!isOpen)}
      >
        {children}
      </Button>
      {isOpen && <Menu label={label} items={items} columns={columns} anchor={button} onClose={() => setOpen(false)} />}
    </>
  );
}
