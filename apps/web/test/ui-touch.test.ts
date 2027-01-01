/** Playing the drawn neck and keys with fingers. */
import { describe, expect, it, vi } from 'vitest';
import { drawNeck } from '../src/ui/play/drawNeck';
import { keyAt, KeysTouch, pianoKeys } from '../src/ui/play/keyShape';
import { fretAt, fretX, neckShape, stringAt, stringY } from '../src/ui/play/neckShape';
import { NeckTouch } from '../src/ui/play/neckTouch';
import { Swing } from '../src/ui/play/swing';

/** As the Play view has it in a window of 1536 x 864. */
const PLACE = { nut: 100, band: 26, below: 34 };
const shape = neckShape(1536, 317, PLACE);
const TUNING = [64, 59, 55, 50, 45, 40];

/** Records what is played: `+key/string`, `~semitones`, `-`. */
function recorder() {
  const log: string[] = [];
  const names = new Map<number, string>();
  const sound = {
    on: (id: number, key: number, _vel: number, string: number) => {
      names.set(id, `${key}/${string}`);
      log.push(`+${key}/${string}`);
    },
    bend: (id: number, semis: number) => log.push(`${names.get(id)}~${semis.toFixed(1)}`),
    off: (id: number) => log.push(`-${names.get(id)}`),
  };
  const velocities: number[] = [];
  const on = sound.on;
  sound.on = (id, key, vel, string) => {
    velocities.push(vel);
    on(id, key, vel, string);
  };
  return { log, sound, velocities };
}

function neck() {
  const { log, sound, velocities } = recorder();
  return { log, velocities, touch: new NeckTouch(sound, (string, fret) => TUNING[string - 1]! + fret) };
}

describe('neck shape', () => {
  it('has the high e on top, the low E at the bottom, and frets that get narrower', () => {
    expect(stringAt(shape, stringY(shape, 1))).toBe(1);
    expect(stringAt(shape, stringY(shape, 6))).toBe(6);
    expect(stringY(shape, 1)).toBeLessThan(stringY(shape, 6));
    const widths = shape.wires.slice(1).map((wire, i) => wire - shape.wires[i]!);
    expect(widths).toEqual(widths.toSorted((a, b) => b - a));
    // On a real neck the 12th fret halves the string.
    expect(widths[12]! / widths[0]!).toBeCloseTo(0.5, 5);
    expect(shape.wires[0]).toBe(100);
  });
  it('has its strings 44 px apart, and they run on beyond the last fret, off the edge of the window', () => {
    expect(shape.spacing).toBeCloseTo(44, 1);
    const [last, before] = [shape.wires.at(-1)!, shape.wires.at(-2)!];
    expect(shape.frets).toBe(17);
    expect(last).toBeLessThan(1536);
    // Part of one more fret can be seen, but not all of it.
    expect(1536 - last).toBeGreaterThan(20);
    expect(1536 - last).toBeLessThan(last - before);
  });
  it('finds every fret where it draws it, and the open string left of the nut', () => {
    for (let fret = 0; fret <= shape.frets; fret++) expect(fretAt(shape, fretX(shape, fret))).toBe(fret);
  });
  it('shows fewer frets on a small screen, never too narrow to hit', () => {
    const small = neckShape(1180, 270, { ...PLACE, nut: 84 });
    expect(small.spacing).toBeCloseTo(36, 0);
    expect(small.frets).toBeGreaterThanOrEqual(15);
    expect(small.wires.at(-1)! - small.wires.at(-2)!).toBeGreaterThan(45);
    // Beside a panel, and on a phone.
    for (const width of [1096, 740, 390]) {
      const { frets, wires } = neckShape(width, 270, { ...PLACE, nut: 54 });
      expect(frets, `${width}`).toBeGreaterThanOrEqual(5);
      expect(wires.at(-1)! - wires.at(-2)!, `${width}`).toBeGreaterThan(width < 400 ? 35 : 45);
    }
  });
});

describe('a neck too short for its frets', () => {
  const phone = { nut: 46, band: 26, below: 32 };
  const at = (from?: number) => neckShape(374, 470, { ...phone, from });

  it('can begin further up, with the open strings still at its left', () => {
    const [low, high] = [at(), at(5)];
    expect([low.first, low.frets]).toEqual([1, 5]);
    expect([high.first, high.frets]).toEqual([5, 9]);
    // As on a real neck every fret is as much narrower than the one before it, wherever one looks.
    expect(high.wires).toEqual(low.wires);
    for (const fret of [0, 5, 6, 7, 8, 9]) expect(fretAt(high, fretX(high, fret)), `${fret}`).toBe(fret);
  });
  it('shows what lies outside of it at its ends', () => {
    const high = at(5);
    expect(fretX(high, 2)).toBe(fretX(high, 5));
    expect(fretX(high, 14)).toBe(fretX(high, 9));
  });
  it('slides on it as on any other', () => {
    const { log, touch } = neck();
    const high = at(5);
    const y = stringY(high, 2);
    touch.down(1, fretX(high, 5), y, 0, high);
    touch.move(1, high.wires[1]! + 2, y, 10, high);
    touch.move(1, fretX(high, 6), y, 20, high);
    expect(log).toEqual(['+64/2', '64/2~1.0']);
  });
  it('stays at the nut where it shows enough of them', () => {
    expect(neckShape(1536, 317, { ...PLACE, from: 5 })).toEqual(shape);
  });
});

