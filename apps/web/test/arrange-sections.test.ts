/** Sections, copy and paste in Arrange, with the real document behind them. */
import { act, createElement, type ReactNode } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Action, Chosen, Region, SectionSpan } from '../src/core/model';
import { StudioProvider } from '../src/core/react';
import { SessionCore } from '../src/core/session';
import type { Studio } from '../src/core/studio';
import { ArrangeBar } from '../src/ui/arrange/ArrangeBar';
import { xOf } from '../src/ui/arrange/axis';
import {
  barAt,
  chosenIn,
  clipLands,
  clipName,
  copyChosen,
  cutChosen,
  deleteChosen,
  duplicateChosen,
  duplicateRegion,
  findRegion,
  findSection,
  forgetGone,
  namedSections,
  pasteAt,
  sameSections,
  startOfBar,
} from '../src/ui/arrange/commands';
import { TOP_H } from '../src/ui/arrange/drawTimeline';
import { LastQuestion } from '../src/ui/arrange/question';
import { roomOf, RoomProvider, roomWords, type Room } from '../src/ui/arrange/room';
import { NewSection, RenameSection } from '../src/ui/arrange/SectionPanel';
import { SectionRow } from '../src/ui/arrange/SectionRow';
import { Timeline } from '../src/ui/arrange/timeline';
import { clearSelection, getSelection, setSelection } from '../src/ui/selection';
import { coreModule, TestRig } from './support/core';
import { installDomShim, makeRigStudio, ShimElement, ShimEvent } from './support/dom';

const BAR = 3840;

/** A whole song as Create writes it: Intro 4 bars, Verse 8, Chorus 8, Verse 8, Chorus 8, Break 4, Chorus 8, Ending 4. */
function openFullSong(session: SessionCore): void {
  const brief = { ...session.understand('Slow soul in D minor').brief, length: 'full' as const };
  session.dispatch({ type: 'loadProject', json: session.compose(brief) });
  clearSelection();
}
const named = (session: SessionCore, name: string, which = 0): SectionSpan => session.view.sections.filter((span) => span.name === name)[which]!;
const layout = (session: SessionCore): string[] => session.view.sections.map(({ name, start, end }) => `${name || '-'} ${start / BAR + 1} to ${end / BAR}`);
const song = (session: SessionCore): string => JSON.stringify(session.view.project);

/** Everything that is heard in some bars of a track, counted from the first of them. A first beat can come a hair early. */
function heard(regions: readonly Region[], from: number, to: number): string[] {
  const notes = regions.flatMap((r) => {
    const times = Math.ceil(r.len / r.contentLen);
    return Array.from({ length: times }, (_, i) => r.notes.map((n) => ({ ...n, at: i * r.contentLen + n.start })))
      .flat()
      .filter((n) => n.start < r.contentLen && n.at < r.len)
      .map((n) => ({ tick: r.start + n.at - (from - 1) * BAR, key: n.key + r.transpose, vel: n.vel }));
  });
  return notes.filter(({ tick }) => tick >= -120 && tick < (to - from + 1) * BAR - 120).map(({ tick, key, vel }) => `${tick} ${key} ${vel}`).sort();
}
const heardIn = (session: SessionCore, from: number, to: number) => session.view.project.tracks.map(({ regions }) => heard(regions, from, to));

class Desk {
  readonly session = new SessionCore(coreModule);
  readonly actions: Action[] = [];
  readonly host = (() => {
    const { session, actions } = this;
    return {
      get view() {
        return session.view;
      },
      dispatch(action: Action) {
        actions.push(action);
        session.dispatch(action);
      },
    };
  })();
  constructor() {
    openFullSong(this.session);
  }
  get view() {
    return this.session.view;
  }
}

const section = ({ id }: { id: number }): Chosen => ({ type: 'section', id });

