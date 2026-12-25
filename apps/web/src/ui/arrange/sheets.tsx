import { useEffect, useRef, useState } from 'react';
import { barBeat, barTicks, MAX_TRACKS } from '../../core/music';
import { useStudio, useView } from '../../core/react';
import { Button, Chooser, Row, Sheet } from '../controls';
import { CATEGORIES, CATEGORY_NAMES, CategoryIcon } from './CategoryIcon';
import { songEnd } from './commands';

/** Choose a sound: for a new track, or for the track given. */
export function SoundSheet({ track, onClose }: { track: number | null; onClose: () => void }) {
  const studio = useStudio();
  const current = useView((view) => view.project.tracks.find((t) => t.id === track));
  const adding = track === null;
  const list = useRef<HTMLDivElement>(null);
  useEffect(() => {
    // Braces matter: some browsers return a promise here, which React would take for a clean-up.
    void list.current?.querySelector('[aria-pressed=true]')?.scrollIntoView({ block: 'center' });
  }, []);
  const choose = (preset: string) => {
    if (adding) {
      studio.dispatch({ type: 'addTrack', preset });
      onClose();
    } else {
      studio.dispatch({ type: 'setPreset', track, preset });
    }
  };
  const close = () => {
    if (!adding) studio.dispatch({ type: 'endGesture' });
    onClose();
  };
  const title = adding ? 'Add a track' : `Sound for ${current?.name ?? 'this track'}`;
  return (
    <Sheet title={title} side="left" size="min(1060px, 100%)" onClose={close}>
      <div className="sound-groups" ref={list}>
        {CATEGORIES.map((category) => (
          <section key={category} className="sound-group">
            <h3>
              <CategoryIcon category={category} />
              {CATEGORY_NAMES[category]}
            </h3>
            <div className="sound-list">
              {studio.catalog.patches
                .filter((patch) => patch.category === category)
                .map((patch) => (
                  <Row
                    key={patch.id}
                    className="choice"
                    aria-pressed={adding ? undefined : current?.patch.id === patch.id}
                    current={adding ? undefined : current?.patch.id === patch.id}
                    detail={patch.blurb}
                    onClick={() => choose(patch.id)}
                  >
                    {patch.name}
                  </Row>
                ))}
            </div>
          </section>
        ))}
      </div>
    </Sheet>
  );
}

const LENGTHS = [2, 4, 8, 16, 32] as const;

/** Lay down a drummer pattern from the bar the playhead is in. */
export function DrummerSheet({ onClose, onAdded }: { onClose: () => void; onAdded: (start: number) => void }) {
  const studio = useStudio();
  const { sig, tempo, end, hasDrums, full } = useView((view) => ({
    sig: view.project.timeSig,
    tempo: view.project.tempo,
    end: songEnd(view.project),
    hasDrums: view.project.tracks.some((t) => t.patch.category === 'drums'),
    full: view.project.tracks.length >= MAX_TRACKS,
  }));
  const bar = barTicks(sig);
  const [start] = useState(() => Math.floor(studio.playheadTick() / bar) * bar);
  const [bars, setBars] = useState<number>(() => {
    // Enough to go with what is there already.
    const rest = Math.round((end - start) / bar);
    return LENGTHS.find((n) => n >= rest) ?? 8;
  });
  // Start with one that suits the song's tempo.
  const [groove, setGroove] = useState(() => {
    const byFit = [...studio.catalog.grooves].sort((a, b) => Math.abs(a.tempo - tempo) - Math.abs(b.tempo - tempo));
    return byFit[0]?.id ?? '';
  });
  const add = () => {
    studio.dispatch({ type: 'addGroove', groove, start, bars });
    onAdded(start);
    onClose();
  };
  const from = barBeat(start, sig).bar;
  return (
    <Sheet
      title="Add a drummer"
      side="left"
      size="min(860px, 100%)"
      onClose={onClose}
      footer={
        <div className="drummer-footer">
          <span>Bars</span>
          <Chooser
            label="Length in bars"
            options={LENGTHS.map((n) => ({ value: n, label: String(n) }))}
            value={bars}
            onChange={setBars}
          />
          <p>{full && !hasDrums ? 'This song has 16 tracks. Delete one to make room.' : `Plays bars ${from} to ${from + bars - 1}`}</p>
          <Button variant="answer" disabled={full && !hasDrums} onClick={add}>
            Add drummer
          </Button>
        </div>
      }
    >
      <p className="sheet-note">Your song plays at {Math.round(tempo)} bpm. Move the playhead first to start somewhere else.</p>
      <div className="sound-list" role="radiogroup" aria-label="Pattern">
        {studio.catalog.grooves.map((g) => (
          <Row
            key={g.id}
            role="radio"
            className="choice"
            aria-checked={g.id === groove}
            current={g.id === groove}
            detail={
              <>
                {g.blurb}
                <span>Best near {Math.round(g.tempo)} bpm</span>
              </>
            }
            onClick={() => setGroove(g.id)}
          >
            {g.name}
          </Row>
        ))}
      </div>
    </Sheet>
  );
}
