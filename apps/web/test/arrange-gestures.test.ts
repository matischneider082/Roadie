import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { Gestures, HOLD_MS, type GestureHandlers, type PointerKind } from '../src/ui/arrange/gestures';
import { Glide } from '../src/ui/arrange/glide';
import { edgeAt, HANDLE_PX } from '../src/ui/arrange/regionHit';
import { TimeScroll } from '../src/ui/arrange/timeScroll';

function setup(what: 'object' | 'pan' = 'pan', holds = false) {
  const log: string[] = [];
  const handlers: GestureHandlers = {
    press: () => log.push('press'),
    tap: (at) => log.push(`tap ${at.x},${at.y}`),
    hold: () => (log.push('hold'), holds),
    dragStart: () => (log.push('start'), what),
    drag: (to, from) => log.push(`drag ${to.x - from.x},${to.y - from.y}`),
    dragEnd: (velocity, cancelled) => log.push(cancelled ? 'cancelled' : `end ${Math.sign(Math.round(velocity.x))}`),
    pinchStart: () => log.push('pinch'),
    pinch: (a, b) => log.push(`span ${Math.abs(a.x - b.x)}`),
    pinchEnd: () => log.push('pinch end'),
    panStart: (at) => log.push(`pan from ${at.x}`),
  };
  const machine = new Gestures(handlers);
  let now = 0;
  const down = (id: number, x: number, y = 0, kind: PointerKind = 'touch') =>
    machine.down({ id, x, y, kind, shift: false, ctrl: false }, now);
  const move = (id: number, x: number, y = 0) => machine.move(id, x, y, (now += 16));
  const up = (id: number, cancelled = false) => machine.up(id, now, cancelled);
  const wait = (ms: number) => (now += ms);
  return { log, machine, down, move, up, wait };
}

describe('gestures', () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  it('a finger that trembles still taps', () => {
    const { log, down, move, up } = setup();
    down(1, 100, 50);
    move(1, 105, 53);
    up(1);
    expect(log).toEqual(['press', 'tap 100,50']);
  });
  it('a mouse drags after fewer pixels than a finger', () => {
    const { log, down, move } = setup();
    down(1, 100, 0, 'mouse');
    move(1, 105);
    expect(log).toEqual(['press', 'start', 'drag 5,0']);
  });
  it('throws when the finger lifts while moving, and not after a rest', () => {
    const fast = setup();
    fast.down(1, 0);
    for (let x = 0; x <= 200; x += 20) fast.move(1, x);
    fast.up(1);
    expect(fast.log.at(-1)).toBe('end 1');
    const rested = setup();
    rested.down(1, 0);
    for (let x = 0; x <= 200; x += 20) rested.move(1, x);
    rested.wait(200);
    rested.up(1);
    expect(rested.log.at(-1)).toBe('end 0');
  });
  it('a hold becomes a drag only if it is wanted', () => {
    const wanted = setup('pan', true);
    wanted.down(1, 0);
    vi.advanceTimersByTime(HOLD_MS + 1);
    expect(wanted.machine.dragging).toBe(true);
    wanted.move(1, 3);
    wanted.up(1);
    expect(wanted.log).toEqual(['press', 'hold', 'drag 3,0', 'end 1']);
    const unwanted = setup();
    unwanted.down(1, 0);
    vi.advanceTimersByTime(HOLD_MS + 1);
    unwanted.up(1);
    expect(unwanted.log).toEqual(['press', 'hold', 'tap 0,0']);
  });
  it('a second finger pinches, and the one that stays pans on', () => {
    const { log, down, move, up } = setup();
    down(1, 100);
    down(2, 200);
    move(2, 260);
    up(1);
    move(2, 250);
    up(2);
    expect(log).toEqual(['press', 'pinch', 'span 160', 'pinch end', 'pan from 260', 'drag -10,0', 'end -1']);
  });
  it('ends a pan before pinching, and ignores a palm while something is dragged', () => {
    const pan = setup('pan');
    pan.down(1, 0);
    pan.move(1, 30);
    pan.down(2, 90);
    expect(pan.log.slice(-2)).toEqual(['end 0', 'pinch']);
    const object = setup('object');
    object.down(1, 0);
    object.move(1, 30);
    object.down(2, 90);
    object.up(2);
    object.move(1, 40);
    expect(object.log).toEqual(['press', 'start', 'drag 30,0', 'drag 40,0']);
  });
  it('tells when the system takes the finger away, or a drag is called off', () => {
    const taken = setup('object');
    taken.down(1, 0);
    taken.move(1, 30);
    taken.up(1, true);
    expect(taken.log.at(-1)).toBe('cancelled');
    const reset = setup('object');
    reset.down(1, 0);
    reset.move(1, 30);
    reset.machine.reset();
    reset.move(1, 60);
    expect(reset.log.at(-1)).toBe('cancelled');
  });
});

describe('edges to grab', () => {
  it('are wide enough for a finger, and leave a body to hold on any width', () => {
    for (const width of [10, 40, 120, 800]) {
      const at = (x: number) => edgeAt(x, 100, 100 + width, 'touch', true);
      const xs = Array.from({ length: width + 200 }, (_, x) => x);
      expect(xs.filter((x) => at(x) === 'right').length).toBeGreaterThanOrEqual(HANDLE_PX - 1);
      expect(xs.filter((x) => at(x) === 'left').length).toBeGreaterThanOrEqual(HANDLE_PX - 1);
      expect(xs.filter((x) => at(x) === 'body').length).toBeGreaterThanOrEqual(Math.floor(width / 2) - 2);
    }
  });
  it('exist for a mouse without selecting first, but not for a finger', () => {
    expect(edgeAt(198, 100, 200, 'mouse', false)).toBe('right');
    expect(edgeAt(198, 100, 200, 'touch', false)).toBe('body');
    expect(edgeAt(210, 100, 200, 'touch', false)).toBeNull();
  });
});

describe('scrolling', () => {
  it('glides to a stop', () => {
    const glide = new Glide();
    glide.throw(1500);
    let x = 0;
    let frames = 0;
    for (; glide.active && frames < 1000; frames++) x = glide.step(x, frames * 16, 0.016);
    expect(x).toBeGreaterThan(200);
    expect(frames).toBeLessThan(200);
  });

  const ONE_SEC = 60;
  function player() {
    const view = new TimeScroll(() => ({ min: 0, max: 1e6 }));
    view.width = 1000;
    view.set({ scroll: 0, zoom: 0.1 });
    let now = 0;
    const play = (from: number, to: number, busy = false) => {
      for (let i = 0; i <= ONE_SEC; i++) view.frame(from + ((to - from) * i) / ONE_SEC, true, busy, (now += 16), 0.016);
    };
    return { view, play, now: () => now };
  }
  it('turns the page when the playhead reaches the edge', () => {
    const { view, play } = player();
    play(9000, 10000);
    expect(view.axis.scroll).toBeGreaterThan(7000);
  });
  it('stays where the user went, and follows again when asked', () => {
    const { view, play, now } = player();
    play(0, 100);
    view.scrollBy(5000, now());
    expect(view.following).toBe(false);
    play(100, 1000);
    expect(view.axis.scroll).toBe(50000);
    expect(view.lost(1000)).toBe('left');
    view.following = true;
    view.pageTo(1000, now());
    play(1000, 1100);
    expect(view.axis.scroll).toBeLessThan(1000);
    expect(view.lost(1100)).toBeNull();
  });
  it('never moves the view under a finger', () => {
    const { view, play } = player();
    play(9000, 12000, true);
    expect(view.axis.scroll).toBe(0);
  });
});
