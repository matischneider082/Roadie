import { isKeyboardUser } from '../controls';

/** For what stands around a `MenuButton`: a menu takes the focus as a whole, but its arrow keys begin at a row. */
export function toChosenRow(): void {
  if (!isKeyboardUser()) return;
  requestAnimationFrame(() => document.querySelector<HTMLElement>('[role=menu] [aria-checked=true]')?.focus());
}
