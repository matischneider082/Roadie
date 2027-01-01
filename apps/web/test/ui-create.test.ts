/** Writing a song from the Create view: what is opened, what is kept, and what is asked first. */
import { afterEach, describe, expect, test, vi } from 'vitest';
import type { Brief } from '../src/core/compose';
import { Studio } from '../src/core/studio';
import {
  bringBack, bringChoicesBack, chosen, choose, choosePlayer, chooseSound, dropChoices, earlier, inWords, takeIdea, tell, wishOf,
} from '../src/ui/create/choices';
import { COVERS, coverOf, description, EXAMPLE, IDEAS, lastMade, losesWork, nextTake, takeOf, trackToPlay } from '../src/ui/create/state';
import { FakeContext, fakeBrowser, FakeMidi, settle } from './support/browser';

let studio: Studio | undefined;
async function open(): Promise<Studio> {
  fakeBrowser(new FakeMidi());
  studio = await Studio.create();
  await settle();
  return studio;
}
afterEach(async () => {
  await studio?.dispose();
  studio = undefined;
  vi.unstubAllGlobals();
  description.set('');
  dropChoices();
  earlier.set(null);
  lastMade.set(null);
});
const wish = (words: string): Brief => studio!.understand(words)!.brief;

describe('a song that was asked for', () => {
  test('opens as real tracks, plays, and is kept with the others', async () => {
    const studio = await open();
    studio.dispatch({ type: 'renameProject', name: 'My own idea' });
    const before = studio.currentSong;
    expect(await studio.create(wish('Lo-fi for a rainy night at 78 bpm with trumpet'))).toBe(true);
    const { project } = studio.view;
    expect([project.name, project.tempo]).toEqual(['Lo-fi for a rainy night at 78 bpm with trumpet', 78]);
    expect(project.tracks.map(({ patch }) => patch.category).sort()).toEqual(['bass', 'drums', 'keys', 'leads', 'pads']);
    expect(project.tracks.flatMap(({ regions }) => regions.map(({ name }) => name))).toContain('Chorus');

    studio.dispatch({ type: 'playStop' });
    await vi.waitFor(() => expect(studio.audio.state).toBe('running'));
    await settle();
    expect(await FakeContext.last.render(2)).toBeGreaterThan(0.01);

    await vi.waitFor(async () => {
      const saved = await studio.listSaved();
      expect(saved.map(({ id }) => id)).toEqual(expect.arrayContaining([before, studio.currentSong]));
    }, 3000);
  });

  test('never replaces a song while it is being recorded', async () => {
    const studio = await open();
    await studio.start();
    await settle();
    studio.dispatch({ type: 'toggleRecord' });
    await settle(2);
    await FakeContext.last.render(4);
    await vi.waitFor(() => expect(studio.view.recording).not.toBeNull());
    const { name } = studio.view.project;
    expect(await studio.create(wish('house'))).toBe(false);
    expect(studio.view.project.name).toBe(name);
  });

  test('is only asked about when there is something to lose', async () => {
    const studio = await open();
    expect(losesWork(studio.view)).toBe(false);
    await studio.create(wish('house'));
    expect(losesWork(studio.view)).toBe(false);
    studio.dispatch({ type: 'setTempo', bpm: 99 });
    expect(losesWork(studio.view)).toBe(true);
  });

  test('has another take, with a name that tells them apart', async () => {
    const studio = await open();
    const first = wish('house');
    const second = nextTake(first);
    expect([second.name, nextTake(second).name]).toEqual(['House, take 2', 'House, take 3']);
    await studio.create(first);
    const notes = JSON.stringify(studio.view.project.tracks.map(({ regions }) => regions.map((r) => r.notes)));
    await studio.create(second);
    expect(JSON.stringify(studio.view.project.tracks.map(({ regions }) => regions.map((r) => r.notes)))).not.toBe(notes);
  });

  test('is another take as well when the same wish is sent once more, and keeps its notes when the wish has changed', async () => {
    await open();
    const house = wish('house');
    expect(takeOf(house)).toEqual(house);
    lastMade.set({ song: 'a', asked: house, brief: house });
    expect(takeOf(wish('house'))).toEqual(nextTake(house));
    // Whatever song is open by now.
    lastMade.set({ song: null, asked: house, brief: nextTake(house) });
    expect(takeOf(wish('house')).name).toBe('House, take 3');
    for (const words of ['house at 130 bpm', 'house without bass', 'deep house']) expect(takeOf(wish(words)), words).toEqual(wish(words));
    expect(takeOf({ ...house, tempo: 131 }).seed).toBe(house.seed);
  });
});

