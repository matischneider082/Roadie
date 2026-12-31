import { useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent, type SyntheticEvent } from 'react';
import { download, fileName } from '../../core/download';
import { loadSavedProfiles, serializeProfile, type SoundProfile } from '../../core/measureProfile';
import { useStudio, useView } from '../../core/react';
import { Room } from '../../design/Room';
import { Button, IconButton, isKeyboardUser } from '../controls';
import { isField, showroomTarget } from '../frame/state';
import { useStatus } from '../frame/useStatus';
import { createStore } from '../store';
import { Answer, Presses, type News } from './Actions';
import { Card, Guide } from './Card';
import { ampHistoryOf, cabHistoryOf, micHistoryOf, searchCatalog, type CatalogHit } from './catalog';
import { keyOf, modelOf, recordOf } from './models';
import { deleteProfile, draft, editDraft, finished, isEdited, lookOf, profileOf, profileToHit, save, type Draft, type Refusal } from './profiles';
import { ProfileStudio } from './ProfileStudio';
import { answerTo, canTakeBack, guitarOf, inUse, isOnTrack, putOn, shelfOf, soundWith, takeBack, takenBack, trackName, whatItDoes, type Deed, type Plan, type Wish } from './putOn';
import { Search } from './Search';
import { isTab, Shelf, Tabs, TABS, type TabId } from './Shelf';
import { isGuitar, PLAIN, Stage } from './Stage';
import { useAudition } from './useAudition';
import '@astryxdesign/core/astryx.css';
import '../../design/theme/roadie.css';
import '../../design/gear/gear.css';
import './showroom.css';

/** Where the focus goes when what had it is gone. */
const HEADING = 'h1';
const CATEGORY = '.showroom-category';
const CHOSEN = '.showroom-items [aria-checked=true]';
const MAIN = '.showroom-main';

/** Until the page is left: the shelf a player chose, and the lacquer of each guitar. */
let lastTab: TabId | null = null;
const lacquers = createStore<Record<string, number>>({});

const NO_WISH: Wish = {};

const listOf = (tab: TabId, mine: readonly CatalogHit[]): readonly CatalogHit[] => {
  if (tab === 'profile') return mine;
  if (tab === 'amp' || tab === 'cab' || tab === 'mic' || tab === 'fx') return searchCatalog({ kind: tab });
  return searchCatalog({ kind: 'instrument', family: tab });
};

/** Words of their own, or about the track for as long as it is as they say. */
type Said = News | { deed: Deed; isBack: boolean; revision: number };

