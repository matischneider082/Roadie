import { describe, expect, it } from 'vitest';
import lockFile from '../../../crates/rh-dsp/presets/lock.json';
import { buildDerivation, measurementToPatch, type SoundMeasurement } from '../src/core/measureProfile';
import type { Action, Patch, Project } from '../src/core/model';
import { SessionCore } from '../src/core/session';
import { searchCatalog, type CatalogHit, type InstrumentFamily } from '../src/ui/showroom/catalog';
import { finishOf } from '../src/ui/showroom/finishes';
import { GUITARS } from '../src/ui/showroom/guitars';
import { profileToHit } from '../src/ui/showroom/profiles';
import {
  answerTo, inUse, isOnTrack, isWired, nowOn, putOn, sharedSound, shelfOf, soundWith, takeBack, takenBack, takesAnAmp, whatItDoes,
  whyUnheard, type Deed,
} from '../src/ui/showroom/putOn';
import { coreModule, TestRig } from './support/core';

/** A real session, so that what is compared is what a track really gets. */
function stage(template: 'justPlay' | 'empty' | 'slowSoul' = 'justPlay', { session, dispatch } = alone()) {
  dispatch({ type: 'newProject', template });
  const catalog = session.catalog();
  return {
    catalog,
    get view() {
      return session.view;
    },
    dispatch,
  };
}
function alone() {
  const session = new SessionCore(coreModule);
  return { session, dispatch: (action: Action): void => void session.dispatch(action) };
}
type Stage = ReturnType<typeof stage>;

const armed = ({ view }: Stage) => view.project.tracks.find(({ id }) => id === view.armed);
const project = ({ view }: Stage): Project => structuredClone(view.project);
const gear = (kind: CatalogHit['kind'], id: string): CatalogHit => searchCatalog({ kind, id })[0]!;
const guitar = (id: string) => gear('instrument', id);
const wear = (on: Stage, preset: string) => on.dispatch({ type: 'setPreset', track: on.view.armed!, preset });
const all = searchCatalog({});
/** Keys with two voices, a guitar with an amp of its own, a bass, and drums. */
const TRACKS = ['velvet-room', 'soft-electric', 'molasses-bass', 'live-room-kit'];

const measured: SoundMeasurement = {
  durationSecs: 2, centroidHz: 1400, decayT60Secs: 2.1, attackMs: 6, peakDbfs: -6, rmsDbfs: -20,
  lowDb: -12, midDb: -10, highDb: -22, fundamentalHz: 110, nearestNote: 'A2', centsOff: 0,
} as SoundMeasurement;
const profile = (on: Stage, name = 'My tone') => {
  const basePatch = on.catalog.patches[0]!;
  const patch = measurementToPatch(measured, { basePatch, family: 'guitar', name, matchedRig: true });
  const look = finishOf({ name, color: [0.5, 0.4, 0.3], family: 'guitar', model: 'singleCut' });
  return profileToHit(buildDerivation(patch, measured, { name, maker: '', era: '', family: 'guitar', model: 'singleCut', finish: look }));
};