describe('the sections of a song', () => {
  let desk: Desk;
  beforeEach(() => {
    desk = new Desk();
  });

  it('come with a song from Create', () => {
    expect(layout(desk.session)).toEqual([
      'Intro 1 to 4', 'Verse 5 to 12', 'Chorus 13 to 20', 'Verse 21 to 28', 'Chorus 29 to 36', 'Break 37 to 40', 'Chorus 41 to 48', 'Ending 49 to 52',
    ]);
  });
  it('count only while they have a name', () => {
    desk.host.dispatch({ type: 'addSection', at: 14 * BAR, name: '' });
    expect(layout(desk.session)).toContain('- 15 to 20');
    const spans = namedSections(desk.view);
    expect(spans.map(({ name }) => name)).toEqual(['Intro', 'Verse', 'Chorus', 'Verse', 'Chorus', 'Break', 'Chorus', 'Ending']);
    const end = desk.view.sections.find(({ name }) => name === '')!;
    expect(findSection(desk.view, end.id)).toBeNull();
    expect(findSection(desk.view, null)).toBeNull();
    expect(findSection(desk.view, spans[2]!.id)).toEqual(spans[2]);
  });
  it('are the same ones as long as their names and bars are, however often the view was replaced', () => {
    const before = namedSections(desk.view);
    desk.host.dispatch({ type: 'setTempo', bpm: 99 });
    const after = namedSections(desk.view);
    expect(after).not.toBe(before);
    expect(sameSections(before, after)).toBe(true);
    desk.host.dispatch({ type: 'renameSection', section: before[0]!.id, name: 'Start' });
    expect(sameSections(before, namedSections(desk.view))).toBe(false);
    expect(sameSections(before, before.slice(1))).toBe(false);
  });
  it('are what an action is about when one is selected, and else the blocks are', () => {
    const [first, second] = desk.view.project.tracks[0]!.regions;
    const chorus = named(desk.session, 'Chorus');
    expect(chosenIn(desk.view, { regions: [], section: null })).toBeNull();
    expect(chosenIn(desk.view, { regions: [], section: chorus.id })).toEqual(section(chorus));
    expect(chosenIn(desk.view, { regions: [second!.id, first!.id, 999_999], section: null })).toEqual({ type: 'regions', ids: [first!.id, second!.id] });
    expect(chosenIn(desk.view, { regions: [999_999], section: 999_999 })).toBeNull();
  });
  it('leave the selection when Undo takes them away, and only then', () => {
    desk.host.dispatch({ type: 'addSection', at: 15 * BAR, name: 'Bridge' });
    setSelection({ section: named(desk.session, 'Bridge').id });
    forgetGone(desk.view);
    expect(getSelection().section).toBe(named(desk.session, 'Bridge').id);
    desk.host.dispatch({ type: 'undo' });
    forgetGone(desk.view);
    expect(getSelection().section).toBeNull();
  });
});

