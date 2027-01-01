/** What the words on the page stand for, what the keys of the computer do, and the way to whoever knows more. */
import { useJam, useStudio, useView } from '../../core/react';
import { NARROW_QUERY } from '../arrange/room';
import { playShows } from '../board/pedals';
import { Button, Chooser, Icon, Sheet, Switch, type Option } from '../controls';
import { keysFor } from '../jam/keys';
import { guidePage } from '../jam/links';
import { phonePart } from '../mobile/state';
import { useIsPhone, useMediaQuery } from '../mobile/viewport';
import { useSelection } from '../selection';
import './help.css';
import { inGroups, keysHere, SHORTCUTS, type Shortcut } from './shortcuts';
import { goAsk, helpPage, singleKeys, surface, type HelpPage } from './state';
import { PAGES, wordsFor, type Page } from './words';

const narrow = globalThis.matchMedia?.(NARROW_QUERY) ?? null;
/** Where frame.css takes the volume out of the line at the top. */
const TIGHT_QUERY = '(min-width: 800px) and (min-height: 560px) and (max-width: 899px)';
const tight = globalThis.matchMedia?.(TIGHT_QUERY) ?? null;

const PARTS: readonly Option<HelpPage>[] = [
  { value: 'words', label: 'What is what' },
  { value: 'keys', label: 'Keyboard shortcuts' },
];

export function HelpSheet({ onClose }: { onClose: () => void }) {
  const studio = useStudio();
  const jam = useJam();
  const isPhone = useIsPhone();
  const page = usePage(isPhone);
  const chosen = helpPage.use();
  // A guest's small window has an instrument and the way out, and nothing there needs a word of explanation.
  const isPocket = jam !== null && isPhone;
  const { guide } = PAGES[page];
  const more = (
    <>
      <a className="button at-start" href={guidePage(guide.page, guide.part)} target="_blank" rel="noopener noreferrer">
        Guide: {guide.about}
      </a>
      {!jam && <Button onClick={() => goAsk(studio)}>Ask Roadie</Button>}
    </>
  );
  return (
    // Below the list it would take what little height a phone has, or a window with letters four times as large.
    <Sheet title={isPocket ? 'Keyboard shortcuts' : 'Help'} side="left" onClose={onClose} footer={!isPhone && more}>
      {!isPocket && <Chooser className="help-pages" label="Help" options={PARTS} value={chosen} onChange={helpPage.set} />}
      {isPocket || chosen === 'keys' ? <Keys page={page} /> : <Words page={page} />}
      {isPhone && <p className="help-more">{more}</p>}
    </Sheet>
  );
}

/** The one that this lies over. */
function usePage(isPhone: boolean): Page {
  const jam = useJam();
  const isTuning = useView((view) => view.tuner);
  const view = useSelection((selection) => selection.view);
  const shows = playShows.use();
  const instrument = surface.use();
  const part = phonePart.use();
  if (isTuning) return 'tuner';
  // Nobody writes in somebody else's song.
  if (view !== 'play' && !(jam && view === 'create')) return view;
  if (jam?.rights === 'listen') return 'listen';
  if (shows === 'board') return 'board';
  return instrument === 'learn' && (!isPhone || part === 'play') ? 'learn' : 'play';
}

function Words({ page }: { page: Page }) {
  const jam = useJam();
  const isPhone = useIsPhone();
  const isNarrow = useMediaQuery(narrow);
  const isTight = useMediaQuery(tight);
  return wordsFor(page, jam, { isPhone, isNarrow, isTight }).map(({ name, words }) => (
    <section key={name}>
      <h3>{name}</h3>
      <dl className="help-list">
        {words.map(([word, means, picture]) => (
          <div key={word}>
            <dt>
              {word}
              {picture && <Icon name={picture} size={20} />}
            </dt>
            <dd>{means}</dd>
          </div>
        ))}
      </dl>
    </section>
  ));
}

/** Every key that somebody may use here, and a switch for those that act when they are pressed alone. */
function Keys({ page }: { page: Page }) {
  const jam = useJam();
  const isPhone = useIsPhone();
  const withSingle = singleKeys.use() === 'on';
  // A tablet with a keyboard says that it is a Mac as well, and has the same keys.
  const isMac = /Mac|iP/.test(navigator.platform);
  const list = (jam ? keysFor(jam, isPhone) : SHORTCUTS).flatMap(([keys, does, where]): Shortcut[] => {
    const here = keysHere(keys, isMac, withSingle);
    return here ? [[here, does, where]] : [];
  });
  return (
    <>
      {/* Above the list, which grows shorter below it. */}
      <Switch
        label="Letters and digits control the studio"
        detail="Switch this off if you dictate, or press keys by accident"
        on={withSingle}
        onChange={(on) => singleKeys.set(on ? 'on' : 'off')}
      />
      {inGroups(list, page).map(({ name, rows }) => (
        <section key={name}>
          {name && <h3>{name}</h3>}
          <dl className="help-list">
            {rows.map(([keys, does]) => (
              <div key={keys}>
                <dt>{keys}</dt>
                <dd>{does}</dd>
              </div>
            ))}
          </dl>
        </section>
      ))}
    </>
  );
}