describe('what a piece of gear does to a track', () => {
  // One function answers for both, so nobody chooses by ear and gets another sound.
  it('gives the track exactly the sound that Audition plays, for all 102 things', () => {
    const on = stage();
    for (const sound of TRACKS) {
      for (const thing of [...all, profile(on)]) {
        wear(on, sound);
        const heard = soundWith(thing, armed(on)!.patch, on.catalog.patches);
        expect(heard, thing.id).not.toBeNull();
        putOn(on, thing);
        expect(armed(on)!.patch, `${thing.id} on ${sound}`).toEqual(heard);
      }
    }
  });

  it('takes the place of a guitar and leaves the amp, the pedals and the second voice of the track', () => {
    const on = stage();
    wear(on, 'soft-electric');
    const before = armed(on)!.patch;
    const flame = GUITARS[0]!;
    const sound = soundWith(guitar('singleCut'), before, on.catalog.patches)!;
    expect(sound).toMatchObject({ shape: before.shape, dirt: before.dirt, bypass: before.bypass, macros: before.macros });
    expect(sound.layers.slice(1)).toEqual(before.layers.slice(1));
    expect(sound.layers[0]!.voice).toEqual({ type: 'plucked', ...flame.voice });
    // Its own amplifier only when that was asked for.
    expect(soundWith(guitar('singleCut'), before, on.catalog.patches, { ownAmp: true })!.shape).toMatchObject(flame.rig);
  });

  it('brings a whole guitar to a track that is none, without the keys under it', () => {
    const on = stage();
    expect(armed(on)!.patch.layers).toHaveLength(2);
    for (const { id, rig, voice } of GUITARS) {
      const sound = soundWith(guitar(id), armed(on)!.patch, on.catalog.patches)!;
      expect(sound.layers.map((layer) => layer.voice), id).toEqual([{ type: 'plucked', ...voice }]);
      expect(sound.shape, id).toMatchObject(rig);
      expect(sound.category).toBe(id === 'studioBass' ? 'bass' : 'guitar');
      // The same as on a new track, so one audition is right for both answers.
      expect(sound).toEqual(soundWith(guitar(id), undefined, on.catalog.patches));
    }
  });

  // Play marks a sound by its id and shows its name and description. Left as they were, the keys stayed lit.
  it('calls the sound by the guitar, with a description that fits', () => {
    const on = stage();
    const factory = new Set(on.catalog.patches.map(({ id }) => id));
    for (const { id, name, specs } of GUITARS) {
      putOn(on, guitar(id));
      const { patch, name: called } = armed(on)!;
      expect([patch.name, called]).toEqual([name, name]);
      expect(patch.blurb).toBe(`${specs['Best for']}.`);
      expect(factory.has(patch.id), id).toBe(false);
      expect(patch.id).toMatch(/^[a-z0-9-]+$/);
    }
  });

  it('keeps the name a player gave the track', () => {
    const on = stage();
    on.dispatch({ type: 'renameTrack', track: on.view.armed!, name: 'Solo' });
    putOn(on, guitar('junior'));
    expect(armed(on)).toMatchObject({ name: 'Solo', patch: { name: "'61 Junior Soapbar" } });
  });
});

describe('a part of the rig without a track', () => {
  it('comes on a guitar with an amp and a cabinet, so that every one of them can be heard', () => {
    const { catalog } = stage();
    for (const thing of all.filter(({ kind }) => kind !== 'instrument')) {
      const sound = soundWith(thing, undefined, catalog.patches)!;
      expect(sound, thing.id).toMatchObject({ category: 'guitar', name: 'Soft Electric' });
      expect(whyUnheard(thing, sound, 'Track 1'), thing.id).toBeNull();
      // No recording to wait for either.
      expect(sound.layers.map(({ voice }) => voice.type)).toEqual(['plucked']);
    }
    const on = stage('empty');
    expect(answerTo(putOn(on, gear('mic', 'ribbon121')) as Deed)).toBe('Track 1 is new and has Soft Electric with Velvet 121 Ribbon.');
    expect(answerTo(putOn(stage('empty'), gear('amp', 'none')) as Deed)).toBe('Track 1 is new and has Soft Electric without an amp.');
  });
});

