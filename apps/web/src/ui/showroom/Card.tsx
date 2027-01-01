import { useState, type ReactNode } from 'react';
import type { SoundProfile } from '../../core/measureProfile';
import type { Patch } from '../../core/model';
import { FinishPicker, inWords, SpecList, ToneBars } from '../../design/gear/facts';
import { AMP_MODS } from '../board/kinds';
import { resolvedCab } from '../board/pedals';
import { Button, Chooser } from '../controls';
import { GET_APP } from '../jam/links';
import { boardName, cabHistoryOf, ampHistoryOf, kindName, micHistoryOf, type CatalogHit } from './catalog';
import type { DevRecord } from './models';
import { cameFrom } from './profiles';
import { guitarOf, isWired, sharedSound, takesAnAmp, type Wish } from './putOn';
import { Aside, Name } from './Shelf';

interface CardProps {
  hit: CatalogHit;
  profile?: SoundProfile;
  /** For the heading, which names the window. */
  id: string;
  /** The sound of the track, and all that Roadie comes with. */
  now: Patch | undefined;
  sounds: readonly Patch[];
  wish: Wish;
  onWish: (wish: Wish) => void;
  finish: number;
  onFinish: (index: number) => void;
  record: () => DevRecord | null;
  /** What can be done with a profile. */
  children?: ReactNode;
}

const OWN = 'own';
const THEIRS = 'track';

/** What one thing is, what it does in Roadie, and where it comes from. */
export function Card({ hit, profile, id, now, sounds, wish, onWish, finish, onFinish, record, children }: CardProps) {
  const guitar = guitarOf(hit);
  const shared = sharedSound(hit, sounds);
  const onBoard = boardName(hit);
  const isInstrument = hit.kind === 'instrument';
  /** Whatever cabinet belongs to the amp, so it has no bars of its own. */
  const isPairing = hit.kind === 'cab' && hit.id === 'matched';
  const specs = Object.entries(hit.specs ?? {});
  const mod = wish.mod ?? now?.shape.ampMod ?? 'stock';
  const about = [hit.kind === 'fx' && kindName(hit), hit.era, hit.maker, profile && cameFrom(profile)].filter(Boolean);
  return (
    <>
      {/* The arrows change it while the focus is elsewhere. */}
      <header aria-live="polite" aria-atomic="true">
        <h1 id={id} tabIndex={-1}>
          <Name hit={hit} />
        </h1>
        <p>{about.join(' · ')}</p>
      </header>
      {guitar && <FinishPicker finishes={guitar.finishes} chosen={finish} onChoose={onFinish} />}
      {guitar && (
        <section className="showroom-part">
          {takesAnAmp(hit, now) && (
            <Chooser
              label="Amp"
              options={[
                { value: THEIRS, label: "The track's amp" },
                { value: OWN, label: 'Its own amp' },
              ]}
              value={wish.ownAmp ? OWN : THEIRS}
              onChange={(value) => onWish({ ...wish, ownAmp: value === OWN })}
            />
          )}
          <p>Its own amp is {ampOf(guitar.rig)}.</p>
        </section>
      )}
      {shared && <p>{shared}</p>}
      {onBoard && <p>On the pedalboard it is called {onBoard}.</p>}
      {isPairing && now && <p>{pairing(now)}</p>}
      {hit.history && (
        <section className="showroom-part">
          <p>{hit.history}</p>
          {hit.source && <Link to={hit.source.url}>{hit.source.label}</Link>}
        </section>
      )}
      {hit.kind === 'amp' && isWired(hit) && (
        <section className="showroom-part">
          <h2>Three ways to wire it</h2>
          <Chooser
            label="Three ways to wire it"
            options={AMP_MODS.map(({ value, name }) => ({ value, label: name }))}
            value={mod}
            onChange={(value) => onWish({ ...wish, mod: value })}
          />
          <p aria-live="polite">{hit.mods[mod]}</p>
        </section>
      )}
      {hit.stats && !isPairing && (
        <Bars stats={hit.stats}>{profile ? 'How it sounds' : isInstrument && !guitar ? 'Typical of its kind' : 'Its character'}</Bars>
      )}
      {!hit.history && hit.source && (
        <section className="showroom-part">
          <Link to={hit.source.url}>{hit.source.label}</Link>
        </section>
      )}
      {specs.length > 0 && <SpecList rows={specs} />}
      {children}
      {(isInstrument || profile) && <Developers key={hit.id} record={record} />}
      <Guide>The showroom in the guide</Guide>
    </>
  );
}

/** A list of numbers without a scale says nothing, so the heading has it. */
export function Bars({ stats, children }: { stats: object; children: string }) {
  return (
    <section className="showroom-part">
      <h2>{children}, from 0 to 100</h2>
      <ToneBars label={children} stats={Object.entries(stats).map(([key, value]) => [inWords(key), value as number])} />
    </section>
  );
}

function ampOf({ amp, cab, mic }: Pick<Patch['shape'], 'amp' | 'cab' | 'mic'>): string {
  const box = resolvedCab({ amp, cab });
  const through = box === 'direct' ? 'straight into the desk' : `through ${cabHistoryOf(box)!.name} and ${micHistoryOf(mic)!.name}`;
  return `${ampHistoryOf(amp)!.name}, ${through}`;
}
function pairing({ shape: { amp } }: Patch): string {
  const box = resolvedCab({ amp, cab: 'matched' });
  if (amp === 'none') return 'The track has no amp, so its sound goes straight to the desk.';
  return `With ${ampHistoryOf(amp)!.name}, the amp of the track, ${box === 'direct' ? 'the sound goes straight to the desk' : `that is ${cabHistoryOf(box)!.name}`}.`;
}

/** What this is made of, for whoever builds Roadie or wants to check it. Worked out only when somebody looks. */
export function Developers({ record }: { record: () => DevRecord | null }) {
  const [isOpen, setIsOpen] = useState(false);
  const [answer, setAnswer] = useState('');
  const it = isOpen ? record() : null;
  const copy = async (json: string) => {
    try {
      await navigator.clipboard.writeText(json);
      setAnswer('Copied.');
    } catch {
      setAnswer('This browser does not let Roadie copy. Allow the clipboard for this page, then try again.');
    }
  };
  return (
    <details className="showroom-fold" onToggle={(event) => setIsOpen(event.currentTarget.open)}>
      <summary>For developers</summary>
      {it && (
        <>
          {it.figures.length > 0 && <SpecList rows={it.figures} label="Measured on its sound" />}
          <code>{it.hash}</code>
          <div className="showroom-deeds">
            <Button icon="duplicate" edge="start" onClick={() => void copy(it.json)}>
              Copy as JSON
            </Button>
            <span role="status">{answer}</span>
          </div>
        </>
      )}
    </details>
  );
}

/** The part of the guide about this room. The website leads on from there to the page that it has now. */
export const Guide = ({ children }: { children: string }) => (
  <Link to={new URL('../song-tones/#the-3d-showroom-and-profile-studio', GET_APP).href}>{children}</Link>
);

/** Another page, so the room and what is in it stay where they are. The sign says so before the press. */
function Link({ to, children }: { to: string; children: string }) {
  return (
    <a className="showroom-link" href={to} target="_blank" rel="noopener noreferrer">
      <span>{children}</span>
      <svg className="icon" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
        <path d="M10 5H5v14h14v-5M14 5h5v5M19 5l-8 8" />
      </svg>
      <Aside> (opens a new tab)</Aside>
    </a>
  );
}
