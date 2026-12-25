/** A small warm light that means "on", and nothing else. Dark it is a thin ring. */
export function Lamp({ on }: { on: boolean }) {
  return <i className="lamp" data-lit={on || undefined} aria-hidden="true" />;
}