describe('taking it back', () => {
  it('brings back exactly what was there, for everything and every kind of track', () => {
    const on = stage();
    for (const sound of TRACKS) {
      for (const thing of [...all, profile(on)]) {
        wear(on, sound);
        const before = project(on);
        const deed = putOn(on, thing) as Deed | null;
        // What is on already changes nothing, and nothing is there to take back.
        if (deed) expect(takeBack(on, deed), thing.id).toBe(true);
        expect(on.view.project, `${thing.id} on ${sound}`).toEqual(before);
      }
    }
  });

  it('removes a track that was added, however many steps that took', () => {
    for (const template of ['empty', 'slowSoul'] as const) {
      for (const thing of [guitar('singleCut'), guitar('concertGrand'), gear('amp', 'stack'), profile(stage())]) {
        const on = stage(template);
        const before = project(on);
        const deed = putOn(on, thing, { newTrack: true }) as Deed;
        expect(on.view.project.tracks).toHaveLength(before.tracks.length + 1);
        expect(armed(on)!.patch).toEqual(soundWith(thing, undefined, on.catalog.patches));
        expect(armed(on)!.name).toBe(armed(on)!.patch.name);
        expect(takeBack(on, deed)).toBe(true);
        expect(on.view.project.tracks).toEqual(before.tracks);
      }
    }
  });

  // Undo takes back the last thing, whatever it was. Later work must not go in place of the guitar.
  it('is over as soon as the song has changed in another way', () => {
    const on = stage();
    const deed = putOn(on, guitar('archtop')) as Deed;
    on.dispatch({ type: 'setTempo', bpm: 91 });
    const changed = project(on);
    expect(takeBack(on, deed)).toBe(false);
    expect(on.view.project).toEqual(changed);
  });

  // Undo then takes back the pass that was played, not the guitar.
  it('is not offered while a take is recorded, and a new track does not take the one that is played', () => {
    const rig = new TestRig();
    const on = stage('justPlay', { session: rig.session, dispatch: (action) => rig.dispatch(action) });
    rig.dispatch({ type: 'recordOnFirstNote' });
    rig.run(0.1);
    rig.engine.core.fn.rh_engine_touch_on(rig.engine.handle, 1, 60, 100, 0);
    rig.run(0.2);
    expect(on.view.recording).not.toBeNull();
    const played = armed(on)!;
    const deed = putOn(on, guitar('archtop'), { newTrack: true }) as Deed;
    expect(on.view.project.tracks.map(({ patch }) => patch.name)).toEqual(['Velvet Room', "'56 Jazz Archtop Hollowbody"]);
    expect(armed(on)).toEqual(played);
    expect(takeBack(on, deed)).toBe(false);
    expect(on.view.project.tracks).toHaveLength(2);
  });

  it('says why there is no new track in a full song, and changes nothing', () => {
    const on = stage();
    while (on.view.project.tracks.length < 16) on.dispatch({ type: 'addTrack', preset: 'velvet-room' });
    const before = project(on);
    expect(putOn(on, guitar('archtop'), { newTrack: true })).toEqual({ refused: 'A song can hold 16 tracks. Delete one to make room.' });
    expect(on.view.project).toEqual(before);
  });
});

describe('what is on the track', () => {
  it('knows everything it put on, and nothing beside it', () => {
    const on = stage();
    for (const thing of all) {
      wear(on, 'velvet-room');
      if (thing.kind === 'cab' && thing.id === 'direct') continue;
      putOn(on, thing);
      const { patch } = armed(on)!;
      expect(isOnTrack(thing, patch, on.catalog.patches), thing.id).toBe(true);
      const beside = all.filter((other) => other.kind === thing.kind && other !== thing && isOnTrack(other, patch, on.catalog.patches));
      const given = soundWith(thing, undefined, on.catalog.patches)!.id;
      const fits = (other: CatalogHit) =>
        thing.kind === 'instrument'
          ? soundWith(other, undefined, on.catalog.patches)!.id === given
          : thing.kind === 'fx' && other.kind === 'fx' && other.group !== thing.group;
      expect(beside.every(fits), thing.id).toBe(true);
    }
  });

  it('does not call an amp or a pedal on that is switched off', () => {
    const on = stage();
    const { patch } = armed(on)!;
    expect(isOnTrack(gear('amp', 'suitcase'), patch, on.catalog.patches)).toBe(true);
    expect(isOnTrack(gear('amp', 'suitcase'), { ...patch, bypass: { ...patch.bypass, amp: true } }, on.catalog.patches)).toBe(false);
  });

  it('opens at the shelf of the sound on the track', () => {
    const { catalog } = stage();
    const sound = (id: string) => catalog.patches.find((patch) => patch.id === id)!;
    expect(shelfOf(sound('velvet-room'), catalog.patches)).toBe('keyboard');
    expect(shelfOf(sound('molasses-bass'), catalog.patches)).toBe('bass');
    expect(shelfOf(sound('streetlight-trumpet'), catalog.patches)).toBe('trumpet');
    expect(shelfOf(sound('live-room-kit'), catalog.patches)).toBe('drums');
    expect(shelfOf(sound('soft-electric'), catalog.patches)).toBe('guitar');
    expect(shelfOf(soundWith(guitar('studioBass'), undefined, catalog.patches)!, catalog.patches)).toBe('guitar');
    expect(shelfOf(undefined, catalog.patches)).toBe('guitar');
  });
});

