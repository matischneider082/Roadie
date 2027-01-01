/** Which recordings are on their way before anybody asks for them: those of the sounds that the arrows beside the name bring. */
import { afterEach, expect, it, vi } from 'vitest';
import { Instruments } from '../src/core/instruments';
import type { Patch } from '../src/core/model';
import { Studio } from '../src/core/studio';
import { recordingsIn, soundAfter, stationRows, type Shown } from '../src/ui/play/shelves';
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
    const beside = ([1, -1] as const).map((step) => all.find(({ id }) => id === soundAfter(sound, step, open, { catalog }))!);
    const wanted = new Set([...project.tracks.map(({ patch }) => patch), ...beside].flatMap(recordingsIn));
    return [new Set(need.mock.lastCall![0]), wanted];
  };
  for (const sound of catalog.patches) {
    choose(sound.id);
    const [fetched, wanted] = compare(sound, null);
    expect(fetched, sound.name).toEqual(wanted);
  }

  // My sounds and a station are gone round while they are open, whatever kinds lie there.
  const recorded = catalog.patches.filter((sound) => recordingsIn(sound).length > 0);
  const some = [0, 0.25, 0.5, 0.75].map((share) => recorded[Math.floor(recorded.length * share)]!);
  for (const sound of some) studio.dispatch({ type: 'saveSound', patch: sound });
  const own = studio.view.mySounds;
  expect(own).toHaveLength(4);
  const lately = [recorded.at(-1)!, recorded[5]!];
  const open: Shown[] = [
    { shelf: 'mine', sounds: [...own, ...lately].map(({ id }) => id) },
    ...stationRows(catalog).map(({ sounds }): Shown => ({ shelf: 'along', sounds: sounds.map(({ patch }) => patch.id) })),
  ];
  for (const shown of open) {
    studio.goRound(shown.sounds);
    for (const id of shown.sounds) {
      choose(id);
      const [fetched, wanted] = compare([...own, ...catalog.patches].find((sound) => sound.id === id)!, shown);
      expect(fetched, id).toEqual(wanted);
    }
  }

  // The same sound plays on, and another shelf is opened.
  for (const shown of [null, open[0]!, null]) {
    choose(own[1]!.id);
    studio.goRound(shown?.sounds ?? null);
    const [fetched, wanted] = compare(own[1]!, shown);
    expect(fetched, shown?.shelf).toEqual(wanted);
  }
});