describe('the names of the strings', () => {
  /** What is written at the left of the nut, and how far the discs reach. */
  const drawn = (width: number, height: number, place: { nut: number; band: number; below: number }, letters: number, frets: number[]) => {
    const at = neckShape(width, height, place);
    const names: string[] = [];
    const discs: number[] = [];
    const g = new Proxy({ canvas: { height } }, {
      get: (own, name) => name === 'canvas' ? own.canvas : (...args: unknown[]) => {
        if (name === 'fillText' && args[1] === letters) names.push(String(args[0]));
        if (name === 'arc' && (args[2] as number) > 10) discs.push((args[0] as number) - (args[2] as number));
        return { width: 10 };
      },
      set: () => true,
    });
    vi.stubGlobal('devicePixelRatio', 1);
    const notes = frets.flatMap((fret, i) => fret < 0 ? [] : [{ string: i + 1, on: i + 1, fret, bend: 0, key: TUNING[i]! + fret, level: 1, touched: false }]);
    drawNeck(g as unknown as CanvasRenderingContext2D, { shape: at, tuning: TUNING, notes, swing: [], letters });
    vi.unstubAllGlobals();
    return { names, discs };
  };
  it('stand beside their strings, also while those ring', () => {
    const { names, discs } = drawn(1536, 317, PLACE, 50, [2, 0, 0, 0, 2, 0]);
    expect(names).toEqual(['E', 'B', 'G', 'D', 'A', 'E']);
    expect(Math.min(...discs)).toBeGreaterThan(60);
  });
  it('make way for the disc of an open string that says the same, where a phone has no room for both', () => {
    const phone = { nut: 46, band: 14, below: 38 };
    expect(drawn(374, 447, phone, 18, [2, 0, 0, 0, 2, 0]).names).toEqual(['E', 'A']);
    expect(drawn(374, 447, phone, 18, [-1, -1, -1, -1, -1, -1]).names).toEqual(['E', 'B', 'G', 'D', 'A', 'E']);
  });
});

describe('the swing of a string', () => {
  const live = (on: boolean, vel = 100, level = 1) => ({ on, key: 60, fret: 5, vel, bend: 0, level });
  const strings = (one: ReturnType<typeof live>) => [one, ...Array.from({ length: 5 }, () => live(false))];

  it('opens with how hard it was struck, and closes at once with the note', () => {
    const swing = new Swing();
    swing.update(strings(live(true, 100)), 1000);
    swing.update(strings(live(true, 100)), 1060);
    const hard = swing.width[1]!;
    expect(hard).toBeGreaterThan(0.8);
    expect(hard).toBeLessThanOrEqual(1);
    expect(swing.width.slice(2)).toEqual([0, 0, 0, 0, 0]);
    swing.update(strings(live(false)), 1070);
    expect(swing.width[1]).toBe(0);
    swing.update(strings(live(true, 24)), 1100);
    swing.update(strings(live(true, 24)), 1160);
    expect(swing.width[1]).toBeLessThan(hard * 0.6);
    // Players pick softly, and that has to show.
    expect(swing.width[1]).toBeGreaterThan(0.3);
  });
  it('follows a guitar that tells how its strings ring', () => {
    const swing = new Swing();
    const at = (level: number, now: number) => {
      swing.update(strings(live(true, 100, level)), now);
      return swing.width[1]!;
    };
    at(0.9, 0);
    const early = at(0.9, 100);
    expect(at(0.4, 110)).toBeLessThan(early);
    expect(at(0.4, 9000)).toBeCloseTo(at(0.4, 9100), 5);
  });
  it('dies away by itself when nothing is told', () => {
    const swing = new Swing();
    swing.update(strings(live(true)), 0);
    swing.update(strings(live(true)), 50);
    const early = swing.width[1]!;
    swing.update(strings(live(true)), 5000);
    expect(swing.width[1]).toBeLessThan(early * 0.2);
    // Struck again, which another velocity tells.
    swing.update(strings(live(true, 101)), 5010);
    swing.update(strings(live(true, 101)), 5060);
    expect(swing.width[1]).toBeGreaterThan(early * 0.9);
  });
});