describe('copy and paste', () => {
  let desk: Desk;
  beforeEach(() => {
    desk = new Desk();
  });

  it('puts a chorus before the ending in four steps, and Undo brings back exactly the song', () => {
    const [before, chorus, ending] = [song(desk.session), heardIn(desk.session, 13, 20), heardIn(desk.session, 49, 52)];
    const rest = heardIn(desk.session, 1, 48);
    setSelection({ section: named(desk.session, 'Chorus').id });
    copyChosen(desk.host, chosenIn(desk.view, getSelection())!);
    expect(song(desk.session)).toBe(before);
    expect(desk.view.canUndo).toBe(false);
    expect(desk.view.clip).toMatchObject({ name: 'Chorus', section: true, len: 8 * BAR });
    setSelection({ section: named(desk.session, 'Ending').id });
    pasteAt(desk.host, 49);
    expect(layout(desk.session).slice(-3)).toEqual(['Chorus 41 to 48', 'Chorus 49 to 56', 'Ending 57 to 60']);
    expect(chorus.every((notes) => notes.length > 0)).toBe(true);
    expect(heardIn(desk.session, 49, 56)).toEqual(chorus);
    expect(heardIn(desk.session, 57, 60)).toEqual(ending);
    expect(heardIn(desk.session, 1, 48)).toEqual(rest);
    // What was pasted is selected, and not the ending.
    expect(findSection(desk.view, getSelection().section)).toMatchObject({ name: 'Chorus', start: 48 * BAR });
    desk.host.dispatch({ type: 'undo' });
    expect(song(desk.session)).toBe(before);
  });
  it('takes from a drum block that runs through the song only its share', () => {
    const drums = desk.view.project.tracks.findIndex(({ patch }) => patch.category === 'drums');
    const track = () => desk.view.project.tracks[drums]!;
    const [first, ...others] = track().regions;
    for (const { id } of others) desk.host.dispatch({ type: 'deleteRegion', region: id });
    desk.host.dispatch({ type: 'moveRegion', region: first!.id, toTrack: track().id, start: 0 });
    desk.host.dispatch({ type: 'resizeRegion', region: first!.id, len: 52 * BAR });
    desk.host.dispatch({ type: 'endGesture' });
    expect(track().regions).toHaveLength(1);
    const [before, all, chorus] = [song(desk.session), heard(track().regions, 1, 52), heard(track().regions, 13, 20)];
    expect(chorus.length).toBeGreaterThan(8);
    copyChosen(desk.host, section(named(desk.session, 'Chorus')));
    pasteAt(desk.host, 49);
    expect(heard(track().regions, 49, 56)).toEqual(chorus);
    expect(heard(track().regions, 1, 60)).toHaveLength(all.length + chorus.length);
    desk.host.dispatch({ type: 'undo' });
    expect(song(desk.session)).toBe(before);
  });
  it('puts blocks back on their tracks and selects the copies', () => {
    const ids = desk.view.project.tracks.slice(0, 2).map(({ regions }) => regions[0]!.id);
    copyChosen(desk.host, { type: 'regions', ids });
    pasteAt(desk.host, 61);
    const { regions } = getSelection();
    expect(regions).toHaveLength(2);
    expect(regions.map((id) => findRegion(desk.view.project, id)!.track.id)).toEqual(desk.view.project.tracks.slice(0, 2).map(({ id }) => id));
    expect(Math.min(...regions.map((id) => findRegion(desk.view.project, id)!.region.start))).toBeGreaterThanOrEqual(60 * BAR);
    expect(ids.some((id) => regions.includes(id))).toBe(false);
  });
  it('lets go of what was cut, which can be pasted all the same', () => {
    const chorus = named(desk.session, 'Chorus');
    setSelection({ section: chorus.id });
    cutChosen(desk.host, section(chorus));
    expect(getSelection().section).toBeNull();
    expect(layout(desk.session).slice(0, 3)).toEqual(['Intro 1 to 4', 'Verse 5 to 12', 'Verse 13 to 20']);
    pasteAt(desk.host, 1);
    expect(layout(desk.session).slice(0, 2)).toEqual(['Chorus 1 to 8', 'Intro 9 to 12']);
    const [block] = desk.view.project.tracks[1]!.regions;
    setSelection({ region: block!.id });
    cutChosen(desk.host, { type: 'regions', ids: [block!.id] });
    expect(getSelection().regions).toEqual([]);
  });
  it('selects what Duplicate made, and closes the gap that Delete leaves', () => {
    duplicateChosen(desk.host, section(named(desk.session, 'Verse')));
    expect(findSection(desk.view, getSelection().section)).toMatchObject({ name: 'Verse', start: 12 * BAR });
    expect(layout(desk.session)[3]).toBe('Chorus 21 to 28');
    deleteChosen(desk.host, section(findSection(desk.view, getSelection().section)!));
    expect(getSelection().section).toBeNull();
    expect(layout(desk.session)[2]).toBe('Chorus 13 to 20');
  });
  it('changes nothing about the selection when the song refuses', () => {
    const [block] = desk.view.project.tracks[0]!.regions;
    copyChosen(desk.host, { type: 'regions', ids: [block!.id] });
    pasteAt(desk.host, 61);
    setSelection({ region: block!.id });
    // Beyond the last bar there can be. What Paste made the time before is still told then.
    pasteAt(desk.host, 2000);
    expect(desk.view.made).not.toBeNull();
    expect(desk.view.notice).toBe('The song cannot get any longer.');
    expect(getSelection().regions).toEqual([block!.id]);
  });
  it('selects the copy of one block, also when that does not begin right where the block ends', () => {
    const { host, session } = desk;
    // The first track of this one has no blocks yet.
    session.dispatch({ type: 'newProject', template: 'slowSoul' });
    const track = session.view.project.tracks[0]!.id;
    session.dispatch({ type: 'addRegion', track, start: BAR, len: BAR });
    const id = session.view.project.tracks[0]!.regions[0]!.id;
    // An early first beat, as a section that was cut out has it.
    session.dispatch({ type: 'addNote', region: id, note: { start: 60, len: 480, key: 60, vel: 90, string: 0 } });
    session.dispatch({ type: 'trimRegionStart', region: id, start: BAR - 60 });
    session.dispatch({ type: 'endGesture' });
    duplicateRegion(host, findRegion(session.view.project, id)!);
    const [chosen] = getSelection().regions;
    expect(chosen).toBeDefined();
    expect(chosen).not.toBe(id);
    expect(findRegion(session.view.project, chosen!)!.region.start).toBe(2 * BAR - 60);
  });

  it('says what will happen in plain words', () => {
    const words = (clip: Parameters<typeof clipName>[0]) => `${clipName(clip)}, ${clipLands(clip)}`;
    expect(words({ name: 'Chorus', section: true, regions: 5, len: 8 * BAR })).toBe('Chorus, moves the rest later');
    expect(words({ name: '', section: true, regions: 0, len: BAR })).toBe('Section, moves the rest later');
    expect(words({ name: '', section: false, regions: 5, len: BAR })).toBe('5 blocks, replace what is there');
    expect(words({ name: 'Bass', section: false, regions: 1, len: BAR })).toBe('Bass, replaces what is there');
    expect(words({ name: '', section: false, regions: 1, len: BAR })).toBe('1 block, replaces what is there');
  });
  it('counts bars as they are written, in every time signature', () => {
    const [common, seven] = [{ num: 4, den: 4 }, { num: 7, den: 8 }];
    expect([0, BAR - 1, BAR, BAR - 0.4].map((tick) => barAt(tick, common))).toEqual([1, 1, 2, 2]);
    expect(startOfBar(29, common)).toBe(28 * BAR);
    expect(barAt(startOfBar(13, seven), seven)).toBe(13);
  });
});