describe('the thing that a shelf opens at', () => {
  const shelf = (kind: CatalogHit['kind'], family?: InstrumentFamily) => searchCatalog({ kind, family });
  it('is the one on the track', () => {
    const on = stage();
    const first = (items: readonly CatalogHit[]) => inUse(items, armed(on)?.patch, on.catalog.patches)?.id;
    expect(first(shelf('amp'))).toBe('suitcase');
    expect(first(shelf('cab'))).toBe('matched');
    expect(first(shelf('mic'))).toBe('dynamic57');
    expect(first(shelf('instrument', 'keyboard'))).toBe('tineStageEp');
    // Of all effects the first that can be heard.
    expect(shelf('fx').some((fx) => fx.id === first(shelf('fx')))).toBe(true);
    expect(first(shelf('instrument', 'guitar'))).toBeUndefined();
    putOn(on, guitar('junior'));
    expect(first(shelf('instrument', 'guitar'))).toBe('junior');
    expect(first(shelf('instrument', 'keyboard'))).toBeUndefined();
    const mine = [profile(on, 'One'), profile(on, 'Two')];
    putOn(on, mine[1]!);
    expect(first(mine)).toBe(mine[1]!.id);
  });

  it('is still the same after somebody turned its sliders or switched it off', () => {
    const on = stage();
    const { patch, id: track } = armed(on)!;
    const macros = patch.macros.map((value, i) => (i ? value : value / 2)) as Patch['macros'];
    on.dispatch({ type: 'setSound', track, patch: { ...patch, macros, bypass: { ...patch.bypass, amp: true } } });
    const first = (items: readonly CatalogHit[]) => inUse(items, armed(on)!.patch, on.catalog.patches)?.id;
    expect(first(shelf('instrument', 'keyboard'))).toBe('tineStageEp');
    expect(first(shelf('amp'))).toBe('suitcase');
  });

  it('is nothing without a track', () => expect(inUse(shelf('amp'), undefined, stage().catalog.patches)).toBeUndefined());
});

describe('the amp of a guitar', () => {
  it('can be chosen where the track has one for it, and comes along everywhere else', () => {
    const on = stage();
    const asks = (id: string) => takesAnAmp(guitar(id), armed(on)?.patch);
    expect(asks('singleCut')).toBe(false);
    wear(on, 'soft-electric');
    expect(asks('singleCut')).toBe(true);
    expect(asks('studioBass')).toBe(false);
    expect(takesAnAmp(gear('amp', 'stack'), armed(on)!.patch)).toBe(false);
    wear(on, 'molasses-bass');
    expect(asks('studioBass')).toBe(true);
    expect(takesAnAmp(guitar('singleCut'), undefined)).toBe(false);
  });
});

describe('a sound that several cards give', () => {
  it('is named on each of them, with the others', () => {
    const { catalog } = stage();
    const words = (id: string) => sharedSound(guitar(id), catalog.patches);
    expect(words('splitCoilBass')).toBe('In Roadie this is the sound Molasses Bass. Harbour Offset Bass and Subway Active Five give the same one.');
    expect(words('duskViola')).toBe('In Roadie this is the sound Silver Screen Strings. Amber Parlour Violin gives the same one.');
    expect(words('hearthCello')).toBe('In Roadie this is the sound Amber Cello.');
    // A guitar from the wall is a sound of its own.
    for (const { id } of GUITARS) expect(words(id)).toBeNull();
    expect(sharedSound(gear('amp', 'stack'), catalog.patches)).toBeNull();
  });

  // The lockfile is what the numbers on a card are read from.
  it('is the sound whose measurements the card shows', () => {
    const { catalog } = stage();
    const locked = new Set(lockFile.derivations.map(({ id }) => id));
    for (const card of all.filter(({ kind, id }) => kind === 'instrument' && !GUITARS.some((one) => one.id === id))) {
      const sound = soundWith(card, undefined, catalog.patches)!;
      expect(catalog.patches).toContainEqual(sound);
      expect(locked.has(sound.id), card.id).toBe(true);
    }
  });
});