describe('the form', () => {
  /** What Create would make of these words now. */
  const wanted = (words: string): Brief => wishOf(tell(studio!, words)!, chosen.get());

  test('keeps what was chosen by hand when the words change, and takes the rest from them', async () => {
    const studio = await open();
    const told = tell(studio, 'Slow blues in E')!;
    expect(wanted('Slow blues in E')).toEqual(wish('Slow blues in E'));
    choose(told, 'style', 'reggae');
    choose(told, 'tempo', 112);
    choosePlayer(told, 'lead', false);
    expect(wanted('Slow blues in E, soft')).toMatchObject({ name: 'Slow blues in E, soft', style: 'reggae', tempo: 112, root: 4, minor: false });
    const next = wanted('Sad country in D with a flute');
    expect(next).toMatchObject({ name: 'Sad country in D with a flute', style: 'reggae', tempo: 112, root: 2, minor: true });
    expect(next.parts).not.toContain('lead');
    dropChoices();
    expect(wanted('Sad country in D with a flute')).toEqual(wish('Sad country in D with a flute'));
  });

  test('another style brings its own tempo, mode and players, but only where nobody chose any', async () => {
    const studio = await open();
    const told = tell(studio, 'Heavy metal')!;
    choose(told, 'style', 'ambient');
    const { tempo: [slow, fast], minor, parts } = studio.styles().find(({ id }) => id === 'ambient')!;
    expect(wanted('Heavy metal')).toMatchObject({ style: 'ambient', tempo: Math.round((slow + fast) / 2), minor });
    expect(wanted('Heavy metal').parts.toSorted()).toEqual(parts.toSorted());

    choose(told, 'root', 4);
    choose(told, 'minor', !minor);
    choose(told, 'tempo', 99);
    choosePlayer(told, 'drums', true);
    chooseSound(told, 'bass', 'grinder-bass');
    for (const style of ['house', 'reggae', 'ambient']) {
      choose(told, 'style', style);
      const brief = wanted('Heavy metal');
      expect(brief).toMatchObject({ style, root: 4, minor: !minor, tempo: 99, sounds: { bass: 'grinder-bass' } });
      expect(brief.parts).toContain('drums');
    }
  });

  test('does not take for a choice what the words say anyway', async () => {
    const studio = await open();
    const told = tell(studio, 'Slow blues in E')!;
    const { tempo, parts } = told.brief;
    for (const bpm of [tempo + 20, tempo]) choose(told, 'tempo', bpm);
    for (const style of ['reggae', 'blues']) choose(told, 'style', style);
    for (const plays of [!parts.includes('pad'), parts.includes('pad')]) choosePlayer(told, 'pad', plays);
    for (const sound of ['grinder-bass', '']) chooseSound(told, 'bass', sound);
    expect(wanted('Fast house')).toEqual(wish('Fast house'));
    expect(inWords(chosen.get(), wanted('Fast house'), studio.styles(), studio.catalog.patches)).toEqual([]);
  });

  test('says in words what was chosen', async () => {
    const studio = await open();
    const told = tell(studio, 'pop')!;
    choose(told, 'name', 'Sunday');
    choose(told, 'style', 'reggae');
    choose(told, 'root', 3);
    choose(told, 'tempo', 77);
    choose(told, 'length', 'loop');
    choosePlayer(told, 'pad', false);
    choosePlayer(told, 'lead', true);
    chooseSound(told, 'lead', 'reed-harp');
    const { name } = studio.catalog.patches.find(({ id }) => id === 'reed-harp')!;
    const said = inWords(chosen.get(), wanted('pop'), studio.styles(), studio.catalog.patches);
    expect(said).toEqual(expect.arrayContaining(['Called Sunday', 'Reggae', 'D# / Eb minor', '77 bpm', 'Loop, 8 bars', 'No pad', `Lead: ${name}`]));
  });

  test('names a song after its style and key when there are no words, whatever was chosen', async () => {
    const studio = await open();
    const told = tell(studio, ' ')!;
    choose(told, 'style', 'reggae');
    choose(told, 'root', 3);
    expect(await studio.create(wanted(' '))).toBe(true);
    expect(studio.view.project.name).toBe('Reggae in Eb minor');
  });

  test('gives back the words and choices that an idea took the place of', async () => {
    const studio = await open();
    description.set('A song for my sister');
    choose(tell(studio, description.get())!, 'tempo', 112);
    const mine = chosen.get();
    takeIdea(IDEAS[1]!);
    expect(wanted(description.get())).toEqual(wish(IDEAS[1]!));
    // The second idea takes the place of the first, which is still in the list.
    takeIdea(IDEAS[2]!);
    bringBack();
    expect([description.get(), chosen.get(), earlier.get()]).toEqual(['A song for my sister', mine, null]);

    // Choices alone come back to the words of that moment.
    dropChoices();
    description.set('A song for my brother');
    bringBack();
    expect([description.get(), chosen.get()]).toEqual(['A song for my brother', mine]);
  });

  test('still has the words when choices are dropped after an idea', async () => {
    const studio = await open();
    description.set('A song for my sister');
    takeIdea(IDEAS[1]!);
    choose(tell(studio, description.get())!, 'tempo', 112);
    const mine = chosen.get();
    dropChoices();
    // The form with the fields gives back what is chosen there, and leaves the words alone.
    bringChoicesBack();
    expect([description.get(), chosen.get()]).toEqual([IDEAS[1], mine]);
    dropChoices();
    bringBack();
    expect([description.get(), chosen.get()]).toEqual(['A song for my sister', mine]);
  });

  test('has nothing to give back when nothing was there', async () => {
    await open();
    takeIdea(IDEAS[0]!);
    expect(earlier.get()).toBeNull();
    description.set('');
    dropChoices();
    expect(earlier.get()).toBeNull();
  });

  test('gives the chords or the tune to play along on', async () => {
    const studio = await open();
    await studio.create(wish('house'));
    const { project } = studio.view;
    expect(['drums', 'bass']).not.toContain(project.tracks.find(({ id }) => id === trackToPlay(project))!.patch.category);
  });

  test('every idea it suggests is understood', async () => {
    const studio = await open();
    for (const idea of [EXAMPLE, ...IDEAS]) {
      const { heard, missing } = studio.understand(idea)!;
      expect(heard.length, idea).toBeGreaterThan(1);
      expect(missing, idea).toEqual([]);
    }
  });
});

test('a song always has the same cover', () => {
  expect(coverOf('a-song')).toBe(coverOf('a-song'));
  const covers = new Set(Array.from({ length: 60 }, (_, i) => coverOf(`song ${i}`)));
  expect(covers.size).toBe(COVERS);
});