/** Every instrument, amp and effect to look at, to hear, and to put on the track that is armed. The room stays open for that. */
export function GuitarShowroom({ onClose }: { onClose?: () => void }) {
  const studio = useStudio();
  const sounds = studio.catalog.patches;
  const { tracks, armed, isRecording, revision } = useView(({ project, armed, recording, revision }) => ({
    tracks: project.tracks,
    armed,
    isRecording: recording !== null,
    revision,
  }));
  const transport = useStatus((status) => status.state);
  const track = tracks.find(({ id }) => id === armed);
  const now = track?.patch;

  const [profiles, setProfiles] = useState(loadSavedProfiles);
  const mine = useMemo(() => profiles.map(profileToHit), [profiles]);
  const target = showroomTarget.use();
  const aimed = target && isTab(target.tab) ? { tab: target.tab, hit: listOf(target.tab, mine).find(({ id }) => id === target.itemId) } : null;
  const [tab, setTab] = useState<TabId>(() => aimed?.tab ?? lastTab ?? shelfOf(now, sounds));
  /** What was looked at last on each shelf. */
  const [places, setPlaces] = useState<Partial<Record<TabId, string>>>(() => (aimed?.hit ? { [aimed.tab]: keyOf(aimed.hit) } : {}));
  const [wishes, setWishes] = useState<Record<string, Wish>>({});
  const [said, setSaid] = useState<Said | null>(null);
  const [isMeasuring, setIsMeasuring] = useState(false);
  /** On a phone, where search and categories lie over the room. */
  const [isBrowsing, setIsBrowsing] = useState(false);
  const it = draft.use();
  const audition = useAudition();

  const dialog = useRef<HTMLDialogElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const strings = useRef<((on: boolean) => void) | null>(null);
  const next = useRef('');
  const title = useId();
  const shelf = useId();

  const items = useMemo(() => listOf(tab, mine), [tab, mine]);
  const lit = useMemo(() => new Set(items.filter((hit) => isOnTrack(hit, now, sounds))), [items, now, sounds]);
  const shown = items.find((hit) => keyOf(hit) === places[tab]) ?? inUse(items, now, sounds) ?? items[0];
  const key = shown ? keyOf(shown) : '';
  const wish = wishes[key] ?? NO_WISH;
  const profile = shown?.kind === 'profile' ? profiles.find(({ configHash }) => configHash === shown.id) : undefined;
  const live = useMemo(() => it && profileOf(it, sounds), [it, sounds]);

  const chosen = lacquers.use();
  const finishOf = (hit: CatalogHit) => guitarOf(hit)?.finishes[chosen[hit.id] ?? 0];
  const lacquer = shown && finishOf(shown);
  // Its colours are mixed anew each time, and the renderer draws whenever it gets new ones.
  const look = useMemo(() => {
    if (isMeasuring) return it ? lookOf(it) : PLAIN;
    if (!shown) return null;
    const { model, finish } = modelOf(shown, now, profile);
    return { model, finish: lacquer ?? finish };
  }, [isMeasuring, it?.model, it?.opened, shown, profile, lacquer, shown?.id === 'matched' && now?.shape.amp]);

  const plan: Plan | null | undefined = isMeasuring
    ? live && { line: 'It stays in this browser, under My profiles.', button: 'Save' }
    : shown && whatItDoes(shown, tracks, track, sounds, wish);
  const sound = (isMeasuring ? live?.patch : shown && soundWith(shown, now, sounds, wish)) ?? null;
  const isTaking = isRecording || (transport !== 'stopped' && transport !== 'playing');
  const news = ((): News | null => {
    if (!said || 'text' in said) return said;
    const { deed, isBack } = said;
    if (said.revision !== revision) return null;
    if (isBack) return { text: takenBack(deed) };
    return { text: answerTo(deed), undo: canTakeBack(studio, deed) ? () => undoPress(deed) : undefined };
  })();

  // ---------------------------------------------------------------- the window

  useLayoutEffect(() => {
    const element = dialog.current!;
    if (onClose) element.showModal();
    else element.show();
    // Not every browser passes over the stage, which only a click can reach.
    element.querySelector('button')!.focus();
    return () => element.close();
  }, [!onClose]);

  useLayoutEffect(() => {
    if (!aimed) return;
    goTo(aimed.tab, aimed.hit);
    showroomTarget.set(null);
  }, [target]);

  useLayoutEffect(() => {
    panel.current!.scrollTop = 0;
  }, [key, isMeasuring]);

  // What was heard is no longer what is on the stage.
  useEffect(audition.leave, [key, wish, isMeasuring, it?.measured, it?.opened, it?.family, it?.matched]);
  useEffect(() => {
    if (audition.state === 'still') strings.current?.(false);
  }, [audition.state]);

  useLayoutEffect(() => {
    const room = dialog.current!;
    const wanted = next.current && room.querySelector<HTMLElement>(next.current);
    next.current = '';
    if (wanted) {
      wanted.closest('details')?.setAttribute('open', '');
      wanted.focus();
    } else if (document.activeElement === document.body) {
      // Its button is gone, and without the focus every key would go to the studio behind.
      room.querySelector<HTMLElement>(HEADING)?.focus();
    }
  });

  // ---------------------------------------------------------------- where to look

  function visit(on: TabId, hit: CatalogHit | undefined): void {
    if (hit) setPlaces((before) => ({ ...before, [on]: keyOf(hit) }));
    setSaid(null);
  }
  function goTo(to: TabId, hit?: CatalogHit): void {
    lastTab = to;
    setTab(to);
    setIsMeasuring(false);
    visit(to, hit);
  }
  function step(by: number): void {
    visit(tab, items[(items.indexOf(shown!) + by + items.length) % items.length]);
  }
  function stopBrowsing(): void {
    if (!isBrowsing) return;
    setIsBrowsing(false);
    next.current = CATEGORY;
  }
  function pick(hit: CatalogHit): void {
    goTo(hit.kind === 'instrument' ? hit.family : hit.kind, hit);
    setIsBrowsing(false);
    next.current = CHOSEN;
  }
  /** One step out: what lies on top, then the profiler, then the room. */
  function goBack(): void {
    if (isBrowsing && dialog.current!.querySelector(CATEGORY)!.getClientRects().length) stopBrowsing();
    else if (isMeasuring) leaveProfiler();
    else onClose?.();
  }

  // ---------------------------------------------------------------- the track

  function press(newTrack = false): void {
    if (!shown || !plan) return;
    if (plan.first) {
      const real = listOf(plan.first, mine).find(({ id }) => id !== 'matched' && id !== 'direct');
      goTo(plan.first, real);
      next.current = CHOSEN;
      return;
    }
    const answer = putOn(studio, shown, { ...wish, newTrack });
    if (!answer) return;
    // From now on the track has it, and the shelf stays where it is all the same.
    visit(tab, shown);
    setSaid('refused' in answer ? { text: answer.refused } : { deed: answer, isBack: false, revision: answer.revision });
    if (newTrack) next.current = MAIN;
  }
  function undoPress(deed: Deed): void {
    if (!takeBack(studio, deed)) return;
    setSaid({ deed, isBack: true, revision: studio.view.revision });
    next.current = MAIN;
  }
  function playSong(): void {
    if (!tracks.length) return;
    audition.leave();
    studio.dispatch({ type: 'playStop' });
  }

  // ---------------------------------------------------------------- the player's own

  function openProfiler(): void {
    setIsMeasuring(true);
    setSaid(null);
    next.current = HEADING;
  }
  function edit(saved: SoundProfile): void {
    if (it?.saved !== saved.id) draft.set(editDraft(saved, it));
    openProfiler();
  }
  function leaveProfiler(): void {
    if (it?.saved && !isEdited(it, profiles)) endDraft();
    setIsMeasuring(false);
    setSaid(null);
    next.current = HEADING;
  }
  const endDraft = () => draft.set(it!.under ?? null);
  function takeIn(after: Draft): void {
    const before = draft.get();
    draft.set(after);
    if (!before) return setSaid(null);
    const undo = () => {
      draft.set(before);
      setSaid({ text: `${before.name || 'It'} is back.` });
    };
    setSaid({ text: before.measured && after.measured ? 'This take is in place of the one before.' : `${before.name || 'The one before'} was replaced.`, undo });
  }
  function throwAway(): void {
    const before = it!;
    endDraft();
    next.current = HEADING;
    if (before.saved) {
      setIsMeasuring(false);
      return setSaid({ text: `${profiles.find(({ id }) => id === before.saved)?.name ?? 'The profile'} stays as it was.` });
    }
    const undo = () => {
      draft.set(before);
      setIsMeasuring(true);
      setSaid({ text: `${before.name || 'It'} is back.` });
      next.current = HEADING;
    };
    setSaid({ text: `Threw away ${before.name || 'the sound'}.`, undo });
  }
  function refuse({ refused, field }: Refusal): void {
    setSaid({ text: refused });
    if (field) next.current = `input[name=${field}]`;
  }
  function saveDraft(): void {
    const answer = save(it!, sounds);
    if ('refused' in answer) return refuse(answer);
    endDraft();
    setProfiles(loadSavedProfiles());
    goTo('profile', profileToHit(answer.profile));
    setSaid({ text: `${answer.profile.name} is saved.` });
    next.current = HEADING;
  }
  function downloadDraft(): void {
    const answer = finished(it!, sounds);
    if ('refused' in answer) return refuse(answer);
    download(fileName(answer.profile.name, 'rhprofile.json'), answer.json, 'application/json');
  }
  function remove(gone: SoundProfile): void {
    const at = items.indexOf(shown!);
    const answer = deleteProfile(gone);
    if (!answer) return setSaid({ text: 'This browser does not let Roadie change your profiles, so nothing was deleted.' });
    const undo = () => {
      if (!answer.putBack()) return setSaid({ text: `This browser has no room for ${gone.name}. Make some, then press Undo again.`, undo });
      setProfiles(loadSavedProfiles());
      goTo('profile', shown);
      setSaid({ text: `${gone.name} is back.` });
      next.current = HEADING;
    };
    setProfiles(loadSavedProfiles());
    visit('profile', items[at + 1] ?? items[at - 1]);
    setSaid({ text: `Deleted ${gone.name}.`, undo });
    next.current = HEADING;
  }

  // ---------------------------------------------------------------- keys

  /** Space plays the song, unless it is typed or presses what the Tab key has led to. */
  const isForSong = ({ key: pressed, target: on }: KeyboardEvent): boolean =>
    pressed === ' ' && !isField(on) && !(isKeyboardUser() && (on as Element).closest('button, a, summary'));

  function keys(event: KeyboardEvent): void {
    if (onClose) event.stopPropagation();
    if (event.defaultPrevented || event.altKey) return;
    if (event.ctrlKey || event.metaKey) {
      if (event.key.toLowerCase() !== 'z' || event.shiftKey || isField(event.target) || !news?.undo) return;
      event.preventDefault();
      news.undo();
      return;
    }
    const by = { ArrowLeft: -1, ArrowRight: 1 }[event.key];
    if (event.key === 'Escape') goBack();
    else if (isForSong(event)) {
      if (!event.repeat) playSong();
    } else if (by && !isField(event.target) && !isMeasuring && items.length > 1) step(by);
    else return;
    event.preventDefault();
  }
  function keysUp(event: KeyboardEvent): void {
    if (onClose) event.stopPropagation();
    // Or the browser presses the button that still has the focus from a tap.
    if (isForSong(event)) event.preventDefault();
  }

  const here = TABS.find(({ id }) => id === tab)!.label;
  const song = transport === 'stopped' ? 'Play song' : isTaking ? 'Stop recording' : 'Stop song';
  const wayIn = (
    <Button variant={items.length ? 'second' : 'answer'} className="showroom-way-in" icon={it ? 'pencil' : 'microphone'} onClick={openProfiler}>
      {it ? `${it.name || 'A sound'}, not saved yet` : 'Measure a sound'}
    </Button>
  );
  return (
    <dialog
      ref={dialog}
      className="guitar-showroom"
      aria-labelledby={title}
      data-measuring={isMeasuring || undefined}
      onKeyDown={keys}
      onKeyUp={keysUp}
      onCancel={(event: SyntheticEvent) => {
        // The window of the system for choosing a file says the same when it is closed.
        if (event.target !== event.currentTarget) return;
        event.preventDefault();
        goBack();
      }}
      // A phone can insist on closing it.
      onClose={() => dialog.current && !dialog.current.open && onClose?.()}
    >
      {/* Both take the focus from a click beside the controls, which would otherwise give the keys to the studio. */}
      <div className="showroom-stage" tabIndex={-1}>
        <div className="showroom-head">
          {onClose && <IconButton label="Close showroom" icon="close" onClick={onClose} />}
          <Button className="showroom-category" opens aria-expanded={isBrowsing} onClick={() => setIsBrowsing(!isBrowsing)}>
            {here}
          </Button>
          <div
            className="showroom-browse"
            data-open={isBrowsing || undefined}
            onClick={(event) => (event.target as Element).closest('[role=tab]') && stopBrowsing()}
          >
            <Search profiles={mine} onPick={pick} />
            <Tabs tab={tab} shelf={shelf} onChange={(to) => goTo(to)} />
          </div>
          {tracks.length > 0 && (
            <Button className="showroom-song" icon={transport === 'stopped' ? 'play' : 'stop'} aria-label={song} onClick={playSong}>
              {song}
            </Button>
          )}
        </div>
        {isBrowsing && <div className="showroom-scrim" onClick={stopBrowsing} />}
        <div id={shelf} className="showroom-shelf" role="tabpanel" aria-label={here} hidden={isMeasuring || !shown}>
          {tab === 'profile' && wayIn}
          <Shelf
            label={`${here} on the shelf`}
            items={items}
            shown={shown}
            isOn={(hit) => lit.has(hit)}
            onTrack={track ? `on ${trackName(tracks, track)} now` : ''}
            finishOf={finishOf}
            onChoose={(hit) => visit(tab, hit)}
          />
        </div>
        <Stage look={look} name={isMeasuring ? (it?.name ?? 'A guitar') : (shown?.name ?? '')} strings={strings} />
      </div>

      <section className="showroom-panel" aria-labelledby={title} tabIndex={-1}>
        <Room on="stage" className="showroom-details scrolls" ref={panel}>
          {isMeasuring ? (
            <ProfileStudio
              id={title}
              live={live}
              onQuiet={() => {
                audition.leave();
                if (transport !== 'stopped') studio.dispatch({ type: 'playStop' });
              }}
              onDraft={takeIn}
              onDownload={downloadDraft}
              onThrowAway={throwAway}
              onBack={leaveProfiler}
            />
          ) : shown ? (
            <Card
              hit={shown}
              profile={profile}
              id={title}
              now={now}
              sounds={sounds}
              wish={wish}
              onWish={(wanted) => {
                setWishes((before) => ({ ...before, [key]: wanted }));
                setSaid(null);
              }}
              finish={chosen[shown.id] ?? 0}
              onFinish={(index) => lacquers.set({ ...chosen, [shown.id]: index })}
              record={() => recordOf(shown, sound, profile)}
            >
              {profile && (
                <div className="showroom-deeds">
                  <Button icon="pencil" edge="start" onClick={() => edit(profile)}>
                    Edit
                  </Button>
                  <Button icon="save" onClick={() => download(fileName(profile.name, 'rhprofile.json'), serializeProfile(profile), 'application/json')}>
                    Download
                  </Button>
                  <Button icon="trash" onClick={() => remove(profile)}>
                    Delete
                  </Button>
                </div>
              )}
            </Card>
          ) : (
            <>
              <header>
                <h1 id={title} tabIndex={-1}>
                  No profiles yet
                </h1>
                <p>Play one note of your own guitar, or open a file, and it stands here with everything else.</p>
              </header>
              {wayIn}
              <Guide>What a profile is for</Guide>
            </>
          )}
        </Room>
        <footer className="showroom-actions">
          <Answer news={news} />
          {plan && (
            <Presses
              plan={plan}
              isAnswered={!!said && 'deed' in said && news !== null}
              onPress={() => (isMeasuring ? saveDraft() : press())}
              onOther={() => press(true)}
              audition={audition}
              sound={isTaking || plan.first ? null : sound}
              onBegan={() => look && isGuitar(look) && strings.current?.(true)}
            />
          )}
        </footer>
      </section>
    </dialog>
  );
}

// The pedalboard looks up its gear here too.
export { ampHistoryOf, cabHistoryOf, micHistoryOf };
