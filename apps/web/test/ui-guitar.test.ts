/** The MIDI controller sheet, as far as it needs no browser: what it takes the instrument for, and the way back. */
import { describe, expect, it } from 'vitest';
import type { MidiLink } from '../src/core/midi';
import type { InputConfig } from '../src/core/model';
import { SessionCore } from '../src/core/session';
import { COMMANDS, GROUPS, triggerName } from '../src/ui/guitar/commands';
import { addStep, isIn, kindOf, readSettings, USUAL, type Step } from '../src/ui/guitar/settings';
import { coreModule } from './support/core';

const usual = new SessionCore(coreModule).view.input;
const link = (more: Partial<MidiLink> = {}): MidiLink => ({ state: 'connected', ports: [], ...more });

describe('what is plugged in', () => {
  it('is a guitar by its name, by one channel for each string, or because its frets are in use as buttons', () => {
    expect(kindOf(link({ isJamstik: true }), usual, 'none')).toBe('guitar');
    expect(kindOf(link({ name: 'Studio guitar 2' }), usual, 'single')).toBe('guitar');
    expect(kindOf(link({ name: 'Stage 88' }), usual, 'multi')).toBe('guitar');
    expect(kindOf(link({ name: 'Stage 88' }), { ...usual, fretRemote: true }, 'single')).toBe('guitar');
  });
  it('is a keyboard once its notes have come in on one channel, and is not guessed at before', () => {
    expect(kindOf(link({ name: 'Stage 88' }), usual, 'single')).toBe('keyboard');
    expect(kindOf(link({ name: 'Stage 88' }), usual, 'none')).toBe('unknown');
    // Both kinds of instrument send this.
    expect(kindOf(link({ name: 'Stage 88' }), usual, 'mpe')).toBe('unknown');
  });
});

describe('the usual settings', () => {
  it('are those that the core begins with', () => {
    for (const these of Object.values(USUAL)) expect(readSettings(usual, these)).toEqual(these);
  });
  it('are told apart from any other', () => {
    const changes: Partial<InputConfig>[] = [{ transpose: 2 }, { bendRange: 48 }, { feel: 'soft' }, { cleanup: 'off' }, { envelope: false }, { tuning: [64, 59, 55, 50, 45, 38] }];
    expect(isIn(usual, USUAL.feel)).toBe(true);
    for (const change of changes) expect(isIn({ ...usual, ...change }, USUAL.feel), JSON.stringify(change)).toBe(false);
    // What another page shows is not this page's business.
    expect(isIn({ ...usual, stringOrder: 'lowFirst' }, USUAL.feel)).toBe(true);
    expect(isIn({ ...usual, stringOrder: 'lowFirst' }, USUAL.others)).toBe(false);
  });
});

describe('changes to take back', () => {
  const press = (steps: readonly Step[], before: Step['before'], by?: string) => addStep(steps, { before, by });
  it('are one for a button that is pressed again and again', () => {
    let steps: readonly Step[] = [];
    for (const transpose of [0, 1, 2]) steps = press(steps, { transpose }, 'transpose');
    expect(steps).toEqual([{ before: { transpose: 0 }, by: 'transpose' }]);
  });
  it('are one each for everything else, in the order in which they were made', () => {
    let steps = press([], { transpose: 0 }, 'transpose');
    steps = press(steps, { feel: 'auto' });
    steps = press(steps, { feel: 'soft' });
    steps = press(steps, { transpose: 1 }, 'transpose');
    expect(steps.map(({ before }) => before)).toEqual([{ transpose: 0 }, { feel: 'auto' }, { feel: 'soft' }, { transpose: 1 }]);
  });
});

describe('what a pedal can be taught', () => {
  it('stands in one of the groups, in the order that the list has without them', () => {
    expect(GROUPS.flatMap((name) => COMMANDS.filter(({ group }) => group === name))).toEqual(COMMANDS);
    expect(GROUPS.map((name) => COMMANDS.filter(({ group }) => group === name).length)).toEqual([8, 5, 6, 6]);
  });
  it('is everything the core can do without the screen, once each', () => {
    const core = new SessionCore(coreModule);
    for (const { command } of COMMANDS) {
      core.dispatch({ type: 'learn', command });
      expect(core.view.learning).toBe(command);
    }
    expect(new Set(COMMANDS.map(({ command }) => command)).size).toBe(25);
  });
});

describe('a control that was taught', () => {
  it.each([
    [1, 'Modulation wheel'],
    [11, 'Expression pedal'],
    [21, 'Control 21'],
    [64, 'Sustain pedal'],
  ])('has the name that players know, and the core says the same: controller %i', (number, name) => {
    const trigger = { type: 'cc', channel: 2, number } as const;
    expect(triggerName(trigger)).toBe(`${name}, channel 2`);
    const core = new SessionCore(coreModule);
    core.dispatch({ type: 'learn', command: 'record' });
    core.events(new TextEncoder().encode(JSON.stringify([{ type: 'control', trigger, value: 1 }])));
    expect(core.view.notice).toContain(`Learned: ${name.charAt(0).toLowerCase()}${name.slice(1)} on channel 2 runs Record.`);
  });
});
