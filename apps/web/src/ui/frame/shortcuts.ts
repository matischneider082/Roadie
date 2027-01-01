import { useEffect } from 'react';
import { useStudio } from '../../core/react';
import { PREVIEW_TOUCH } from '../../core/session';
import type { Studio } from '../../core/studio';
import { isKeyboardUser } from '../controls';
import { getSelection, type ViewName } from '../selection';
import { goAsk, goBack, isCovered, isField, keysOctave, pressRecord, redo, sheet, showView, singleKeys, switchTrack, toggleKeys, toggleTuner, typing, undo } from './state';

/** For the list in `HelpSheet`, which calls them as they are called on the computer in use. */
export const SHORTCUTS: readonly [keys: string, does: string][] = [
  ['Space', 'Play or stop'],
  ['R', 'Record'],
  ['Shift + R', 'Capture what you just played'],
  ['Enter or ,', 'Back to the start'],
  ['C', 'Cycle on or off'],
  ['K', 'Click on or off'],
  ['Ctrl + Z', 'Undo'],
  ['Ctrl + Shift + Z', 'Redo'],
  ['0', 'Create'],
  ['1, 2, 3', 'Play, Arrange, Mix'],
  ['1 to 6', 'Footswitches, while the pedalboard is open'],
  ['T', 'Tuner on or off'],
  ['S', 'Ask Roadie'],
  ['Up, Down', 'Previous or next track'],
  ['M, Shift + M', 'Mix: Mute or Solo for the chosen track'],
  ['N', 'Letters play notes, on or off'],
  ['?', 'This list'],
  ['Ctrl + S', 'Save a copy as a file'],
  // In Create; see CreateView.tsx.
  ['Ctrl + Enter', 'Create: write the song'],
  // In Arrange; see ArrangeView.tsx.
  ['Left, Right', 'Arrange: select a block, and then move it. Alt + Up or Down takes it to another track'],
  ['Shift + arrows', 'Arrange: select the next block as well'],
  ['Ctrl + A', 'Arrange: select all blocks'],
  ['Ctrl + C, Ctrl + X', 'Arrange: copy or cut what is selected'],
  ['Ctrl + V', 'Arrange: paste at the bar the playhead is in'],
  ['Ctrl + D', 'Arrange: duplicate what is selected'],
  ['M', 'Arrange: name a new section'],
  ['Delete', 'Arrange: delete the selected blocks'],
  ['Enter', 'Arrange: open the notes of the selected block'],
  ['Escape', 'Arrange: let go of what is selected'],
];

/** A letter, a digit or a sign, alone or with Shift. */
const SINGLE = /^(Shift \+ )?\S$/;

/** What keys of the list are called on this computer, without those that are switched off. Null when none is left. */
export function keysHere(keys: string, isMac: boolean, withSingle: boolean): string | null {
  const names = keys.split(/, | or | to /);
  const left = withSingle ? names : names.filter((name) => !SINGLE.test(name));
  if (left.length === 0) return null;
  const here = left.length === names.length ? keys : left.join(', ');
  if (!isMac) return here;
  return here
    .replaceAll('Ctrl + Shift + ', '⇧⌘')
    .replaceAll('Ctrl + ', '⌘')
    .replace(/Shift \+ (\S)(?!\S)/g, '⇧$1')
    .replaceAll('Shift + ', '⇧ ')
    .replaceAll('Enter', 'Return');
}

/** The two rows of letters as piano keys, by place on the keyboard, whatever its language. */
const PIANO_KEYS: Record<string, number> = {
  KeyA: 0, KeyW: 1, KeyS: 2, KeyE: 3, KeyD: 4, KeyF: 5, KeyT: 6, KeyG: 7, KeyY: 8, KeyH: 9, KeyU: 10, KeyJ: 11,
  KeyK: 12, KeyO: 13, KeyL: 14, KeyP: 15, Semicolon: 16,
};
export const TYPING_HINT = 'A S D F G H J K are the white keys, W E T Y U the black ones. Z and X change octave.';

/**
 * Fingers count up from 1 and never get this far. It must stay below `PREVIEW_TOUCH`: what lies above is
 * heard, but never recorded or captured.
 */
export const TYPED_ID = PREVIEW_TOUCH - 0x1000;
const TYPED_VELOCITY = 92;

/**
 * Whether a control that was reached with the Tab key answers to this key itself: a button and a heading that folds to
 * Enter and Space, a link to Enter. The song gets neither then.
 */
export const answersItself = (key: string): boolean =>
  (key === 'Enter' || key === ' ') &&
  isKeyboardUser() &&
  Boolean(document.activeElement?.matches(key === 'Enter' ? 'button, summary, a[href]' : 'button, summary'));

type Pressed = Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'metaKey' | 'altKey' | 'shiftKey'>;

