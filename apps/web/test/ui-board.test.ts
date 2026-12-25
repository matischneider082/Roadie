/** The pedalboard: what its knobs, switches and menus do to a real session. */
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Patch, SessionView } from '../src/core/model';
import { SessionCore } from '../src/core/session';
import type { AmpKind } from '../src/core/types/AmpKind';
import type { Bypass } from '../src/core/types/Bypass';
import { AMPS, DIRTS, kindOf, MOTIONS } from '../src/ui/board/kinds';
import { heat, MACRO, PEDALS, pressed, switchedOff, withAmp, withDirt, withMotion } from '../src/ui/board/pedals';
import { SoundEdit } from '../src/ui/board/soundEdit';
import { identify, isPlaying, voiceChoices, withVoice } from '../src/ui/board/voices';
import { arc, onDial } from '../src/ui/controls/dial';
import { COMMANDS } from '../src/ui/guitar/commands';
import { coreModule } from './support/core';

const catalog = new SessionCore(coreModule).catalog();
const studio = () => {
  const core = new SessionCore(coreModule);
  core.dispatch({ type: 'newProject', template: 'justPlay' });
  const actions: string[] = [];
  return {
    actions,
    get view(): SessionView {
      return core.view;
    },
    get sound(): Patch {
      return core.view.project.tracks.find(({ id }) => id === core.view.armed)!.patch;
    },
    dispatch(action: Parameters<SessionCore['dispatch']>[0]) {
      actions.push(action.type);
      core.dispatch(action);
    },
  };
};
const all: Bypass = { leveler: false, dirt: false, amp: false, motion: false, echo: false, space: false };

describe('footswitches', () => {
  it('press the part of the sound that their place on the board stands for', () => {
    for (const { pedal, command } of PEDALS) {
      const at = studio();
      const before = at.sound;
      at.dispatch({ type: 'runRemote', command });
      expect(at.sound.bypass).toEqual({ ...all, [pedal]: true });
      at.dispatch({ type: 'runRemote', command });
      // Everything it was set to is still there.
      expect(at.sound).toEqual(before);
    }
  });
  it('say in a few words what they did', () => {
    const [plain] = catalog.patches as [Patch];
    const sound = { ...withMotion(withDirt(plain, 'fuzz'), 'wah'), bypass: all };
    expect(pressed(all, { ...sound, bypass: { ...all, echo: true } })).toBe('Echo off');
    expect(pressed({ ...all, echo: true, amp: true }, { ...sound, bypass: { ...all, dirt: true } })).toBe('Dirt off, Amp on, Echo on');
    expect(pressed(all, sound)).toBeNull();
    // Nothing to hear, so it says why.
    const without = withDirt(sound, 'none');
    expect(pressed(all, { ...without, bypass: { ...all, dirt: true } })).toBe('No dirt in this sound');
  });
  it('that are off are found again on the slider that does nothing because of them', () => {
    const [plain] = catalog.patches as [Patch];
    const sound = { ...withMotion(plain, 'wah'), bypass: { leveler: true, dirt: true, amp: true, motion: true, echo: true, space: true } };
    const commands = [0, 1, 2, 3, 4, 5].map((slider) => switchedOff(sound, slider)?.command ?? null);
    expect(commands).toEqual([null, 'stomp3', 'stomp4', 'stomp6', 'stomp5', null]);
    expect([0, 1, 2, 3, 4, 5].map((slider) => switchedOff({ ...sound, bypass: all }, slider))).toEqual(Array(6).fill(null));
    // Nothing there to switch on.
    expect(switchedOff({ ...sound, motion: 'none' }, MACRO.motion)).toBeNull();
  });
  it('can all be learned by a pedal, under names no slider has', () => {
    const names = COMMANDS.map(({ name }) => name);
    expect(new Set(names).size).toBe(names.length);
    expect(names).toContain('Echo');
    expect(names).toContain('Echo on or off');
    for (const { command } of PEDALS) expect(COMMANDS.some((one) => one.command === command)).toBe(true);
  });
});

