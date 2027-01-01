import { useEffect, useRef, useState, type KeyboardEvent, type RefObject } from 'react';
import { Button } from '../controls';
import { askFocus } from '../frame/state';
import type { Store } from '../store';
import { isTypingElsewhere } from './focus';

/** From here on it says how many letters are left. */
const NEARLY = 40;
/** What a touchscreen's keyboard takes at least; the bars of a browser take less. */
const KEYBOARD = 120;

const isCovered = () => Boolean(visualViewport) && innerHeight - visualViewport!.height * visualViewport!.scale > KEYBOARD;

interface WishFieldProps {
  /** What is being typed. It stays while the panel is closed. */
  draft: Store<string>;
  /** As many letters fit. */
  most: number;
  label: string;
  placeholder: string;
  /** The word on the button. */
  verb: string;
  /** Room for several lines. */
  isTall?: boolean;
  isWaiting?: boolean;
  onSend: (words: string) => void;
  /** Gets the keys when the field lets go of them. */
  rest: RefObject<HTMLElement | null>;
}

/**
 * The field at the foot of the panel. Enter sends, and whoever types goes on typing: the studio would take the next
 * letters for its keys, and R records. The first Escape after that gives the keys back, the next one leaves. After a
 * finger, or with the keyboard of a touchscreen over the page, it lets go by itself, because the answer needs the room.
 *
 * A plain field, so that Windows can write down what is said.
 */
export function WishField({ draft, most, label, placeholder, verb, isTall, isWaiting, onSend, rest }: WishFieldProps) {
  const text = draft.use();
  const wanted = askFocus.use();
  const [isCut, setCut] = useState(false);
  const field = useRef<HTMLInputElement & HTMLTextAreaElement>(null);
  const byFinger = useRef(false);
  const hasSent = useRef(false);
  const canSend = !isWaiting && text.trim() !== '';
  useEffect(() => {
    if (!wanted) return;
    askFocus.set(false);
    if (isTypingElsewhere()) return;
    const { current } = field;
    current!.focus();
    current!.setSelectionRange(current!.value.length, current!.value.length);
  }, [wanted]);

  const send = () => {
    if (!canSend) return;
    onSend(text.trim());
    draft.set('');
    setCut(false);
    hasSent.current = true;
    if (byFinger.current || isCovered()) field.current!.blur();
    else field.current!.focus();
    byFinger.current = false;
  };
  const onKeyDown = (event: KeyboardEvent) => {
    byFinger.current = false;
    if (event.key === 'Escape' && hasSent.current && rest.current) {
      event.preventDefault();
      hasSent.current = false;
      rest.current.focus();
    }
    if (event.key !== 'Enter' || event.shiftKey || event.nativeEvent.isComposing) return;
    event.preventDefault();
    send();
  };
  const left = most - text.length;
  const hint = isCut
    ? `Only the first ${most} letters fit. The rest was left out.`
    : left <= NEARLY && `${left} ${left === 1 ? 'letter' : 'letters'} left`;
  const Field = isTall ? 'textarea' : 'input';
  return (
    <form
      className="wish"
      onSubmit={(event) => {
        event.preventDefault();
        send();
      }}
    >
      {hint && (
        <p className="hint" role="status">
          {hint}
        </p>
      )}
      <Field
        ref={field}
        className="text-field"
        value={text}
        aria-label={label}
        placeholder={placeholder}
        enterKeyHint="send"
        autoComplete="off"
        onKeyDown={onKeyDown}
        onChange={(event) => {
          const typed = event.currentTarget.value;
          setCut(typed.length > most);
          // Not half of a letter that takes two places.
          draft.set(typed.slice(0, most).replace(/[\ud800-\udbff]$/, ''));
        }}
      />
      <Button type="submit" variant="answer" disabled={!canSend} onPointerDown={(event) => (byFinger.current = event.pointerType !== 'mouse')}>
        {verb}
      </Button>
    </form>
  );
}