describe('the timeline with a section selected', () => {
  let desk: Desk;
  let timeline: Timeline;
  beforeEach(() => {
    desk = new Desk();
    const { session, host } = desk;
    timeline = new Timeline({
      get view() {
        return session.view;
      },
      song: 'test',
      dispatch: host.dispatch,
      seek: () => {},
      openEditor: () => {},
    });
    timeline.resize(1306, 648);
    setSelection({ section: named(session, 'Chorus').id });
  });
  const at = (bar: number, track: number) => ({ x: xOf(timeline.axis, bar * BAR), y: TOP_H + (track + 0.6) * timeline.rowH });
  const tap = (bar: number, track: number, held: { shift?: boolean } = {}) => timeline.tap({ id: 1, ...at(bar, track), kind: 'mouse', shift: false, ctrl: false, ...held });

  it('lets go of it when a block is tapped, with Select on as well', () => {
    const block = desk.view.project.tracks[0]!.regions[1]!;
    tap(block.start / BAR + 1, 0);
    expect(getSelection()).toMatchObject({ section: null, regions: [block.id] });
    setSelection({ section: named(desk.session, 'Chorus').id, selecting: true });
    tap(block.start / BAR + 1, 0);
    expect(getSelection()).toMatchObject({ section: null, regions: [block.id] });
  });
  it('lets go of it with a tap beside the blocks, which offers nothing yet', () => {
    // The drums do not play in the first bars.
    expect(desk.view.project.tracks[0]!.regions[0]!.start).toBeGreaterThan(2 * BAR);
    tap(1, 0);
    expect(getSelection().section).toBeNull();
    expect(desk.actions).toEqual([]);
    tap(1, 0);
    tap(1, 0);
    expect(desk.actions[0]).toMatchObject({ type: 'addRegion' });
  });
  it('lights its bars from the first track to the last, and is drawn again when another one is selected', () => {
    /** What the canvas is asked to fill below the ruler, from top to bottom, wider than a line. */
    const columns = () => {
      const filled: number[][] = [];
      const ctx = new Proxy({}, {
        get: (_, name) => (...at: number[]) => {
          if (name === 'fillRect' && at[1] === TOP_H && at[2]! > 2) filled.push([at[0]!, at[0]! + at[2]!, at[1]! + at[3]!]);
          return { width: 10 };
        },
        set: () => true,
      });
      vi.stubGlobal('window', { devicePixelRatio: 1 });
      vi.stubGlobal('document', { createElement: () => ({ getContext: () => ctx }) });
      timeline.draw(ctx as never);
      vi.unstubAllGlobals();
      return filled;
    };
    const frame = () => timeline.frame({ state: 'stopped' } as never, 0, 1000);
    const barsOf = ({ start, end }: SectionSpan) => [xOf(timeline.axis, start), xOf(timeline.axis, end), 648];
    expect(columns()).toEqual([barsOf(named(desk.session, 'Chorus'))]);
    // Pictures of the blocks are made a few at a time, until all are there.
    for (let i = 0; i < 50 && frame(); i++) columns();
    expect(frame()).toBe(false);
    setSelection({ section: named(desk.session, 'Verse').id });
    expect(frame()).toBe(true);
    expect(columns()).toEqual([barsOf(named(desk.session, 'Verse'))]);
    setSelection({ section: null });
    expect(frame()).toBe(true);
    expect(columns()).toEqual([]);
  });
  it('comes into sight, the beginning before the end', () => {
    const reveal = (name: string, which = 0) => {
      setSelection({ section: named(desk.session, name, which).id });
      timeline.revealSelected();
      // The time of the first frame is from before the tap.
      for (let now = performance.now() - 6, end = now + 400; now < end; now += 16) timeline.frame({ state: 'stopped' } as never, 0, now);
      const { start, end } = named(desk.session, name, which);
      return [xOf(timeline.axis, start), xOf(timeline.axis, end)] as const;
    };
    const { axis } = timeline;
    reveal('Verse');
    // All of the song is in sight, so nothing moves.
    expect(timeline.axis).toEqual(axis);
    // From the very beginning, where there is nothing further left.
    timeline.zoomBy(1.4, 0);
    timeline.scrollBy(-9999, 0);
    expect(xOf(timeline.axis, 52 * BAR)).toBeGreaterThan(1306);
    expect(reveal('Ending')[1]).toBeLessThanOrEqual(1306);
    timeline.scrollBy(-9999, 0);
    timeline.zoomBy(3, 0);
    const [start, end] = reveal('Ending');
    expect(start).toBeGreaterThanOrEqual(0);
    expect(end).toBeLessThanOrEqual(1306);
    expect(reveal('Intro')[0]).toBeGreaterThanOrEqual(0);
    timeline.zoomBy(3, 0);
    // Longer than the window.
    const [left, right] = reveal('Chorus');
    expect(left).toBeGreaterThanOrEqual(0);
    expect(left).toBeLessThan(200);
    expect(right).toBeGreaterThan(1306);
  });
});

