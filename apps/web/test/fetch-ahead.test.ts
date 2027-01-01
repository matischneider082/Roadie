/** Which recordings are on their way before anybody asks for them: those of the sounds that the arrows beside the name bring. */
import { afterEach, expect, it, vi } from 'vitest';
import { Instruments } from '../src/core/instruments';
import type { Patch } from '../src/core/model';
import { Studio } from '../src/core/studio';
import { recordingsIn, soundAfter, type Shown } from '../src/ui/play/shelves';
import { fakeBrowser, settle } from './support/browser';

let studio: Studio;
afterEach(async () => {
  await studio?.dispose();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

it('has those of the next and the previous sound fetched, wherever it stands on its shelf', async () => {
  fakeBrowser();
  const need = vi.spyOn(Instruments.prototype, 'need');
  studio = await Studio.create();
  await settle();
  const { catalog } = studio;
  const choose = (preset: string) => studio.dispatch({ type: 'setPreset', track: studio.view.armed!, preset });
  /** What was fetched for a sound beside what the song itself needs, and what the two arrows would bring. */
  const compare = (sound: Patch, open: Shown | null) => {
    const { mySounds, project } = studio.view;
    const all = [...catalog.patches, ...mySounds];
    const beside = ([1, -1] as const).map((step) => all.find(({ id }) => id === soundAfter(sound, step, open, { catalog, mySounds }))!);
    const wanted = new Set([...project.tracks.map(({ patch }) => patch), ...beside].flatMap(recordingsIn));
    return [new Set(need.mock.lastCall![0]), wanted];
  };
  for (const sound of catalog.patches) {
    choose(sound.id);
    const [fetched, wanted] = compare(sound, null);
    expect(fetched, sound.name).toEqual(wanted);
  }

  // One that the player kept has the others of them beside it, whatever kind they are.
  const recorded = catalog.patches.filter((sound) => recordingsIn(sound).length > 0);
  for (const sound of [recorded[0]!, recorded.at(-1)!, recorded[Math.floor(recorded.length / 2)]!]) studio.dispatch({ type: 'saveSound', patch: sound });
  const own = studio.view.mySounds;
  expect(own).toHaveLength(3);
  for (const sound of own) {
    choose(sound.id);
    const [fetched, wanted] = compare(sound, { shelf: 'mine', sounds: own.map(({ id }) => id) });
    expect(fetched, sound.name).toEqual(wanted);
  }
});