describe('a microphone', () => {
  it('has something to pick up only with a cabinet in front of it', () => {
    const on = stage();
    const ribbon = gear('mic', 'ribbon121');
    const { patch } = armed(on)!;
    const straight: Patch = { ...patch, shape: { ...patch.shape, amp: 'none', cab: 'matched' } };
    expect(whyUnheard(ribbon, patch, 'Track 1')).toBeNull();
    expect(whyUnheard(ribbon, straight, 'Track 1')).toBe('Track 1 has no cabinet, so a microphone changes nothing.');
    expect(whyUnheard(ribbon, { ...straight, shape: { ...straight.shape, amp: 'tape' } }, 'Track 1')).not.toBeNull();
    expect(whyUnheard(ribbon, { ...straight, shape: { ...straight.shape, cab: 'combo1x8' } }, 'Track 1')).toBeNull();
    expect(isOnTrack(gear('mic', straight.shape.mic), straight, on.catalog.patches)).toBe(false);
    expect(whyUnheard(gear('amp', 'stack'), straight, 'Track 1')).toBeNull();
  });
});

describe('a measured sound', () => {
  it('is kept in My sounds once, however often it is put on', () => {
    const on = stage();
    const mine = profile(on);
    putOn(on, mine);
    wear(on, 'velvet-room');
    putOn(on, mine);
    expect(on.view.mySounds.map(({ name }) => name)).toEqual(['My tone']);
    // So that Play can show which of the sounds there is on.
    expect(on.view.mySounds[0]!.id).toBe(armed(on)!.patch.id);
  });

  it('is there under one name, and says that it is there', () => {
    const on = stage();
    on.dispatch({ type: 'saveSound', patch: { ...armed(on)!.patch, id: '', name: 'My tone' } });
    const deed = putOn(on, profile(on)) as Deed;
    expect(on.view.mySounds.map(({ name }) => name)).toEqual(['My tone', 'My tone 2']);
    expect(armed(on)!.patch).toMatchObject({ id: on.view.mySounds[1]!.id, name: 'My tone 2' });
    expect(answerTo(deed)).toBe('Track 1 has My tone 2 now, in place of My tone. It is in My sounds too.');
    takeBack(on, deed);
    expect(answerTo(putOn(on, profile(on)) as Deed)).toBe('Track 1 has My tone 2 now, in place of My tone.');
  });
});