describe('how much room the foot has', () => {
  it('goes by the view, which Roadie makes narrower, and by the letters of the window', () => {
    const windows: [view: number, window: [number, number], room: Room][] = [
      [304, [320, 568], 'tiny'], [344, [360, 780], 'tiny'], [359, [375, 667], 'narrow'], [374, [390, 844], 'narrow'], [583, [599, 900], 'narrow'],
      [584, [600, 900], 'compact'], [563, [667, 375], 'compact'], [740, [844, 390], 'compact'], [820, [820, 1180], 'compact'], [1177, [1177, 800], 'compact'],
      [1180, [1180, 720], 'wide'], [1400, [1400, 800], 'wide'], [1536, [1536, 864], 'wide'], [1300, [1300, 500], 'compact'],
      // Beside the panel.
      [780, [1180, 720], 'compact'], [1096, [1536, 864], 'compact'], [1260, [1700, 900], 'compact'], [1480, [1920, 1080], 'wide'], [420, [820, 1180], 'narrow'],
    ];
    for (const [view, window, room] of windows) expect(roomOf(view, window), `${view} in ${window}`).toBe(room);
    expect((['wide', 'compact', 'narrow', 'tiny'] as const).map(roomWords)).toEqual(['', 'compact', 'compact narrow', 'compact narrow tiny']);
  });
});