describe('what can stand in a place', () => {
  it('has a name and a line for everything the core knows, and is accepted by it', () => {
    const at = studio();
    const track = at.view.armed!;
    for (const { value } of DIRTS) {
      at.dispatch({ type: 'setSound', track, patch: withDirt(at.sound, value) });
      expect(at.sound.dirt.kind).toBe(value);
    }
    for (const { value } of AMPS) {
      at.dispatch({ type: 'setSound', track, patch: withAmp(at.sound, value) });
      expect(at.sound.shape.amp).toBe(value);
    }
    for (const { value } of MOTIONS) {
      at.dispatch({ type: 'setSound', track, patch: withMotion(at.sound, value) });
      expect(at.sound.motion).toBe(value);
    }
    for (const kind of [...DIRTS, ...AMPS, ...MOTIONS]) {
      expect(kind.name).toBeTruthy();
      expect(kind.about).toMatch(/\.$/);
    }
    // Fails to compile when a kind is missing above.
    const amps: Record<AmpKind, string> = {
      none: 'No amp', suitcase: 'Suitcase', tweed: 'Tweed', clean: 'Clean', chime: 'Chime', stack: 'Stack',
      modern: 'Modern', bass: 'Bass', tape: 'Tape', radio: 'Radio',
    };
    for (const [value, name] of Object.entries(amps)) expect(kindOf(AMPS, value as AmpKind).name).toBe(name);
  });
  it('is switched on when it is chosen, and can be heard', () => {
    const [sound] = catalog.patches as [Patch];
    const off: Patch = { ...sound, bypass: { ...all, dirt: true, amp: true, motion: true, echo: true }, macros: [0.5, 0.5, 0, 0.5, 0.5, 0.5] };
    expect(withDirt(off, 'fuzz').bypass).toEqual({ ...off.bypass, dirt: false });
    expect(withAmp(off, 'stack').bypass).toEqual({ ...off.bypass, amp: false });
    const moving = withMotion(off, 'chorus');
    expect(moving.bypass).toEqual({ ...off.bypass, motion: false });
    expect(moving.macros[MACRO.motion]).toBeGreaterThan(0.2);
    expect(withMotion({ ...off, macros: [0.5, 0.5, 0.7, 0.5, 0.5, 0.5] }, 'wah').macros[MACRO.motion]).toBe(0.7);
  });
});

describe('the instrument', () => {
  const stock = {
    ...catalog,
    instruments: [
      { id: 'old-bass', name: 'Old bass', category: 'bass', blurb: 'Woody.', lowKey: 28, highKey: 60, sizeMb: 3, credit: '' },
      { id: 'old-kit', name: 'Old kit', category: 'drums', blurb: 'Dry.', lowKey: 28, highKey: 60, sizeMb: 3, credit: '' },
    ] satisfies typeof catalog.instruments,
  };
  const choices = voiceChoices(stock, false);

  it('can be any other one, each offered once, one family after the other and recordings first in each', () => {
    const families = choices.map(({ family }) => family);
    expect(families.filter((family, i) => family !== families[i - 1])).toEqual(['Pianos', 'Guitars', 'Basses', 'Others']);
    expect(choices[families.indexOf('Basses')]).toMatchObject({ name: 'Old bass', layer: { transpose: -12 } });
    expect(new Set(choices.map(({ name }) => name)).size).toBe(choices.length);
    expect(choices.length).toBeGreaterThan(8);
    const kits = voiceChoices(stock, true).map(({ name }) => name);
    expect(kits[0]).toBe('Old kit');
    expect(kits).toContain('Brushes');
    expect(choices.map(({ name }) => name)).not.toContain('Brushes');
  });
  it('has a name of its own and one line about it, with the instruments that really come with the app', () => {
    expect(catalog.instruments.length).toBeGreaterThan(10);
    for (const isDrums of [false, true]) {
      const all = voiceChoices(catalog, isDrums);
      expect(new Set(all.map(({ name }) => name.toLowerCase())).size).toBe(all.length);
      for (const { name, about } of all) expect(about, name).toMatch(/^[^.:]{4,110}\.( [^.:]{4,40}\.)?$/);
    }
    const family = (name: string) => voiceChoices(catalog, false).find((one) => one.name === name)?.family;
    expect([family('Grand piano'), family('Felt piano'), family('Vibraphone'), family('Synth bass')]).toEqual(['Pianos', 'Pianos', 'Others', 'Basses']);
  });
  it('is exchanged alone: the rest of the sound and the second layer stay', () => {
    const before = catalog.patches.find(({ layers }) => layers.length === 2)!;
    const nylon = choices.find(({ name }) => name === 'Nylon strings')!;
    const after = withVoice(before, nylon);
    expect(isPlaying(nylon, after.layers[0]!.voice, stock)).toBe(true);
    expect(isPlaying(nylon, before.layers[0]!.voice, stock)).toBe(false);
    expect(after.layers[1]).toBe(before.layers[1]);
    expect({ ...after, layers: before.layers }).toEqual(before);
  });
  it('is recognised in every factory sound', () => {
    for (const { layers, name } of catalog.patches) {
      for (const { voice } of layers) expect(identify(voice, stock)?.name, name).toBeTruthy();
    }
  });
  it('that is the guitar itself has no name here', () => {
    expect(identify({ type: 'live', gainDb: 0, gate: 0.3 }, stock)).toBeNull();
  });
});