describe('the words', () => {
  const say = (on: Stage, thing: CatalogHit) => whatItDoes(thing, on.view.project.tracks, armed(on), on.catalog.patches);
  const done = (on: Stage, thing: CatalogHit, options = {}) => putOn(on, thing, options) as Deed;

  it('name the track, what it has now, and what becomes of it', () => {
    const on = stage();
    expect(say(on, guitar('singleCut'))).toEqual({
      line: 'Track 1 has Velvet Room now, a keys sound. This puts a guitar in its place.',
      button: 'Put on track 1',
      other: 'Add it on a new track',
    });
    expect(say(on, guitar('concertGrand'))).toEqual({ line: 'Track 1 has Velvet Room now.', button: 'Put on track 1' });
    expect(say(on, gear('amp', 'stack'))).toEqual({ line: 'Track 1 has Suitcase now.', button: 'Put on track 1' });
    expect(say(on, gear('amp', 'none'))).toEqual({ line: 'Track 1 has Suitcase now.', button: 'Take the amp off track 1' });
    expect(say(on, gear('fx', 'fuzz'))).toEqual({ line: 'Track 1 has no drive pedal now.', button: 'Put on track 1' });
    expect(say(on, gear('amp', 'suitcase'))).toEqual({ line: 'Track 1 has Suitcase now.', button: 'On track 1 now', on: true });
    on.dispatch({ type: 'renameTrack', track: on.view.armed!, name: 'Solo' });
    expect(say(on, gear('amp', 'stack'))).toEqual({ line: 'The track Solo has Suitcase now.', button: 'Put on Solo' });
    on.dispatch({ type: 'renameTrack', track: on.view.armed!, name: 'The long one from the second evening' });
    expect(say(on, gear('amp', 'stack')).button).toBe('Put on The long one from the s…');
  });

  // Not only a guitar can take the place of something quite different.
  it('say so whenever another kind of sound comes, and offer a track beside it', () => {
    const on = stage();
    expect(say(on, guitar('mapleStudioKit'))).toEqual({
      line: 'Track 1 has Velvet Room now, a keys sound. This puts drums in its place.',
      button: 'Put on track 1',
      other: 'Add it on a new track',
    });
    expect(say(on, guitar('tonewheelOrgan'))).toEqual({ line: 'Track 1 has Velvet Room now.', button: 'Put on track 1' });
    wear(on, 'soft-electric');
    expect(say(on, guitar('singleCut'))).toEqual({ line: 'Track 1 has Soft Electric now.', button: 'Put on track 1' });
    expect(say(on, guitar('studioBass')).line).toBe('Track 1 has Soft Electric now, a guitar sound. This puts a bass in its place.');
  });

  it('tell a sound that was changed from the one on the card', () => {
    const on = stage();
    putOn(on, guitar('concertGrand'));
    on.dispatch({ type: 'setMacro', track: on.view.armed!, index: 0, value: 0.91 });
    expect(say(on, guitar('concertGrand'))).toEqual({
      line: 'Track 1 has Winter Garden now, changed. This brings back the original.',
      button: 'Put on track 1',
    });
    const put = done(on, guitar('concertGrand'));
    expect([answerTo(put), takenBack(put)]).toEqual([
      'Track 1 has Winter Garden now, as it came.',
      'Track 1 has Winter Garden again, as it was.',
    ]);
  });

  it('tell an amp that is switched off, and how it is wired', () => {
    const on = stage();
    const { patch, id } = armed(on)!;
    on.dispatch({ type: 'setSound', track: id, patch: { ...patch, bypass: { ...patch.bypass, amp: true } } });
    expect(say(on, gear('amp', 'suitcase'))).toEqual({ line: 'Track 1 has Suitcase now, switched off.', button: 'Put on track 1' });
    const lit = done(on, gear('amp', 'suitcase'));
    expect([answerTo(lit), takenBack(lit)]).toEqual(['Track 1 has Suitcase now, switched on.', 'Track 1 has Suitcase again, as it was.']);
    const wired = done(on, gear('amp', 'stack'), { mod: 'hotRod' });
    expect(armed(on)!.patch.shape).toMatchObject({ amp: 'stack', ampMod: 'hotRod' });
    expect(answerTo(wired)).toBe('Track 1 has Stack (Hot rod) now, in place of Suitcase.');
    // Without a wish the wiring of the track stays.
    expect(say(on, gear('amp', 'stack'))).toMatchObject({ on: true });
    expect(whatItDoes(gear('amp', 'stack'), on.view.project.tracks, armed(on), on.catalog.patches, { mod: 'stock' })).toEqual({
      line: 'Track 1 has Stack (Hot rod) now.',
      button: 'Put on track 1',
    });
  });

  it('says nothing about the wiring of what has none', () => {
    const on = stage();
    done(on, gear('amp', 'stack'), { mod: 'hotRod' });
    expect(['stack', 'suitcase', 'acoustic', 'tape', 'none'].map((id) => isWired(gear('amp', id)))).toEqual([true, true, true, false, false]);
    expect(isWired(gear('fx', 'fuzz'))).toBe(false);
    const tape = gear('amp', 'tape');
    expect(soundWith(tape, armed(on)!.patch, on.catalog.patches, { mod: 'preampBoost' })).toEqual(soundWith(tape, armed(on)!.patch, on.catalog.patches));
    expect(answerTo(done(on, tape))).toBe(`Track 1 has ${tape.name} now, in place of Stack (Hot rod).`);
  });

  it('say whose amp a guitar comes with', () => {
    const on = stage();
    wear(on, 'soft-electric');
    const mine = { ownAmp: true };
    const put = done(on, guitar('singleCut'), mine);
    expect(answerTo(put)).toBe("Track 1 has '59 Flame Sunburst Single-Cut with its own amp now, in place of Soft Electric.");
    expect(armed(on)!.patch.shape).toMatchObject(GUITARS[0]!.rig);
    putOn(on, gear('amp', 'radio'));
    expect(whatItDoes(guitar('singleCut'), on.view.project.tracks, armed(on), on.catalog.patches, mine).line).toBe(
      "Track 1 has '59 Flame Sunburst Single-Cut now. This brings its own amp too.",
    );
    expect(answerTo(done(on, guitar('singleCut'), mine))).toBe("Track 1 has '59 Flame Sunburst Single-Cut with its own amp now.");
  });

  it('send a microphone to the cabinets first', () => {
    const on = stage();
    putOn(on, gear('amp', 'none'));
    expect(say(on, gear('mic', 'ribbon121'))).toEqual({
      line: 'Track 1 has no cabinet, so a microphone changes nothing.',
      button: 'Choose a cabinet',
      first: 'cab',
    });
    putOn(on, gear('cab', 'combo1x8'));
    expect(say(on, gear('mic', 'ribbon121'))).toEqual({ line: 'Track 1 has Grille 57 Dynamic now.', button: 'Put on track 1' });
    expect(say(on, gear('cab', 'direct'))).toMatchObject({ button: 'Take the cabinet off track 1' });
  });

  it('say that recorded notes will be played by something else', () => {
    const on = stage('slowSoul');
    const strings = on.view.project.tracks.find((track) => track.regions.length > 0 && track.patch.category === 'pads')
      ?? on.view.project.tracks.find((track) => track.regions.length > 0 && track.patch.category !== 'guitar')!;
    on.dispatch({ type: 'armTrack', track: strings.id });
    expect(say(on, guitar('singleCut')).line).toMatch(/This puts a guitar in its place, and that plays the notes on it\.$/);
  });

  it('offer a track where there is none', () => {
    const on = stage('empty');
    const line = 'This song has no track yet.';
    expect(say(on, guitar('singleCut'))).toEqual({ line, button: 'Add a track with this guitar' });
    expect(say(on, guitar('splitCoilBass'))).toEqual({ line, button: 'Add a track with this bass' });
    expect(say(on, guitar('concertGrand'))).toEqual({ line, button: 'Add a track with this instrument' });
    expect(say(on, gear('amp', 'stack'))).toEqual({ line, button: 'Add a guitar track with this amp' });
    expect(say(on, profile(on))).toEqual({ line, button: 'Add a track with this sound' });
    expect(say(on, gear('amp', 'none'))).toEqual({ line, button: 'Add a guitar track without an amp' });
  });

  it('answer with what the track has and what it had, and once more when it is taken back', () => {
    const on = stage();
    const put = done(on, guitar('singleCut'));
    expect(answerTo(put)).toBe("Track 1 has '59 Flame Sunburst Single-Cut now, in place of Velvet Room.");
    expect(takenBack(put)).toBe('Track 1 has Velvet Room again.');
    takeBack(on, put);
    expect(answerTo(done(on, gear('amp', 'stack')))).toBe('Track 1 has Stack now, in place of Suitcase.');
    expect(answerTo(done(on, gear('amp', 'none')))).toBe('Track 1 has no amp now. It had Stack.');
    const fuzz = done(on, gear('fx', 'fuzz'));
    expect([answerTo(fuzz), takenBack(fuzz)]).toEqual(['Track 1 has Velour Fuzz now.', 'Velour Fuzz is off track 1 again.']);
    const added = done(on, guitar('concertGrand'), { newTrack: true });
    expect([answerTo(added), takenBack(added)]).toEqual(['Track 2 is new and has Winter Garden.', 'Track 2 is gone again.']);
  });

  it('call what is in the place of a unit by the name on its card', () => {
    const on = stage();
    const { patch } = armed(on)!;
    expect(nowOn(gear('cab', 'direct'), patch)).toBe('House Pairing');
    expect(nowOn(gear('mic', 'roomMic'), patch)).toBe('Grille 57 Dynamic');
    expect(nowOn(gear('amp', 'none'), { ...patch, shape: { ...patch.shape, amp: 'none' } })).toBeNull();
  });
});