describe('what stands around the timeline', () => {
  let restoreDom: () => void;
  let root: Root;
  let rig: TestRig;
  let studio: Studio;
  let dispatched: Action[];
  let playhead: number;
  let frames: ((now: number) => void)[];
  const page = () => document.body as unknown as ShimElement;

  beforeEach(() => {
    restoreDom = installDomShim();
    frames = [];
    globalThis.requestAnimationFrame = (callback) => frames.push(callback);
    root = createRoot(document.body.appendChild(document.createElement('div')));
    rig = new TestRig();
    openFullSong(rig.session);
    playhead = 0;
    const made = makeRigStudio(rig);
    dispatched = made.dispatched;
    studio = Object.create(made.studio, { playheadTick: { value: () => playhead }, jam: { value: null, writable: true } });
  });
  afterEach(async () => {
    await act(async () => root.unmount());
    restoreDom();
  });

  const show = (children: ReactNode) => act(async () => root.render(createElement(StudioProvider, { studio, children })));
  const asked: string[] = [];
  const bar = (room: Room = 'wide') =>
    createElement(RoomProvider, {
      value: room,
      children: createElement(ArrangeBar, {
        onEdit: () => {},
        onAddTrack: () => {},
        onAddDrummer: () => {},
        onAddSection: () => void asked.push('new section'),
        onRenameSection: (id: number) => void asked.push(`rename ${id}`),
        onZoom: () => {},
        onMade: () => void asked.push('show'),
      }),
    });
  const buttons = () => page().querySelectorAll('button');
  const nameOf = (button: ShimElement) => button.getAttribute('aria-label') ?? button.textContent.trim();
  const names = () => buttons().map(nameOf);
  const press = async (name: string) => {
    const button = buttons().find((one) => nameOf(one) === name || one.textContent.trim().startsWith(name));
    if (!button) throw new Error(`No ${name} among ${names().join(', ')}`);
    await act(async () => button.click());
  };
  const choose = (change: Parameters<typeof setSelection>[0]) => act(async () => setSelection(change));
  const goTo = (tick: number) =>
    act(async () => {
      playhead = tick;
      for (const frame of frames.splice(0)) frame(0);
    });
  const said = () => page().querySelectorAll('p').filter((p) => p.getAttribute('role') === 'status').map((p) => p.textContent);
  const line = () => page().querySelectorAll('p').find((p) => p.getAttribute('class') === 'paste-line')?.textContent;

  it('the row names every section with its bars, and says which one is chosen', async () => {
    rig.dispatch({ type: 'addSection', at: 14 * BAR, name: '' });
    const chosen: string[] = [];
    await show(createElement(SectionRow, { onChoose: ({ name }) => void chosen.push(name) }));
    expect(names().slice(0, 3)).toEqual(['Intro, bars 1 to 4', 'Verse, bars 5 to 12', 'Chorus, bars 13 to 14']);
    expect(buttons()).toHaveLength(8);
    await choose({ section: named(rig.session, 'Chorus').id });
    expect(buttons().map((button) => button.getAttribute('aria-pressed'))).toEqual(['false', 'false', 'true', 'false', 'false', 'false', 'false', 'false']);
    await press('Break');
    expect(chosen).toEqual(['Break']);
  });

  it('a section has its actions in their places, and those that move the song say so', async () => {
    await show(bar());
    const chorus = named(rig.session, 'Chorus');
    await choose({ section: chorus.id });
    expect(names()).toEqual([
      'Track', 'Drummer', 'Rename', 'Copy', 'Duplicate. Moves the rest of the song later', 'Select', 'More', 'Delete. Moves the rest of the song earlier',
    ]);
    expect(said()).toEqual(['Section Chorus, bars 13 to 20', '']);
    asked.length = 0;
    await press('Rename');
    await press('Duplicate');
    expect(asked).toEqual([`rename ${chorus.id}`, 'show']);
    expect(dispatched).toEqual([{ type: 'duplicate', what: section(chorus) }]);
    expect(said()[0]).toBe('Section Chorus, bars 21 to 28');
    await press('More');
    expect(names()).toContain('CutMoves the rest of the song earlier');
    await press('Cut');
    expect(dispatched.at(-1)!.type).toBe('cut');
    expect(said()).toEqual(['Nothing selected', 'Copied: Chorus']);
    await choose({ section: named(rig.session, 'Ending').id });
    await press('Delete');
    expect(rig.session.view.sections.at(-1)!.name).toBe('Chorus');
    expect(said()[0]).toBe('Nothing selected');
  });

  it('what Duplicate and Delete do to the rest of the song is also written there, for a section and not for a block', async () => {
    /** All that can be read there, without what only a screen reader gets. */
    const written = () => page().querySelectorAll('p, small').filter((e) => e.getAttribute('role') !== 'status').map((e) => e.textContent);
    const chorus = { section: named(rig.session, 'Chorus').id };
    const block = { region: rig.session.view.project.tracks[0]!.regions[0]!.id };
    await show(bar());
    await choose(chorus);
    expect(written()).toEqual(expect.arrayContaining(['makes room', 'closes the gap']));
    await choose(block);
    expect(written()).not.toContain('closes the gap');
    for (const room of ['compact', 'narrow', 'tiny'] as const) {
      // In More, where Duplicate stands on the smallest screens, it is said as well.
      const words = room === 'tiny' ? 'Delete moves the rest' : 'Duplicate and Delete move the rest';
      await show(bar(room));
      await choose(chorus);
      expect(written(), room).toContain(words);
      await choose(block);
      expect(written(), room).not.toContain(words);
    }
  });

  it('Paste comes with the first Copy, goes along with the playhead and lands where it says', async () => {
    await show(bar());
    const [first, second] = rig.session.view.project.tracks[0]!.regions;
    await choose({ regions: [first!.id, second!.id] });
    expect(names().some((name) => name.startsWith('Paste'))).toBe(false);
    await press('Copy');
    expect(said()[1]).toBe('Copied: 2 blocks');
    expect(names()).toContain('Paste at bar 1');
    expect(line()).toBe('2 blocks, replace what is there');
    await goTo(60 * BAR + 100);
    expect(names()).toContain('Paste at bar 61');
    const paste = buttons().find((one) => nameOf(one) === 'Paste at bar 61')!;
    expect(paste.getAttribute('aria-description')).toBe('2 blocks, replace what is there');
    // It has played on since, and nothing was drawn yet.
    playhead = 61 * BAR;
    await press('Paste at bar 61');
    expect(dispatched.at(-1)).toEqual({ type: 'paste', at: 60 * BAR });
    expect(getSelection().regions).toHaveLength(2);
    expect(getSelection().regions).not.toContain(first!.id);
    await choose({ regions: [] });
    expect(names()).toEqual(['Track', 'Drummer', 'Section', 'Paste at bar 62', 'Select']);
  });

  it('on a smaller screen Paste is one word, and the bar stands in the line beside it', async () => {
    await show(bar('narrow'));
    await choose({ section: named(rig.session, 'Chorus').id });
    await press('Copy');
    await goTo(48 * BAR);
    const paste = buttons().find((one) => one.textContent.trim() === 'Paste')!;
    expect(nameOf(paste)).toBe('Paste at bar 49');
    expect(line()).toBe('Paste at bar 49: Chorus, moves the rest later');
    await choose({ section: null });
    await press('Add');
    expect(names()).toEqual(expect.arrayContaining(['Track', 'Drummer', 'Section']));
    asked.length = 0;
    await press('Section');
    expect(asked).toEqual(['new section']);
  });

  it('a block and several of them can be cut as well', async () => {
    await show(bar());
    const [first, second, third] = rig.session.view.project.tracks[0]!.regions;
    await choose({ region: first!.id });
    await press('More');
    await press('Cut');
    expect(dispatched).toEqual([{ type: 'cut', what: { type: 'regions', ids: [first!.id] } }]);
    await choose({ regions: [second!.id, third!.id] });
    await press('More');
    await press('Cut');
    expect(dispatched.at(-1)).toEqual({ type: 'cut', what: { type: 'regions', ids: [second!.id, third!.id] } });
    expect(rig.session.view.clip!.regions).toBe(2);
    expect(getSelection().regions).toEqual([]);
  });

  it('a guest is offered nothing of this', async () => {
    const granted = { track: () => true, song: true, transport: true, record: true };
    Object.assign(studio, { jam: { state: 'joined', granted, players: [], me: { track: null } } });
    await show(bar());
    expect(names()).toEqual(['Track', 'Drummer']);
    await choose({ region: rig.session.view.project.tracks[0]!.regions[0]!.id });
    expect(names()).toEqual(['Track', 'Drummer', 'Edit', 'Duplicate', 'More', 'Delete']);
    await press('More');
    expect(names().some((name) => name.startsWith('Cut'))).toBe(false);
  });

  it('a guest without Undo is asked before something of theirs is gone for good, and whoever has it is not', async () => {
    const join = (song: boolean) => {
      const granted = { track: () => true, song, transport: true, record: true };
      Object.assign(studio, { jam: { state: 'joined', host: 'Mira', granted, players: [], me: { track: null } } });
    };
    const question = () => page().querySelector('.leave-question');
    const answer = (words: string) =>
      act(async () => question()!.querySelectorAll('button').find((one) => nameOf(one) === words)!.click());
    const [first, second] = rig.session.view.project.tracks[0]!.regions;
    join(false);
    await show([bar(), createElement(LastQuestion, { key: 'question' })]);
    await choose({ region: first!.id });

    await press('Delete');
    expect(question()!.querySelector('p')!.textContent).toBe(`Delete ${first!.name}? Only Mira can bring it back.`);
    await answer('Cancel');
    expect([question(), dispatched, getSelection().region]).toEqual([null, [], first!.id]);
    await press('Delete');
    await answer('Delete');
    expect([question(), dispatched]).toEqual([null, [{ type: 'deleteRegion', region: first!.id }]]);

    // The copy has no room before the next block, which is where it begins.
    dispatched.length = 0;
    await choose({ region: second!.id });
    await press('Duplicate');
    expect(question()!.querySelector('p')!.textContent).toMatch(/^The copy replaces (part of )?.+\. Only Mira can bring it back\.$/);
    expect(dispatched).toEqual([]);
    await answer('Duplicate');
    expect(dispatched).toEqual([{ type: 'duplicateRegion', region: second!.id }]);

    dispatched.length = 0;
    join(true);
    await choose({ region: second!.id });
    await press('Delete');
    expect([question(), dispatched]).toEqual([null, [{ type: 'deleteRegion', region: second!.id }]]);
  });

  it('a new section gets its name with one tap, at the bar where the panel was opened', async () => {
    const added: string[] = [];
    let isOpen = true;
    const panel = (bar: number) => createElement(NewSection, { bar, anchor: { x: 0, y: 0 }, onClose: () => (isOpen = false), onAdded: ({ name, start }: SectionSpan) => void added.push(`${name} ${start / BAR + 1}`) });
    await show(panel(15));
    expect(page().querySelector('h3')!.textContent).toBe('New section at bar 15');
    expect(names()).toEqual(['Intro', 'Verse', 'Chorus', 'Bridge', 'Break', 'Ending', 'Add', 'Section ends hereChorus stops before bar 15']);
    await press('Bridge');
    expect([isOpen, added]).toEqual([false, ['Bridge 15']]);
    expect(layout(rig.session)).toContain('Bridge 15 to 20');
  });
  it('a section can end without another one, which is offered only where one goes on', async () => {
    const added: unknown[] = [];
    const panel = (bar: number) => createElement(NewSection, { bar, anchor: { x: 0, y: 0 }, onClose: () => {}, onAdded: (span: SectionSpan) => void added.push(span) });
    await show(panel(15));
    await press('Section ends here');
    expect(layout(rig.session).slice(2, 5)).toEqual(['Chorus 13 to 14', '- 15 to 20', 'Verse 21 to 28']);
    expect(added).toEqual([]);
    await show(panel(17));
    expect(names().some((name) => name.startsWith('Section ends here'))).toBe(false);
  });

  it('a section can be renamed, begin elsewhere and lose its name, and the music stays', async () => {
    let isOpen = true;
    const verse = named(rig.session, 'Verse', 1);
    const music = JSON.stringify(rig.session.view.project.tracks);
    await show(createElement(RenameSection, { section: verse.id, anchor: { x: 0, y: 0 }, onClose: () => (isOpen = false) }));
    const pressed = () => buttons().filter((one) => one.getAttribute('aria-pressed') === 'true').map(nameOf);
    expect(pressed()).toEqual(['Verse']);
    await press('Bridge');
    expect(pressed()).toEqual(['Bridge']);
    expect(page().querySelector('output')!.textContent).toBe('21');
    // As the keyboard presses it, without a finger that could hold it.
    const more = Object.assign(new ShimEvent('click'), { detail: 0 });
    await act(async () => void buttons().find((one) => nameOf(one) === 'Starts at bar: more')!.dispatchEvent(more));
    expect(page().querySelector('output')!.textContent).toBe('22');
    expect(layout(rig.session).slice(2, 4)).toEqual(['Chorus 13 to 21', 'Bridge 22 to 28']);
    // It stays a bar away from its neighbours, and then the button is off.
    const less = () => buttons().find((one) => nameOf(one) === 'Starts at bar: less')!;
    expect(less().getAttribute('disabled')).toBeNull();
    await act(async () => studio.dispatch({ type: 'moveSection', section: verse.id, start: 0 }));
    expect(page().querySelector('output')!.textContent).toBe('14');
    expect(less().getAttribute('disabled')).not.toBeNull();
    expect(isOpen).toBe(true);
    await press('Remove name');
    expect(isOpen).toBe(false);
    expect(layout(rig.session).slice(2, 4)).toEqual(['Chorus 13 to 28', 'Chorus 29 to 36']);
    expect(JSON.stringify(rig.session.view.project.tracks)).toBe(music);
  });
  it('the panel for a section goes when Undo takes that away', async () => {
    rig.dispatch({ type: 'addSection', at: 14 * BAR, name: 'Solo' });
    const onClose = vi.fn();
    await show(createElement(RenameSection, { section: named(rig.session, 'Solo').id, anchor: { x: 0, y: 0 }, onClose }));
    expect(onClose).not.toHaveBeenCalled();
    await act(async () => studio.dispatch({ type: 'undo' }));
    expect(onClose).toHaveBeenCalled();
    expect(page().querySelector('h3')).toBeNull();
  });
});
