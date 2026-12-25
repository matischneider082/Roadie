import { useEffect, useRef, useState } from 'react';
import { useStudio } from '../../core/react';
import { Icon } from '../controls';

/** Where the sounds come from. Naming who recorded the instruments is a condition of using some of them. */
export function AboutSounds() {
  const { instruments } = useStudio().catalog;
  const [open, setOpen] = useState(false);
  const section = useRef<HTMLElement>(null);
  // It is the last thing in the sheet, so what opens would lie below the edge.
  useEffect(() => {
    if (open) section.current!.scrollIntoView({ block: 'start' });
  }, [open]);
  return (
    <section ref={section} className="about-sounds">
      <button type="button" aria-expanded={open} onClick={() => setOpen(!open)}>
        <h3>About the sounds</h3>
        <Icon name="chevron" size={18} />
      </button>
      {open && (
        <>
          <p className="hint">
            {instruments.length === 0
              ? 'Every sound is made by the app itself while you play. No recordings are used.'
              : 'Most sounds are made by the app itself while you play. These use recordings of real instruments, with thanks to the people who made them and share them.'}
          </p>
          <dl className="credits">
            {instruments.map(({ id, name, credit }) => (
              <div key={id}>
                <dt>{name}</dt>
                <dd>{credit}</dd>
              </div>
            ))}
            <div>
              <dt>Lettering</dt>
              <dd>Barlow by The Barlow Project Authors, SIL Open Font License 1.1</dd>
            </div>
          </dl>
        </>
      )}
    </section>
  );
}
