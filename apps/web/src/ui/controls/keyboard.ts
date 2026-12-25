/**
 * Whether the control in focus was reached with the Tab key. After a tap or click a control keeps
 * the focus too, but then the arrows still mean the previous or next track, and Enter means rewind.
 * `:focus-visible` cannot tell: Chrome turns it on at the first key after a click. The focus ring
 * follows this too, through `data-keyboard` on the root element.
 */
const root = globalThis.document?.documentElement;

root?.addEventListener('pointerdown', () => root.toggleAttribute('data-keyboard', false), { capture: true });
root?.addEventListener('keydown', (event) => event.key === 'Tab' && root.toggleAttribute('data-keyboard', true), {
  capture: true,
});

export const isKeyboardUser = (): boolean => root.hasAttribute('data-keyboard');