describe('turning knobs', () => {
  afterEach(() => vi.useRealTimers());
  const room = (value: number) => (sound: Patch): Patch => ({ ...sound, shape: { ...sound.shape, room: value } });
  const squash = (value: number) => (sound: Patch): Patch => ({ ...sound, shape: { ...sound.shape, squash: value } });

  it('is one step to undo, however far it went and however many moved', () => {
    vi.useFakeTimers();
    const at = studio();
    const { room: before, squash: level } = at.sound.shape;
    const edit = new SoundEdit(at, at.view.armed!);
    for (let i = 1; i <= 20; i++) {
      edit.change(room(i / 20));
      edit.change(squash(i / 40));
      vi.advanceTimersByTime(8);
    }
    edit.end();
    expect(at.sound.shape).toMatchObject({ room: 1, squash: 0.5 });
    at.dispatch({ type: 'undo' });
    expect(at.sound.shape).toMatchObject({ room: before, squash: level });
  });
  it('is still one step when one of them is a slider and the other is not', () => {
    vi.useFakeTimers();
    const at = studio();
    const track = at.view.armed!;
    at.dispatch({ type: 'renameTrack', track, name: 'Before' });
    const before = at.sound;
    const edit = new SoundEdit(at, track);
    for (let i = 1; i <= 20; i++) {
      at.dispatch({ type: 'setMacro', track, index: MACRO.drive, value: i / 20 });
      edit.change(room(i / 20));
      vi.advanceTimersByTime(20);
    }
    edit.end();
    expect(at.sound.macros[MACRO.drive]).toBe(1);
    expect(at.sound.shape.room).toBe(1);
    at.dispatch({ type: 'undo' });
    expect(at.sound).toEqual(before);
  });
  it('changes the sound at most once for every picture, and never forgets the last position', () => {
    vi.useFakeTimers();
    const at = studio();
    const edit = new SoundEdit(at, at.view.armed!);
    for (let i = 1; i <= 100; i++) edit.change(room(i / 100));
    expect(at.actions).toEqual(['setSound']);
    vi.advanceTimersByTime(20);
    expect(at.actions).toEqual(['setSound', 'setSound']);
    expect(at.sound.shape.room).toBe(1);
  });
  it('keeps what a slider has changed meanwhile', () => {
    vi.useFakeTimers();
    const at = studio();
    const track = at.view.armed!;
    const edit = new SoundEdit(at, track);
    edit.change(room(0.2));
    edit.change(room(0.4));
    at.dispatch({ type: 'setMacro', track, index: MACRO.echo, value: 0.75 });
    edit.end();
    expect(at.sound.macros[MACRO.echo]).toBe(0.75);
    expect(at.sound.shape.room).toBeCloseTo(0.4);
  });
  it('makes a choice from a menu a step of its own', () => {
    const at = studio();
    const before = at.sound;
    const edit = new SoundEdit(at, at.view.armed!);
    edit.change(room(0.9));
    edit.step((sound) => withDirt(sound, 'fuzz'));
    expect(at.sound.dirt.kind).toBe('fuzz');
    at.dispatch({ type: 'undo' });
    expect(at.sound.dirt.kind).toBe(before.dirt.kind);
    expect(at.sound.shape.room).toBeCloseTo(0.9);
    at.dispatch({ type: 'undo' });
    expect(at.sound).toEqual(before);
  });
  it('comes to nothing when the track is gone', () => {
    const at = studio();
    const edit = new SoundEdit(at, 9999);
    edit.change(room(0.9));
    edit.end();
    expect(at.actions).toEqual(['endGesture']);
  });
});

describe('drawings', () => {
  it('let the valves glow with Gain, and go dark with the switch', () => {
    expect(heat(1, true)).toBe(1);
    expect(heat(0, true)).toBeGreaterThan(0);
    expect(heat(0.5, true)).toBeGreaterThan(heat(0.2, true));
    expect(heat(1, false)).toBe(0);
  });
  it('have the middle of a knob at the top', () => {
    expect(onDial(0.5)).toBe(0);
    expect(onDial(0)).toBe(-onDial(1));
    expect(arc(0, 1)).toMatch(/ 0 1 1 /);
    expect(arc(0.4, 0.5)).toMatch(/ 0 0 1 32.00 5.00$/);
  });
});
