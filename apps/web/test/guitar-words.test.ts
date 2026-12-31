import { describe, expect, it } from 'vitest';
import type { MidiLink } from '../src/core/studio';
import { guitarStatus, missing } from '../src/ui/frame/guitarStatus';

const link = (state: MidiLink['state'], more: Partial<MidiLink> = {}): MidiLink => ({ state, ports: [], ...more });

describe('what is said about an instrument that is not there', () => {
  it('begins with the word that counts, short enough for a line that it shares, and goes on with what to do', () => {
    const said: [MidiLink, string, string][] = [
      [link('none'), 'No MIDI', 'No MIDI controller yet. Plug one in, or tap below.'],
      [link('askPermission'), 'Allow MIDI', 'Allow MIDI when the browser asks, to play your own instrument.'],
      [link('busy', { name: 'Keystation' }), 'MIDI is busy', 'MIDI is busy in another program. Close it there.'],
      [link('denied', { reason: 'blocked' }), 'MIDI is blocked', 'MIDI is blocked by the browser. Allow it.'],
      [link('denied', { reason: 'unanswered' }), 'Allow MIDI', 'Allow MIDI to play your own instrument.'],
      [link('denied', { reason: 'failed' }), 'MIDI did not start', 'MIDI did not start. Open the browser again.'],
      [link('unsupported', { reason: 'device' }), 'No MIDI', 'No MIDI on iPhone and iPad. Tap below to play.'],
      [link('unsupported', { reason: 'page' }), 'No MIDI', 'No MIDI on this page. Tap below to play.'],
      [link('unsupported', { reason: 'browser' }), 'No MIDI', 'No MIDI in this browser. Use Chrome or Edge.'],
    ];
    for (const [state, word, sentence] of said) {
      const words = missing(state)!;
      expect(words[0]).toBe(word);
      expect(words.join('')).toBe(sentence);
    }
  });

  it('is nothing while one is connected, and never silent for a reason that nobody gave', () => {
    expect(missing(link('connected', { name: 'Keystation' }))).toBeNull();
    for (const state of ['none', 'askPermission', 'busy', 'denied', 'unsupported'] as const) {
      expect(missing(link(state))!.join('').length).toBeGreaterThan(20);
    }
  });
});

describe('the state of an instrument in the sheet and in the menu', () => {
  it('tells why there is none, and asks for something only where that helps', () => {
    expect(guitarStatus(link('denied', { reason: 'blocked' }), null)).toEqual({ text: 'MIDI controller is blocked', kind: 'todo' });
    expect(guitarStatus(link('denied', { reason: 'unanswered' }), null)).toEqual({ text: 'MIDI is not allowed yet', kind: 'todo' });
    expect(guitarStatus(link('denied', { reason: 'failed' }), null)).toEqual({ text: 'MIDI did not start', kind: 'todo' });
    expect(guitarStatus(link('unsupported', { reason: 'device' }), null)).toEqual({ text: 'No MIDI on iPhone and iPad', kind: 'idle' });
    expect(guitarStatus(link('unsupported', { reason: 'page' }), null)).toEqual({ text: 'No MIDI on this page', kind: 'idle' });
    expect(guitarStatus(link('unsupported', { reason: 'browser' }), null)).toEqual({ text: 'MIDI needs Chrome or Edge', kind: 'todo' });
  });

  it('says of every controller that it is ready, not of a guitar alone', () => {
    expect(guitarStatus(link('connected', { name: 'Keystation' }), 'single').text).toBe('Keystation is ready');
    expect(guitarStatus(link('connected', { name: 'Jamstik', isJamstik: true }), null).text).toBe('Jamstik is ready');
    expect(guitarStatus(link('connected'), null).text).toBe('MIDI controller is ready');
  });
});
