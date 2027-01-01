import { useEffect, useRef, type RefObject } from 'react';
import { useStudio } from '../../core/react';
import type { Patch } from '../../core/model';
import { Button, Popover } from '../controls';

interface NamingProps {
  sound: Pick<Patch, 'id' | 'name'>;
  anchor: RefObject<HTMLElement | null>;
  onClose: () => void;
}

/** The name of a sound in My sounds. Like everywhere else a tap beside it keeps what was typed, and Escape does not. */
export function Naming({ sound, anchor, onClose }: NamingProps) {
  const studio = useStudio();
  const field = useRef<HTMLInputElement>(null);
  const isDropped = useRef(false);
  useEffect(() => {
    // The popover takes the focus when it opens; this comes after.
    const timer = setTimeout(() => field.current?.select());
    // Before the popover, which only closes.
    const onKeyDown = ({ key }: KeyboardEvent) => (isDropped.current ||= key === 'Escape');
    window.addEventListener('keydown', onKeyDown, { capture: true });
    return () => {
      clearTimeout(timer);
      window.removeEventListener('keydown', onKeyDown, { capture: true });
    };
  }, []);
  const take = () => {
    const name = field.current!.value.trim();
    if (!isDropped.current && name && name !== sound.name) studio.dispatch({ type: 'renameSound', id: sound.id, name });
    onClose();
  };
  return (
    <Popover anchor={anchor} label="Name of the sound" className="naming" onClose={take}>
      <label>
        Name
        <input
          ref={field}
          className="text-field"
          defaultValue={sound.name}
          maxLength={40}
          autoComplete="off"
          spellCheck={false}
          enterKeyHint="done"
          onKeyDown={(event) => event.key === 'Enter' && take()}
        />
      </label>
      <div>
        <Button variant="second" onClick={onClose}>
          Cancel
        </Button>
        <Button variant="answer" onClick={take}>
          Done
        </Button>
      </div>
    </Popover>
  );
}