/** What a key does, or null when it means nothing here. The pedalboard and the search for a song take some of them first. */
export function commandFor(event: Pressed): ((studio: Studio, byKey?: boolean) => void) | null {
  const key = event.key.length === 1 ? event.key.toLowerCase() : event.key;
  const view = (name: ViewName) => (studio: Studio) => showView(studio, name);
  if (event.altKey) return null;
  if (event.ctrlKey || event.metaKey) {
    if (key === 'z') return event.shiftKey ? redo : undo;
    if (key === 'y') return redo;
    if (key === 's') return (s) => (s.jam ? undefined : s.saveFile());
    return null;
  }
  if (key.length === 1 && key !== ' ') {
    if (singleKeys.get() === 'off') return null;
    // Beside the letters that play notes a finger slips. What leads out of it goes on working, and what needs Shift.
    if (typing.get() && !['n', '?'].includes(key) && !(key === 'r' && event.shiftKey)) return null;
  }
  switch (key) {
    case ' ':
      return (s) => s.dispatch({ type: 'playStop' });
    case 'r':
      if (event.shiftKey) return (s) => (s.jam ? undefined : s.dispatch({ type: 'capture' }));
      return pressRecord;
    case 'Enter':
    case ',':
      return (s) => s.dispatch({ type: 'rewind' });
    case 'c':
      return (s) => {
        const { cycle } = s.view.project;
        s.dispatch({ type: 'setCycle', cycle: { ...cycle, on: !cycle.on } });
      };
    case 'k':
      return (s) => {
        const { metronome } = s.view.project;
        s.dispatch({ type: 'setMetronome', metronome: { ...metronome, on: !metronome.on } });
      };
    case 't':
      return toggleTuner;
    case 's':
      return goAsk;
    case 'Escape':
      return goBack;
    case 'n':
      return () => typing.set(!typing.get());
    case '0':
      return (s) => (s.jam ? undefined : showView(s, 'create'));
    case '1':
      return view('play');
    case '2':
      return view('arrange');
    case '3':
      return view('mix');
    case 'm':
      // Elsewhere the strips are out of sight, and behind an open menu nobody means them.
      if (getSelection().view !== 'mix' || isCovered()) return null;
      return (s) => switchTrack(s, event.shiftKey ? 'solo' : 'mute');
    case '?':
      return document.querySelector('.popover') ? null : toggleKeys;
    case 'ArrowUp':
    case 'ArrowDown':
      // Nobody means the tracks behind an open menu.
      if (isCovered()) return null;
      return (s) => s.dispatch({ type: 'armNeighbour', offset: key === 'ArrowUp' ? -1 : 1 });
    default:
      return null;
  }
}

/** A guest's small window has neither the views nor the tuner, which would silence the instrument unseen. */
const NEEDS_ROOM = /^[0-3mt]$/i;

/** Keyboard commands, as in Logic. Never while typing in a field. */
export function useShortcuts(playingSong = false, inPocket = false): void {
  const studio = useStudio();
  useEffect(() => {
    /** Key codes that are down, with the note each started. */
    const held = new Map<string, number>();

    const playNote = (event: KeyboardEvent): boolean => {
      if (!typing.get() || event.ctrlKey || event.metaKey || event.altKey || event.shiftKey) return false;
      if (event.code === 'KeyZ' || event.code === 'KeyX') {
        if (!event.repeat) keysOctave.set(Math.min(6, Math.max(1, keysOctave.get() + (event.code === 'KeyX' ? 1 : -1))));
        return true;
      }
      const offset = PIANO_KEYS[event.code];
      if (offset === undefined) return false;
      if (!held.has(event.code)) {
        const id = TYPED_ID + offset;
        held.set(event.code, id);
        studio.touchOn(id, (keysOctave.get() + 1) * 12 + offset, TYPED_VELOCITY);
      }
      return true;
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.defaultPrevented || isField(event.target)) return;
      if ((!playingSong || document.querySelector('[data-song-typing]')) && playNote(event)) return event.preventDefault();
      if (playingSong || (inPocket && NEEDS_ROOM.test(event.key))) return;
      if (answersItself(event.key)) return;
      const run = commandFor(event);
      if (!run) return;
      event.preventDefault();
      if (!event.repeat || event.key.startsWith('Arrow') || event.key.toLowerCase() === 'z') run(studio, true);
    };
    const release = (code: string) => {
      const id = held.get(code);
      if (id === undefined) return;
      held.delete(code);
      studio.touchOff(id);
    };
    const onKeyUp = (event: KeyboardEvent) => {
      release(event.code);
      // Buttons are pressed when Space comes up. After a click with the mouse it already meant play or stop.
      if (event.key === ' ' && !isField(event.target) && !sheet.get() && !playingSong && !answersItself(' ')) event.preventDefault();
    };
    const releaseAll = () => [...held.keys()].forEach(release);

    window.addEventListener('keydown', onKeyDown);
    window.addEventListener('keyup', onKeyUp);
    window.addEventListener('blur', releaseAll);
    return () => {
      releaseAll();
      window.removeEventListener('keydown', onKeyDown);
      window.removeEventListener('keyup', onKeyUp);
      window.removeEventListener('blur', releaseAll);
    };
  }, [studio, playingSong, inPocket]);
}