describe('neck touch', () => {
  it('plays a string at a fret and ends it', () => {
    const { log, touch } = neck();
    touch.down(1, fretX(shape, 3), stringY(shape, 6), 0, shape);
    touch.up(1);
    expect(log).toEqual(['+43/6', '-43/6']);
  });

  it('slides along a string in whole half steps, up and back', () => {
    const { log, touch } = neck();
    const y = stringY(shape, 2);
    touch.down(1, fretX(shape, 5), y, 0, shape);
    touch.move(1, fretX(shape, 5) + 8, y, 10, shape);
    touch.move(1, fretX(shape, 6), y, 20, shape);
    touch.move(1, fretX(shape, 7), y, 30, shape);
    touch.move(1, fretX(shape, 4), y, 40, shape);
    expect(log).toEqual(['+64/2', '64/2~1.0', '64/2~2.0', '64/2~-1.0']);
  });

  it('does not flutter when the finger sits on a wire', () => {
    const { log, touch } = neck();
    const wire = shape.wires[5]!;
    touch.down(1, wire - 2, stringY(shape, 3), 0, shape);
    for (let i = 0; i < 10; i++) touch.move(1, wire + (i % 2 ? 2 : -2), stringY(shape, 3), i * 10, shape);
    expect(log).toEqual(['+60/3']);
  });

  it('bends after resting, by less than a whole step, and lets go again', () => {
    const { log, touch } = neck();
    const [x, y] = [fretX(shape, 7), stringY(shape, 3)];
    touch.down(1, x, y, 0, shape);
    touch.move(1, x, y + 1, 200, shape);
    touch.move(1, x, y + 28, 300, shape);
    touch.move(1, x, y + 1, 400, shape);
    expect(log).toHaveLength(3);
    const bend = Number(log[1]!.split('~')[1]);
    expect(bend).toBeGreaterThan(0.5);
    expect(bend).toBeLessThan(2);
    expect(log[2]).toBe('62/3~0.0');
  });

  it('strums every string it crosses without bending them, and lets them ring until it lifts', () => {
    const { log, touch } = neck();
    const x = fretX(shape, 2);
    touch.down(1, x, stringY(shape, 6), 0, shape);
    for (let i = 1; i <= 20; i++) {
      const y = stringY(shape, 6) + ((stringY(shape, 1) - 2 - stringY(shape, 6)) * i) / 20;
      touch.move(1, x, y, i * 8, shape);
    }
    expect(log).toEqual(['+42/6', '+47/5', '+52/4', '+57/3', '+61/2', '+66/1']);
    touch.up(1);
    expect(log.slice(6).toSorted()).toEqual(['-42/6', '-47/5', '-52/4', '-57/3', '-61/2', '-66/1']);
  });

  it('crosses several strings in one fast step, louder than in a slow one', () => {
    const fast = neck();
    fast.touch.down(1, 300, stringY(shape, 1), 0, shape);
    fast.touch.move(1, 300, stringY(shape, 6) + 3, 60, shape);
    expect(fast.velocities).toHaveLength(6);
    const slow = neck();
    slow.touch.down(1, 300, stringY(shape, 1), 0, shape);
    slow.touch.move(1, 300, stringY(shape, 6) + 3, 1000, shape);
    expect(fast.velocities[3]).toBeGreaterThan(slow.velocities[3]!);
  });

  it('hammers on with a second finger and pulls off to the first', () => {
    const { log, touch } = neck();
    const y = stringY(shape, 1);
    touch.down(1, fretX(shape, 5), y, 0, shape);
    touch.down(2, fretX(shape, 8), y, 100, shape);
    touch.up(2);
    touch.up(1);
    expect(log).toEqual(['+69/1', '-69/1', '+72/1', '-72/1', '+69/1', '-69/1']);
  });

  it('plays a chord with several fingers and leaves nothing hanging', () => {
    const { log, touch } = neck();
    [6, 5, 4].forEach((string, i) => touch.down(i, fretX(shape, i), stringY(shape, string), 0, shape));
    touch.allUp();
    expect(log.filter((entry) => entry.startsWith('+'))).toHaveLength(3);
    expect(log.filter((entry) => entry.startsWith('-'))).toHaveLength(3);
    expect(touch.voices.every((voice) => voice === null)).toBe(true);
  });
});

describe('piano keys', () => {
  const keys = pianoKeys(1536, 260, 30, 48);

  it('covers three octaves from C to C, black keys on top', () => {
    const numbers = keys.map((key) => key.key).toSorted((a, b) => a - b);
    expect(numbers).toEqual(Array.from({ length: 37 }, (_, i) => 48 + i));
    const sharp = keys.find((key) => key.key === 49)!;
    expect(keyAt(keys, sharp.x + 2, sharp.y + 5)?.key).toBe(49);
    expect(keyAt(keys, sharp.x + 2, 258)?.key).toBe(48);
  });

  it('plays louder nearer to the front', () => {
    const { velocities, sound } = recorder();
    const touch = new KeysTouch(sound);
    touch.down(1, 5, 60, keys);
    touch.down(2, 5, 250, keys);
    expect(velocities[1]).toBeGreaterThan(velocities[0]! + 50);
    expect(velocities[1]).toBeLessThanOrEqual(127);
  });

  it('slides from key to key, one at a time', () => {
    const { log, sound } = recorder();
    const touch = new KeysTouch(sound);
    const wide = keys[0]!.width;
    touch.down(1, wide * 0.5, 250, keys);
    touch.move(1, wide * 0.7, 250, keys);
    touch.move(1, wide * 1.5, 250, keys);
    touch.move(1, wide * 2.5, 250, keys);
    touch.up(1);
    expect(log).toEqual(['+48/0', '-48/0', '+50/0', '-50/0', '+52/0', '-52/0']);
  });
});
