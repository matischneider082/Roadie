/** Two fingers or a touchpad have made the page larger. Then they move it, and lead back, wherever they are. */
export const isLarger = (): boolean => (globalThis.visualViewport?.scale ?? 1) > 1.01;

// App.css says what fingers may do then.
globalThis.visualViewport?.addEventListener('resize', () => {
  document.documentElement.toggleAttribute('data-larger', isLarger());
});
