import { Button } from '@astryxdesign/core/Button';
import { Heading } from '@astryxdesign/core/Heading';
import { proportional, Table } from '@astryxdesign/core/Table';
import { Text } from '@astryxdesign/core/Text';
import { VStack } from '@astryxdesign/core/VStack';
import type { ReactNode } from 'react';
import { ampHistoryOf, instrumentHistoryOf } from '../../ui/showroom/catalog';
import { GUITARS } from '../../ui/showroom/guitars';
import { AmpCard, AmpDrawing, Away, CircuitMods, GuitarCard, GuitarPicture, Room } from '../gear';
import { roadieTheme } from '../theme/roadieTheme';
import { LiveAmp } from './LiveAmp';
import { Chapter, Opening } from './parts';

type Mode = 'paper' | 'stage';

/** Roles, not colours: what a page asks for, and what it is for. */
const SURFACES: [token: string, use: string][] = [
  ['--color-background-body', 'The sheet everything lies on'],
  ['--color-background-card', 'Text fields and blocks of music'],
  ['--color-background-muted', 'Under a finger, and an open menu'],
  ['--color-border', 'Lines between parts'],
  ['--color-border-emphasized', 'Drawn but off: tracks, dark lamps, edges of buttons'],
  ['--color-text-secondary', 'Second lines and descriptions'],
  ['--color-text-primary', 'Names, values, and the one filled answer'],
  ['--color-text-error', 'What went wrong, always with words'],
];
const KEPT: [token: string, use: string][] = [
  ['--roadie-lamp', 'On, and nothing else'],
  ['--roadie-record', 'Recording, and nothing else'],
];
const STRINGS = ['High e', 'B', 'G', 'D', 'A', 'Low E'];

/** What a role comes to, out of the theme. */
function valueOf(token: string, mode: Mode): string {
  const value = String({ ...roadieTheme.tokens, ...roadieTheme.localTokens }[token]);
  const [, paper, stage] = /^light-dark\((.+), (.+)\)$/.exec(value) ?? [];
  return (mode === 'paper' ? paper : stage) ?? value;
}

const TYPE: { sample: string; what: string; use: string; draw: (sample: string) => ReactNode }[] = [
  { sample: 'Velvet Lounge', what: 'Display 1', use: 'The name of what is playing', draw: (s) => <Text type="display-1">{s}</Text> },
  { sample: 'Pick a cabinet', what: 'Heading 1', use: 'A page, a sheet', draw: (s) => <Text type="body" className="as-h1">{s}</Text> },
  { sample: 'Amber hall', what: 'Heading 3', use: 'One thing among others', draw: (s) => <Text type="body" className="as-h3">{s}</Text> },
  { sample: 'Small and warm. Breaks up early.', what: 'Body, 18 px', use: 'Whatever is read', draw: (s) => <Text>{s}</Text> },
  { sample: '1960s, British', what: 'Supporting, 15 px', use: 'Second lines. Nothing is smaller', draw: (s) => <Text type="supporting">{s}</Text> },
  { sample: 'Play  Arrange  Mix', what: 'Semi Condensed', use: 'Whatever is touched', draw: (s) => <span className="as-hand">{s}</span> },
];

const SAID: Record<Mode, string> = { paper: 'By day', stage: 'On stage' };

const Swatches = ({ rows, mode }: { rows: [string, string][]; mode: Mode }) => (
  <ul className="swatches" aria-label={SAID[mode]}>
    {rows.map(([token, use]) => (
      <li key={token}>
        <span className="swatch" style={{ background: `var(${token})` }} />
        <code>{token}</code>
        <span>
          <code>{valueOf(token, mode)}</code> {use}
        </span>
      </li>
    ))}
  </ul>
);

/** The same thing by day and on stage. */
const Both = ({ children }: { children: (mode: Mode) => ReactNode }) => (
  <div className="both">
    <Room on="paper">{children('paper')}</Room>
    <Room on="stage">{children('stage')}</Room>
  </div>
);

