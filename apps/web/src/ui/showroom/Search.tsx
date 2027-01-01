import { useEffect, useId, useMemo, useRef, useState, type KeyboardEvent } from 'react';
import { Button, Field, IconButton } from '../controls';
import { boardName, kindName, searchCatalog, type CatalogHit } from './catalog';
import { keyOf } from './models';

interface SearchProps {
  /** The player's own profiles, which are searched too. */
  profiles: readonly CatalogHit[];
  onPick: (hit: CatalogHit) => void;
}

/** The kind, and the name that may be the one that was typed. */
function whatItIs(hit: CatalogHit): string {
  const onBoard = boardName(hit);
  return kindName(hit) + (onBoard ? `. On the pedalboard: ${onBoard}` : '');
}

/** Everything in the room by name, kind or any word on its card. The cursor stays in the field, as in "Which song?". */
export function Search({ profiles, onPick }: SearchProps) {
  const id = useId();
  const [typed, setTyped] = useState('');
  const [isOpen, setIsOpen] = useState(false);
  const [marked, setMarked] = useState(0);
  const root = useRef<HTMLDivElement>(null);
  const field = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const query = typed.trim();
  const hits = useMemo(() => (query ? searchCatalog({ query }, profiles) : []), [query, profiles]);
  const isShown = isOpen && query !== '';

  useEffect(() => {
    const { current: box } = list;
    const row = box?.querySelector<HTMLElement>('[aria-selected=true]');
    // Not `scrollIntoView`, which would move the whole room as well.
    if (box && row) box.scrollTop = Math.min(row.offsetTop, Math.max(box.scrollTop, row.offsetTop + row.offsetHeight - box.clientHeight));
  }, [marked, isShown]);

  useEffect(() => {
    if (!isShown) return;
    const onDown = (event: PointerEvent) => !root.current!.contains(event.target as Node) && setIsOpen(false);
    document.addEventListener('pointerdown', onDown);
    return () => document.removeEventListener('pointerdown', onDown);
  }, [isShown]);

  function type(text: string): void {
    setTyped(text);
    setMarked(0);
    setIsOpen(true);
    list.current!.scrollTop = 0;
  }
  function empty(): void {
    type('');
    field.current!.focus();
  }
  function pick(hit: CatalogHit | undefined): void {
    if (!hit) return;
    type('');
    setIsOpen(false);
    onPick(hit);
  }
  function keys(event: KeyboardEvent): void {
    if (event.nativeEvent.isComposing) return;
    if (event.key === 'Escape' && typed) empty();
    else if (event.key === 'Enter') pick(hits[marked]);
    else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      setIsOpen(true);
      if (isShown) setMarked(Math.max(0, Math.min(hits.length - 1, marked + (event.key === 'ArrowDown' ? 1 : -1))));
    } else return;
    event.preventDefault();
    event.stopPropagation();
  }

  return (
    <div
      ref={root}
      className="showroom-search"
      role="search"
      data-open={isShown || undefined}
      // "Done" on the keyboard of a phone leaves the field for nothing else, and only then the list has its room.
      onBlur={({ relatedTarget }) => relatedTarget && !root.current!.contains(relatedTarget) && setIsOpen(false)}
    >
      <Field
        ref={field}
        icon="search"
        value={typed}
        placeholder="Search all gear"
        aria-label="Search all gear"
        role="combobox"
        aria-expanded={isShown && hits.length > 0}
        aria-controls={`${id}-hits`}
        aria-autocomplete="list"
        aria-activedescendant={isShown && hits.length ? `${id}-${marked}` : undefined}
        spellCheck={false}
        enterKeyHint="search"
        maxLength={80}
        onChange={(event) => type(event.currentTarget.value)}
        onFocus={() => setIsOpen(true)}
        onKeyDown={keys}
      >
        {typed && <IconButton icon="close" label="Clear" onClick={empty} />}
      </Field>
      <div className="showroom-results">
        <p role="status">{isShown && (hits.length ? `${hits.length} found` : `Nothing found for “${query}”.`)}</p>
        {isShown && !hits.length && (
          <Button edge="start" onClick={empty}>
            Clear the search
          </Button>
        )}
        <div
          ref={list}
          id={`${id}-hits`}
          className="showroom-hits scrolls"
          role="listbox"
          aria-label="Found"
          // The cursor stays in the field, and with it the keyboard of the screen.
          onMouseDown={(event) => event.preventDefault()}
        >
          {isShown &&
            hits.map((hit, i) => (
              <div key={keyOf(hit)} id={`${id}-${i}`} role="option" aria-selected={i === marked} onClick={() => pick(hit)}>
                <b>{hit.name}</b> <small>{whatItIs(hit)}</small>
              </div>
            ))}
        </div>
      </div>
    </div>
  );
}
