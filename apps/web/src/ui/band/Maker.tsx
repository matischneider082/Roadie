/** Your roadie: how it looks and what it holds. Every choice is there at once, and kept on this device. */
import type { CSSProperties, ReactNode } from 'react';
import { useView } from '../../core/react';
import { Choices } from '../ai/Pick';
import { Button, Sheet } from '../controls';
import { Figure, Head } from './Figure';
import { INSTRUMENTS, instrumentFor, type InstrumentName } from './instruments';
import { anyLook, CUTS, DYES, FACES, HAIR, LIPS, mine, myInstrument, PLAYS, plainLook, SKINS, STARTS, useMyLook, wear, type Look, type Plays } from './looks';

export function Maker({ onClose }: { onClose: () => void }) {
  const look = useMyLook();
  const plays = myInstrument.use();
  const patch = useView((view) => view.project.tracks.find(({ id }) => id === view.armed)?.patch);
  const ofTrack: InstrumentName = patch ? instrumentFor(patch) : 'none';
  /** You, with one thing changed. */
  const you = (change: Partial<Look>) => <Head look={{ ...look, ...change }} size={48} />;
  return (
    <Sheet title="Your roadie" onClose={onClose} footer={<Button variant="second" onClick={() => wear(anyLook())}>Surprise me</Button>}>
      <div className="band-maker">
        <div className="band-preview"><Figure look={look} instrument={plays === 'track' ? ofTrack : plays} /></div>
        <div className="band-starts" role="group" aria-label="Start from">
          <h3>Start from</h3>
          {STARTS.map((start) => (
            <button type="button" key={start.label} onClick={() => wear(start.look)}>
              <Head look={start.look} size={48} />
              <span>{start.label}</span>
            </button>
          ))}
        </div>
        <Choices legend="Shape" of={CUTS} value={look.cut} onChange={mine.cut.set} picture={(cut) => <Head look={{ ...plainLook, skin: look.skin, cut }} size={48} />} />
        <Choices legend="Colour" of={SKINS} value={look.skin} onChange={mine.skin.set} picture={(skin) => <Dot colour={`--band-${skin}`} />} />
        <Choices legend="Hair" of={HAIR} value={look.hair} onChange={mine.hair.set} picture={(hair) => you({ hair })} />
        <Choices legend="Hair colour" of={DYES} value={look.dye} onChange={mine.dye.set} picture={(dye) => <Dot colour={`--dye-${dye}`} />} />
        <Choices legend="Face" of={FACES} value={look.face} onChange={mine.face.set} picture={(face) => you({ face })} />
        <Choices legend="Something extra" of={LIPS} value={look.lip} onChange={mine.lip.set} picture={(lip) => you({ lip })} />
        <Choices<Plays> legend="Holds" of={PLAYS} value={plays} onChange={myInstrument.set} picture={(one) => holding(one === 'track' ? ofTrack : one, one === 'track')} />
      </div>
    </Sheet>
  );
}

const Dot = ({ colour }: { colour: string }) => <i className="band-dot" style={{ background: `var(${colour})` } as CSSProperties} />;

/** The picture of an instrument, or a word where there is none to show. */
function holding(name: InstrumentName, follows: boolean): ReactNode {
  const { picture, label } = INSTRUMENTS[name];
  return (
    <span className="band-thing">
      {picture ? <img src={picture} alt="" /> : <i className="band-nothing" />}
      <small>{follows ? 'As the track' : label}</small>
    </span>
  );
}
