/** The two small panels of sections: naming a new one, and what can be changed about one that is there. */
import { useEffect, useState, type FormEvent } from 'react';
import type { SectionSpan } from '../../core/model';
import { useStudio, useView } from '../../core/react';
import { Button, Field, Popover, Row, Stepper, useDraft, type Anchor } from '../controls';
import { barAt, findSection, startOfBar } from './commands';

/** A tap on one of these is quicker than typing. */
const NAMES = ['Intro', 'Verse', 'Chorus', 'Bridge', 'Break', 'Ending'];
/** As long as the core keeps. */
const MAX_NAME = 80;

interface PanelProps {
  anchor: Anchor;
  onClose: () => void;
}

/** `bar` stays what it was when this opened, even while the song plays on. */
export function NewSection({ bar, anchor, onClose, onAdded }: PanelProps & { bar: number; onAdded: (section: SectionSpan) => void }) {
  const studio = useStudio();
  const [own, setOwn] = useState('');
  const at = startOfBar(bar, useView((view) => view.project.timeSig));
  /** The one that goes on here, and could end. */
  const around = useView((view) => view.sections.find(({ start, end, name }) => name !== '' && start < at && at < end)?.name);
  const add = (name: string) => {
    studio.dispatch({ type: 'addSection', at, name });
    onClose();
    const added = studio.view.sections.find(({ start }) => start === at);
    if (added?.name) onAdded(added);
  };
  const onSubmit = (event: FormEvent) => {
    event.preventDefault();
    if (own.trim()) add(own);
  };
  return (
    <Popover anchor={anchor} label={`New section at bar ${bar}`} onClose={onClose} className="section-panel">
      <h3>New section at bar {bar}</h3>
      <Names onChoose={add} />
      <form className="section-own" onSubmit={onSubmit}>
        <Field label="Own name" value={own} maxLength={MAX_NAME} enterKeyHint="done" onChange={(event) => setOwn(event.currentTarget.value)} />
        <Button type="submit" disabled={!own.trim()}>
          Add
        </Button>
      </form>
      {around !== undefined && (
        <Row className="section-deed" detail={`${around} stops before bar ${bar}`} onClick={() => add('')}>
          Section ends here
        </Row>
      )}
    </Popover>
  );
}

export function RenameSection({ section, anchor, onClose }: PanelProps & { section: number }) {
  const studio = useStudio();
  const span = useView((view) => findSection(view, section));
  const sig = useView((view) => view.project.timeSig);
  // How far it can go: it stays a bar away from the marks on both sides. The core sees to that, this dims the buttons.
  const { before, after } = useView(({ sections }) => {
    const at = sections.findIndex(({ id }) => id === section);
    return { before: sections[at - 1]?.start, after: at < 0 ? undefined : sections[at + 1]?.start };
  });
  // Whatever is changed next is a step of its own.
  useEffect(() => () => studio.dispatch({ type: 'endGesture' }), [studio]);
  const rename = (name: string) => {
    if (name.trim()) studio.dispatch({ type: 'renameSection', section, name });
  };
  const draft = useDraft(span?.name ?? '', rename);
  // Undo can take it away.
  const isGone = span === null;
  useEffect(() => {
    if (isGone) onClose();
  }, [isGone, onClose]);
  if (!span) return null;
  return (
    <Popover anchor={anchor} label={`Rename ${span.name}`} onClose={onClose} className="section-panel">
      <h3>Rename section</h3>
      <Names current={span.name} onChoose={rename} />
      <div className="section-own">
        <Field label="Own name" maxLength={MAX_NAME} enterKeyHint="done" {...draft} />
      </div>
      <div className="section-start">
        <span>Starts at bar</span>
        <Stepper
          label="Starts at bar"
          value={barAt(span.start, sig)}
          min={before === undefined ? 1 : barAt(before, sig) + 1}
          max={after === undefined ? Infinity : barAt(after, sig) - 1}
          onChange={(bar) => studio.dispatch({ type: 'moveSection', section, start: startOfBar(bar, sig) })}
        />
      </div>
      <div className="section-end">
        <Row
          className="section-deed"
          detail="The blocks stay"
          onClick={() => {
            onClose();
            studio.dispatch({ type: 'removeSection', section });
          }}
        >
          Remove name
        </Row>
        <Button variant="answer" onClick={onClose}>
          Done
        </Button>
      </div>
    </Popover>
  );
}

function Names({ current, onChoose }: { current?: string; onChoose: (name: string) => void }) {
  return (
    <div className="section-names chooser" role="group" aria-label="Names">
      {NAMES.map((name) => (
        <button key={name} type="button" aria-pressed={current === undefined ? undefined : name === current} onClick={() => onChoose(name)}>
          {name}
        </button>
      ))}
    </div>
  );
}