/** What the website shows at design/: the parts Roadie is made of, for whoever builds with them. */
export function DesignPage() {
  const amp = ampHistoryOf('stoner')!;
  const guitar = GUITARS[0]!;
  return (
    <main id="main">
      <Opening title="The parts Roadie is made of" picture={<AmpDrawing amp={ampHistoryOf('plexi')!} on />}>
        <p>
          One set of colours, type and controls for the website and for the amps and guitars in the app. It is a theme for{' '}
          <Away href="https://github.com/meta/astryx">Astryx</Away>, an open-source library of React components, with a kit of its own for
          gear.
        </p>
        <p className="go">
          <a className="button" href="develop/design-system/">Build with it</a>
          <a className="button" href="gear/">See the gear page</a>
        </p>
      </Opening>

      <Room>
        <Chapter id="colour" title="Colour" lead="Ivory paper by day, slate enamel on stage. Ask for a role and both are right.">
          <Both>{(mode) => <Swatches rows={SURFACES} mode={mode} />}</Both>
          <Heading level={3}>Kept for one thing</Heading>
          <p>Seen from the corner of an eye, a colour has to mean one thing. So these are never used for looks.</p>
          <Room on="stage" className="slab">
            <Swatches rows={KEPT} mode="stage" />
            <ol className="string-colors">
              {STRINGS.map((name, i) => (
                <li key={name}>
                  <span style={{ background: `var(--roadie-string-${i + 1})` }}>{i + 1}</span>
                  {name}
                  <code>{valueOf(`--roadie-string-${i + 1}`, 'stage')}</code>
                </li>
              ))}
            </ol>
          </Room>
        </Chapter>

        <Chapter id="type" title="Type" lead="Barlow is read, Barlow Semi Condensed is touched. A player reads from a metre and a half away, so size does the work of boxes and rules.">
          <Table
            data={TYPE.map(({ sample, what, use }) => ({ sample, what, use }))}
            idKey="what"
            aria-label="Type"
            columns={[
              { key: 'sample', header: 'Looks like this', width: proportional(2, { minWidth: 300 }), renderCell: ({ what, sample }) => TYPE.find((one) => one.what === what)!.draw(sample) },
              { key: 'what', header: 'Name', width: proportional(1, { minWidth: 150 }) },
              { key: 'use', header: 'For', width: proportional(1.4, { minWidth: 200 }), renderCell: ({ use }) => <Text color="secondary">{use}</Text> },
            ]}
          />
        </Chapter>

        <Chapter
          id="answers"
          title="Answers"
          lead="One filled button on a screen, for the answer Roadie is waiting for. The others are in outline, and the rest are plain words. These are samples, and do nothing."
        >
          <Both>
            {(mode) => (
              <div role="img" aria-label={`${SAID[mode]}: “Let in” is filled, “Not now” in outline, “Copy the link” plain words, and “Waiting” dim`}>
                <div className="answers" inert>
                  <Button variant="primary" label="Let in" />
                  <Button label="Not now" />
                  <Button variant="ghost" label="Copy the link" />
                  <Button label="Waiting" isDisabled />
                </div>
              </div>
            )}
          </Both>
        </Chapter>

        <Chapter id="controls" title="Knobs, valves and a footswitch" lead="What Astryx has nothing like comes from the app itself.">
          <div className="invitation">
            <p>
              Drag a knob up or down, or use the arrow keys. Its number stands in the middle, brighter once it has been changed. A small ring
              marks where the sound had it, and a tap on the name goes back. It makes no sound here.
            </p>
            <p>The knobs need JavaScript, and it has not loaded.</p>
          </div>
          <div id="live-amp" inert>
            <LiveAmp />
          </div>
        </Chapter>

        <Chapter id="amps" title="An amplifier" lead="Drawn in thin lines over its own colour, on the cabinet it is matched to. The knobs stand where its numbers are.">
          <Both>{(mode) => <AmpCard amp={amp} about={mode === 'paper' ? 'By day, on the website.' : 'On stage, in the app.'} />}</Both>
          <Heading level={3}>Wired three ways</Heading>
          <CircuitMods mods={amp.mods} />
        </Chapter>

        <Chapter id="guitars" title="A guitar" lead="A picture of the model that turns in the Showroom, low E on top, as you see a player who faces you. All are to one scale.">
          <div className="gear-pair">
            <GuitarCard guitar={guitar} source={instrumentHistoryOf(guitar.id)?.source} />
            <VStack gap={6}>
              <GuitarPicture guitar={GUITARS[1]!} />
              <GuitarPicture guitar={GUITARS[6]!} />
              <GuitarPicture guitar={GUITARS[9]!} finish={1} />
            </VStack>
          </div>
        </Chapter>

        <Chapter id="rules" title="Before you add something" lead="Most screens get better by taking away.">
          <ul className="facts">
            <li>Try space before a line, and a line before a box.</li>
            <li>Amber means on. If nothing is on, it is not amber.</li>
            <li>Whatever a finger has to find is at least 48 px, however thin it is drawn.</li>
            <li>Things move as an answer to a hand or a sound, and never by themselves.</li>
            <li>Say what happens. A colour alone says nothing to some players.</li>
            <li>Ask for a role such as <code>--color-text-secondary</code>, and never for a colour.</li>
          </ul>
        </Chapter>
      </Room>
    </main>
  );
}
