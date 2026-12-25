/**
 * A pretend guitar for trying the interface without one. Development only: production builds drop
 * the whole file.
 *
 *     ?guitar=jamstik     a Jamstik in mode III; also: none, busy, denied, keyboard
 *     guitar.pluck(6, 3)  in the console: string, fret, velocity, milliseconds
 *     guitar.strum([3, 2, 0, 0, 0, 3])     frets from the low E up; null leaves a string out
 *     guitar.bend(2, 1.5)                  string, half steps
 *     guitar.control(64, 127)              a pedal, for Learn
 */
const state = import.meta.env.DEV ? new URLSearchParams(location.search).get('guitar') : null;

if (import.meta.env.DEV && state) {
  const OPEN = [64, 59, 55, 50, 45, 40];
  const RANGE = 48;

  class PretendInput {
    id = 'pretend';
    name = state === 'keyboard' ? 'Pretend keyboard' : 'Jamstik MIDI OUT';
    state = 'connected';
    connection = 'closed';
    onmidimessage: ((event: { data: Uint8Array }) => void) | null = null;
    open() {
      if (state === 'busy') return Promise.reject(new Error('in use'));
      this.connection = 'open';
      return Promise.resolve(this);
    }
    close() {
      this.connection = 'closed';
      return Promise.resolve(this);
    }
  }
  const input = new PretendInput();
  const send = (...data: number[]) => input.onmidimessage?.({ data: Uint8Array.from(data) });
  /** Mode III: the high e is on channel 2, the low E on 7. Counted from 0 that is the string's number. */
  const channel = (string: number) => string;

  const guitar = {
    pluck(string: number, fret: number, velocity = 90, ms = 900) {
      const key = OPEN[string - 1]! + fret;
      guitar.bend(string, 0);
      send(0x90 | channel(string), key, velocity);
      setTimeout(() => send(0x80 | channel(string), key, 0), ms);
    },
    strum(frets: readonly (number | null)[], velocity = 90, ms = 1500) {
      frets.forEach((fret, i) => {
        if (fret !== null) setTimeout(() => guitar.pluck(6 - i, fret, velocity, ms), i * 14);
      });
    },
    bend(string: number, semitones: number) {
      const value = Math.round(8192 + (semitones / RANGE) * 8192);
      send(0xe0 | channel(string), value & 127, value >> 7);
    },
    control: (number: number, value: number) => send(0xb0, number, value),
  };
  Object.assign(window, { guitar });

  const access = { inputs: new Map(state === 'none' ? [] : [[input.id, input]]), onstatechange: null };
  Object.defineProperty(navigator, 'requestMIDIAccess', {
    value: () => (state === 'denied' ? Promise.reject(new Error('denied')) : Promise.resolve(access)),
  });
  const query = navigator.permissions.query.bind(navigator.permissions);
  navigator.permissions.query = (what) =>
    (what.name as string) === 'midi'
      ? Promise.resolve({ state: state === 'denied' ? 'denied' : 'prompt' } as PermissionStatus)
      : query(what);
}

export {};
