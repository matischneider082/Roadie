import { useEffect, useRef, useState, type ReactNode } from 'react';
import { Button } from '../controls';

/** What few people need, one tap away. */
export function Fold({ label, startsOpen = false, children }: { label: string; startsOpen?: boolean; children: ReactNode }) {
  const [open, setOpen] = useState(startsOpen);
  const section = useRef<HTMLElement>(null);
  const wasTapped = useRef(false);
  // It is low on the page, so what opens would lie below the edge.
  useEffect(() => {
    if (open && wasTapped.current) section.current!.scrollIntoView({ block: 'nearest' });
  }, [open]);
  return (
    <section ref={section} className="ask-fold">
      <Button
        edge="start"
        opens
        aria-expanded={open}
        onClick={() => {
          wasTapped.current = true;
          setOpen(!open);
        }}
      >
        {label}
      </Button>
      <div hidden={!open}>{children}</div>
    </section>
  );
}
