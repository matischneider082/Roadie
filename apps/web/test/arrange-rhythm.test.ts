/** Regression tests for "Tidy timing" on the selected region: its workflow and UI controls. */
import { act, createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { renderToStaticMarkup } from 'react-dom/server';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Action, Note, Quantize, Region, SessionView } from '../src/core/model';
import { StudioProvider, useView } from '../src/core/react';
import { emptyStatus } from '../src/core/status';
import type { Studio } from '../src/core/studio';
import { ActionBar, MidiRhythmBar, TidyPanel } from '../src/ui/arrange/ActionBar';
import { buildMidiRhythmApply, clampGrid, clampUnit, DEFAULT_MIDI_ROLL, midiRhythmState } from '../src/ui/arrange/rhythm';
import { TestRig } from './support/core';

/** Construct a minimal MIDI note fixture for UI tests. */
const makeNote = (id: number, start: number, key = 60): Note => ({
  id,
  start,
  len: 360,
  key,
  vel: 84,
  string: 0,
  bends: [],
  expr: [],
});

/** Construct a minimal region fixture for UI state and SSR markup assertions. */
const makeRegion = (changes: Partial<Region> = {}): Region => ({
  id: 10,
  start: 0,
  len: 3840,
  contentLen: 3840,
  name: 'Keys',
  muted: false,
  quantize: { grid: 0, strength: 0.85, swing: 0 },
  transpose: 0,
  notes: [makeNote(1, 55, 60), makeNote(2, 535, 64)],
  ...changes,
});

describe('"Tidy timing" state and bounds', () => {
  const off: Quantize = { grid: 0, strength: 0.85, swing: 0 };

  it('guards empty selection, empty regions, and muted regions clearly as MIDI', () => {
    const none = midiRhythmState(null, off);
    expect(none.canEdit).toBe(false);
    expect(none.canApply).toBe(false);
    expect(none.statusText).toContain('MIDI');

    const empty = midiRhythmState(makeRegion({ notes: [] }), off);
    expect(empty.canEdit).toBe(false);
    expect(empty.canApply).toBe(false);
    expect(empty.statusText).toBe('No MIDI notes in this block');
    expect(buildMidiRhythmApply(1, makeRegion({ notes: [] }), { grid: 480, strength: 1, swing: 0 })).toBeNull();

    const muted = midiRhythmState(makeRegion({ muted: true }), off);
    expect(muted.canEdit).toBe(false);
    expect(muted.canApply).toBe(false);
    expect(muted.statusText).toBe('Unmute the block to tidy its timing');
    expect(buildMidiRhythmApply(1, makeRegion({ muted: true }), { grid: 480, strength: 1, swing: 0 })).toBeNull();
  });

  it('builds a bounded region-scoped tidyTrack action and clamps invalid inputs', () => {
    expect(clampUnit(Number.NaN, 0.5)).toBe(0.5);
    expect(clampUnit(2.5, 0.5)).toBe(1);
    expect(clampUnit(-1, 0.5)).toBe(0);
    expect(clampGrid(-10)).toBe(0);
    expect(clampGrid(5)).toBe(30);
    expect(clampGrid(99_999)).toBe(3840);

    const region = makeRegion({ start: 3840, len: 3840 });
    expect(buildMidiRhythmApply(2, region, off)).toBeNull();
    expect(buildMidiRhythmApply(2, region, { grid: 480, strength: 2.0, swing: -0.5 })).toEqual({
      type: 'tidyTrack',
      track: 2,
      from: 3840,
      to: 7680,
      tidy: {
        quantize: { grid: 480, strength: 1, swing: 0 },
        roll: DEFAULT_MIDI_ROLL,
        behind: 0,
        dropTouches: false,
      },
      copy: false,
    });
  });

  it('supports clearing a previously saved non-destructive quantize setting', () => {
    const legacy: Quantize = { grid: 480, strength: 0.7, swing: 0.2 };
    const clearing = midiRhythmState(makeRegion({ quantize: { ...legacy, grid: 0 } }), legacy);
    expect(clearing.clearingLegacy).toBe(true);
    expect(clearing.canApply).toBe(true);
    expect(clearing.applyLabel).toBe('Clear');
  });

  it('disables editing and apply when region.len is zero or negative', () => {
    const zeroLen = makeRegion({ len: 0, quantize: { grid: 480, strength: 0.85, swing: 0 } });
    const zeroState = midiRhythmState(zeroLen, off);
    expect(zeroState.canEdit).toBe(false);
    expect(zeroState.canApply).toBe(false);
    expect(buildMidiRhythmApply(1, zeroLen, zeroLen.quantize)).toBeNull();

    const negLen = makeRegion({ len: -240, quantize: { grid: 480, strength: 0.85, swing: 0 } });
    const negState = midiRhythmState(negLen, off);
    expect(negState.canEdit).toBe(false);
    expect(negState.canApply).toBe(false);
    expect(buildMidiRhythmApply(1, negLen, negLen.quantize)).toBeNull();
  });
});

describe('MidiRhythmBar accessible MIDI markup', () => {
  const off: Quantize = { grid: 0, strength: 0.85, swing: 0 };

  it('labels controls explicitly for MIDI and disables Apply when off or empty', () => {
    const emptyRegion = makeRegion({ notes: [] });
    const emptyHtml = renderToStaticMarkup(
      createElement(MidiRhythmBar, {
        quantize: emptyRegion.quantize,
        state: midiRhythmState(emptyRegion, off),
        onPreview: () => {},
        onCancel: () => {},
        onApply: () => {},
      }),
    );
    expect(emptyHtml).toContain('aria-label="Tidy timing"');
    expect(emptyHtml).toContain('aria-label="MIDI grid"');
    expect(emptyHtml).toContain('No MIDI notes in this block');
    expect(emptyHtml).not.toMatch(/\baudio\b/i);
    expect(emptyHtml).toContain('aria-label="Apply tidy timing"');
    expect(emptyHtml).toContain('disabled=""');

    const previewRegion = makeRegion({ quantize: { grid: 480, strength: 0.6, swing: 0.25 } });
    const previewHtml = renderToStaticMarkup(
      createElement(MidiRhythmBar, {
        quantize: previewRegion.quantize,
        state: midiRhythmState(previewRegion, off),
        onPreview: () => {},
        onCancel: () => {},
        onApply: () => {},
      }),
    );
    expect(previewHtml).toContain('MIDI notes · Live preview');
    expect(previewHtml).toContain('Cancel');
    expect(previewHtml).toContain('aria-label="Apply tidy timing" class="button answer"><span class="button-label">Apply</span></button>');
    expect(previewHtml).not.toContain('disabled=""');
  });
});

describe('end-to-end "Tidy timing" workflow on real WASM core', () => {
  it('previews non-destructively, applies in one undoable step, persists, and preserves outside notes', () => {
    const rig = new TestRig();
    const track1 = rig.session.view.project.tracks[0]!.id;
    const preset = rig.session.view.project.tracks[0]!.patch.id;
    rig.dispatch({ type: 'addTrack', preset });
    const track2 = rig.session.view.project.tracks[1]!.id;

    // Create a selected region and an untouched neighbour on track 1 plus a region on track 2.
    rig.dispatch({ type: 'addRegion', track: track1, start: 0, len: 3840 });
    rig.dispatch({ type: 'addRegion', track: track1, start: 3840, len: 3840 });
    rig.dispatch({ type: 'addRegion', track: track2, start: 0, len: 3840 });
    const selected = rig.session.view.project.tracks[0]!.regions[0]!;
    const neighbour = rig.session.view.project.tracks[0]!.regions[1]!;
    const otherTrackRegion = rig.session.view.project.tracks[1]!.regions[0]!;

    rig.dispatch({ type: 'addNote', region: selected.id, note: { start: 60, len: 360, key: 60, vel: 90, string: 0 } });
    rig.dispatch({ type: 'addNote', region: selected.id, note: { start: 540, len: 360, key: 64, vel: 90, string: 0 } });
    rig.dispatch({ type: 'addNote', region: neighbour.id, note: { start: 70, len: 360, key: 67, vel: 90, string: 0 } });
    rig.dispatch({ type: 'addNote', region: otherTrackRegion.id, note: { start: 80, len: 360, key: 48, vel: 90, string: 0 } });
    rig.dispatch({ type: 'endGesture' });

    const beforeJson = rig.session.projectJson();
    const preview: Quantize = { grid: 480, strength: 0.5, swing: 0.5 };

    // Live non-destructive preview updates audio without overwriting raw MIDI note starts.
    rig.dispatch({ type: 'quantizeRegion', region: selected.id, quantize: preview });
    expect(rig.session.view.project.tracks[0]!.regions[0]!.notes.map((n) => n.start)).toEqual([60, 540]);

    // Explicit apply commits the fix as one undoable edit without double-quantizing.
    const apply = buildMidiRhythmApply(track1, rig.session.view.project.tracks[0]!.regions[0]!, preview);
    expect(apply).not.toBeNull();
    rig.dispatch(apply!);
    rig.dispatch({ type: 'endGesture' });

    const afterRegion = rig.session.view.project.tracks[0]!.regions[0]!;
    expect(afterRegion.quantize.grid).toBe(0);
    expect(afterRegion.notes.map((n) => n.start)).toEqual([30, 550]);
    expect(rig.session.view.project.tracks[0]!.regions[1]!.notes.map((n) => n.start)).toEqual([70]);
    expect(rig.session.view.project.tracks[1]!.regions[0]!.notes.map((n) => n.start)).toEqual([80]);

    // Audible playback renders finite non-silent audio after applying the rhythm fix.
    rig.dispatch({ type: 'seek', tick: 0 });
    rig.dispatch({ type: 'playStop' });
    const rendered = rig.engine.render(0.5);
    expect(rendered.finite).toBe(true);
    expect(rendered.peak).toBeGreaterThan(0.001);
    rig.dispatch({ type: 'playStop' });

    // Persistence round-trip preserves committed MIDI timings.
    const savedJson = rig.session.projectJson();
    rig.dispatch({ type: 'loadProject', json: savedJson });
    expect(rig.session.view.project.tracks[0]!.regions[0]!.notes.map((n) => n.start)).toEqual([30, 550]);

    // Reload original project, re-run preview + apply, and verify single Undo/Redo restores pre-preview state.
    rig.dispatch({ type: 'loadProject', json: beforeJson });
    const freshSelected = rig.session.view.project.tracks[0]!.regions[0]!;
    rig.dispatch({ type: 'quantizeRegion', region: freshSelected.id, quantize: preview });
    rig.dispatch(buildMidiRhythmApply(track1, rig.session.view.project.tracks[0]!.regions[0]!, preview)!);
    rig.dispatch({ type: 'endGesture' });
    expect(rig.session.view.project.tracks[0]!.regions[0]!.notes.map((n) => n.start)).toEqual([30, 550]);

    rig.dispatch({ type: 'undo' });
    expect(rig.session.view.project.tracks[0]!.regions[0]!.notes.map((n) => n.start)).toEqual([60, 540]);
    expect(rig.session.view.project.tracks[0]!.regions[0]!.quantize.grid).toBe(0);

    rig.dispatch({ type: 'redo' });
    expect(rig.session.view.project.tracks[0]!.regions[0]!.notes.map((n) => n.start)).toEqual([30, 550]);
  });

  it('preserves open quantize preview across playStop and seek for Cancel and 1-step Undo', () => {
    const rig = new TestRig();
    const track = rig.session.view.project.tracks[0]!.id;
    rig.dispatch({ type: 'addRegion', track, start: 0, len: 3840 });
    const region = rig.session.view.project.tracks[0]!.regions[0]!;
    rig.dispatch({ type: 'addNote', region: region.id, note: { start: 60, len: 360, key: 60, vel: 90, string: 0 } });
    rig.dispatch({ type: 'addNote', region: region.id, note: { start: 540, len: 360, key: 64, vel: 90, string: 0 } });
    const cleanJson = rig.session.projectJson();
    rig.dispatch({ type: 'loadProject', json: cleanJson });
    const beforeJson = rig.session.projectJson();
    expect(rig.session.view.canUndo).toBe(false);

    // Auditioning playback mid-preview and then cancelling leaves zero undo steps and exact pre-preview state.
    const initial = rig.session.view.project.tracks[0]!.regions[0]!.quantize;
    const preview: Quantize = { grid: 480, strength: 0.5, swing: 0.5 };
    rig.dispatch({ type: 'quantizeRegion', region: region.id, quantize: preview });
    rig.dispatch({ type: 'playStop' });
    rig.dispatch({ type: 'playStop' });
    rig.dispatch({ type: 'seek', tick: 480 });
    rig.dispatch({ type: 'quantizeRegion', region: region.id, quantize: initial });
    rig.dispatch({ type: 'endGesture' });
    expect(rig.session.view.canUndo).toBe(false);
    expect(rig.session.projectJson()).toBe(beforeJson);

    // Auditioning playback mid-preview and then applying collapses into one undo step.
    rig.dispatch({ type: 'quantizeRegion', region: region.id, quantize: preview });
    rig.dispatch({ type: 'playStop' });
    rig.dispatch({ type: 'seek', tick: 240 });
    rig.dispatch({ type: 'playStop' });
    const apply = buildMidiRhythmApply(track, rig.session.view.project.tracks[0]!.regions[0]!, preview)!;
    rig.dispatch(apply);
    rig.dispatch({ type: 'endGesture' });
    expect(rig.session.view.project.tracks[0]!.regions[0]!.notes.map((n) => n.start)).toEqual([30, 550]);

    rig.dispatch({ type: 'undo' });
    expect(rig.session.view.canUndo).toBe(false);
    expect(rig.session.view.project.tracks[0]!.regions[0]!.quantize).toEqual(initial);
    expect(rig.session.view.project.tracks[0]!.regions[0]!.notes.map((n) => n.start)).toEqual([60, 540]);
  });
});

// Minimal Node DOM shim for testing real React 19 ActionBar/TidyPanel lifecycles against TestRig.
type DomListener = { fn: (event: ShimEvent) => void; capture: boolean };

class ShimEvent {
  type: string;
  bubbles: boolean;
  cancelable: boolean;
  key: string;
  button = 0;
  detail = 1;
  target: unknown = null;
  currentTarget: unknown = null;
  defaultPrevented = false;
  stopped = false;
  stoppedImmediate = false;
  constructor(type: string, init: { bubbles?: boolean; cancelable?: boolean; key?: string } = {}) {
    this.type = type;
    this.bubbles = init.bubbles ?? true;
    this.cancelable = init.cancelable ?? true;
    this.key = init.key ?? '';
  }
  preventDefault(): void {
    if (this.cancelable) this.defaultPrevented = true;
  }
  stopPropagation(): void {
    this.stopped = true;
  }
  stopImmediatePropagation(): void {
    this.stopped = true;
    this.stoppedImmediate = true;
  }
}

class ShimTarget {
  #listeners = new Map<string, DomListener[]>();
  /** Register an event listener with capture support. */
  addEventListener(type: string, fn: (event: ShimEvent) => void, opts?: boolean | { capture?: boolean }): void {
    const capture = typeof opts === 'boolean' ? opts : Boolean(opts?.capture);
    const list = this.#listeners.get(type) ?? [];
    list.push({ fn, capture });
    this.#listeners.set(type, list);
  }
  /** Remove a previously registered event listener. */
  removeEventListener(type: string, fn: (event: ShimEvent) => void, opts?: boolean | { capture?: boolean }): void {
    const capture = typeof opts === 'boolean' ? opts : Boolean(opts?.capture);
    const list = this.#listeners.get(type);
    if (!list) return;
    this.#listeners.set(
      type,
      list.filter((entry) => !(entry.fn === fn && entry.capture === capture)),
    );
  }
  /** Return listeners matching type and phase. */
  listenersFor(type: string, capture: boolean): DomListener[] {
    return [...(this.#listeners.get(type) ?? [])].filter((entry) => entry.capture === capture);
  }
  /** Dispatch a DOM event on this target. */
  dispatchEvent(event: ShimEvent): boolean {
    return dispatchPath([this], event);
  }
}

class ShimNode extends ShimTarget {
  nodeType: number;
  nodeName: string;
  ownerDocument: ShimDocument | null = null;
  parentNode: ShimNode | null = null;
  childNodes: ShimNode[] = [];
  nodeValue: string | null = null;
  constructor(nodeType: number, nodeName: string) {
    super();
    this.nodeType = nodeType;
    this.nodeName = nodeName;
  }
  get firstChild(): ShimNode | null {
    return this.childNodes[0] ?? null;
  }
  get lastChild(): ShimNode | null {
    return this.childNodes[this.childNodes.length - 1] ?? null;
  }
  get nextSibling(): ShimNode | null {
    if (!this.parentNode) return null;
    const i = this.parentNode.childNodes.indexOf(this);
    return i >= 0 ? this.parentNode.childNodes[i + 1] ?? null : null;
  }
  get previousSibling(): ShimNode | null {
    if (!this.parentNode) return null;
    const i = this.parentNode.childNodes.indexOf(this);
    return i > 0 ? this.parentNode.childNodes[i - 1] ?? null : null;
  }
  get isConnected(): boolean {
    let cur: ShimNode | null = this;
    while (cur) {
      if (cur === this.ownerDocument) return true;
      cur = cur.parentNode;
    }
    return false;
  }
  get textContent(): string {
    if (this.nodeType === 3 || this.nodeType === 8) return this.nodeValue ?? '';
    return this.childNodes.map((child) => child.textContent).join('');
  }
  set textContent(value: string) {
    this.childNodes = [];
    if (this.nodeType === 3 || this.nodeType === 8) this.nodeValue = value;
    else if (value) this.appendChild(new ShimText(value, this.ownerDocument));
  }
  /** Append a child node, detaching from any previous parent. */
  appendChild<T extends ShimNode>(child: T): T {
    return this.insertBefore(child, null);
  }
  /** Insert a node (or fragment) before refChild. */
  insertBefore<T extends ShimNode>(child: T, refChild: ShimNode | null): T {
    if (child.nodeType === 11) {
      const items = [...child.childNodes];
      for (const item of items) this.insertBefore(item, refChild);
      return child;
    }
    if (child.parentNode) child.parentNode.removeChild(child);
    child.parentNode = this;
    child.ownerDocument = this.ownerDocument ?? (this.nodeType === 9 ? (this as unknown as ShimDocument) : null);
    const idx = refChild ? this.childNodes.indexOf(refChild) : -1;
    if (idx >= 0) this.childNodes.splice(idx, 0, child);
    else this.childNodes.push(child);
    return child;
  }
  /** Remove a child node. */
  removeChild<T extends ShimNode>(child: T): T {
    const idx = this.childNodes.indexOf(child);
    if (idx >= 0) this.childNodes.splice(idx, 1);
    child.parentNode = null;
    return child;
  }
}

class ShimText extends ShimNode {
  constructor(text: string, ownerDocument: ShimDocument | null) {
    super(3, '#text');
    this.nodeValue = text;
    this.ownerDocument = ownerDocument;
  }
}

class ShimElement extends ShimNode {
  tagName: string;
  attributes = new Map<string, string>();
  style: Record<string, unknown> = {
    setProperty(name: string, value: string) {
      this[name] = value;
    },
    removeProperty(name: string) {
      delete this[name];
    },
    getPropertyValue(name: string) {
      return typeof this[name] === 'string' ? (this[name] as string) : '';
    },
  };
  disabled = false;
  tabIndex = 0;
  scrollTop = 0;
  offsetWidth = 0;
  /** Nothing is laid out here. */
  getBoundingClientRect() {
    return { left: 0, top: 0, right: 0, bottom: 0, width: 0, height: 0 };
  }
  contains(other: ShimNode | null): boolean {
    for (let cur = other; cur; cur = cur.parentNode) if (cur === this) return true;
    return false;
  }
  constructor(tag: string, ownerDocument: ShimDocument | null) {
    super(1, tag.toUpperCase());
    this.tagName = tag.toUpperCase();
    this.ownerDocument = ownerDocument;
  }
  get className(): string {
    return this.attributes.get('class') ?? '';
  }
  set className(value: string) {
    this.setAttribute('class', value);
  }
  set innerHTML(value: string) {
    if (value === '') this.childNodes = [];
  }
  /** Set an attribute and sync disabled property. */
  setAttribute(name: string, value: string): void {
    this.attributes.set(name, String(value));
    if (name === 'disabled') this.disabled = true;
  }
  /** Remove an attribute and sync disabled property. */
  removeAttribute(name: string): void {
    this.attributes.delete(name);
    if (name === 'disabled') this.disabled = false;
  }
  getAttribute(name: string): string | null {
    return this.attributes.get(name) ?? null;
  }
  hasAttribute(name: string): boolean {
    return this.attributes.has(name);
  }
  /** Check simple tag, class, or attribute selectors used by UI controls. */
  matches(selector: string): boolean {
    return selector.split(',').some((part) => {
      const sel = part.trim();
      if (!sel) return false;
      if (sel.startsWith('.')) return this.className.split(/\s+/).includes(sel.slice(1));
      const attr = /^\[([^=\]]+)(?:="([^"]*)")?\]$/.exec(sel);
      if (attr) return attr[2] === undefined ? this.hasAttribute(attr[1]!) : this.getAttribute(attr[1]!) === attr[2];
      return this.tagName.toLowerCase() === sel.toLowerCase();
    });
  }
  /** Walk ancestors to find closest matching element. */
  closest(selector: string): ShimElement | null {
    let cur: ShimNode | null = this;
    while (cur && cur instanceof ShimElement) {
      if (cur.matches(selector)) return cur;
      cur = cur.parentNode;
    }
    return null;
  }
  /** Find all descendant elements matching a selector. */
  querySelectorAll(selector: string): ShimElement[] {
    const hits: ShimElement[] = [];
    const walk = (node: ShimNode) => {
      for (const child of node.childNodes) {
        if (child instanceof ShimElement) {
          if (child.matches(selector)) hits.push(child);
          walk(child);
        }
      }
    };
    walk(this);
    return hits;
  }
  /** Find the first descendant element matching a selector. */
  querySelector(selector: string): ShimElement | null {
    return this.querySelectorAll(selector)[0] ?? null;
  }
  /** Move activeElement to this element. */
  focus(): void {
    if (this.ownerDocument) this.ownerDocument.activeElement = this;
  }
  /** Trigger a bubbling click event when enabled. */
  click(): void {
    if (this.disabled) return;
    this.dispatchEvent(new ShimEvent('click', { bubbles: true, cancelable: true }));
  }
  /** Dispatch a DOM event up through ancestors, document, and window. */
  override dispatchEvent(event: ShimEvent): boolean {
    const path: ShimTarget[] = [];
    let cur: ShimNode | null = this;
    while (cur) {
      path.push(cur);
      cur = cur.parentNode;
    }
    if (this.ownerDocument?.defaultView) path.push(this.ownerDocument.defaultView);
    return dispatchPath(path.reverse(), event, this);
  }
}

class ShimDocument extends ShimNode {
  documentElement: ShimElement;
  body: ShimElement;
  activeElement: ShimElement;
  defaultView: ShimWindow;
  constructor(win: ShimWindow) {
    super(9, '#document');
    this.defaultView = win;
    this.ownerDocument = this;
    this.documentElement = new ShimElement('html', this);
    this.body = new ShimElement('body', this);
    this.documentElement.appendChild(this.body);
    this.appendChild(this.documentElement);
    this.activeElement = this.body;
  }
  createElement(tag: string): ShimElement {
    return new ShimElement(tag, this);
  }
  createElementNS(_ns: string, tag: string): ShimElement {
    return new ShimElement(tag, this);
  }
  createTextNode(text: string): ShimText {
    return new ShimText(text, this);
  }
  createComment(text: string): ShimNode {
    const comment = new ShimNode(8, '#comment');
    comment.nodeValue = text;
    comment.ownerDocument = this;
    return comment;
  }
  createDocumentFragment(): ShimNode {
    const frag = new ShimNode(11, '#document-fragment');
    frag.ownerDocument = this;
    return frag;
  }
  querySelector(selector: string): ShimElement | null {
    return this.documentElement.querySelector(selector);
  }
  querySelectorAll(selector: string): ShimElement[] {
    return this.documentElement.querySelectorAll(selector);
  }
  override dispatchEvent(event: ShimEvent): boolean {
    return dispatchPath([this.defaultView, this], event, this);
  }
}

class ShimWindow extends ShimTarget {
  document: ShimDocument;
  HTMLIFrameElement = class HTMLIFrameElement {};
  ShadowRoot = class ShadowRoot {};
  constructor() {
    super();
    this.document = new ShimDocument(this);
  }
  override dispatchEvent(event: ShimEvent): boolean {
    return dispatchPath([this], event, this);
  }
}

/** Run DOM capture and bubble phases along top-down path. */
function dispatchPath(topDown: ShimTarget[], event: ShimEvent, target: unknown = topDown[topDown.length - 1]): boolean {
  event.target = target;
  for (const node of topDown) {
    event.currentTarget = node;
    for (const entry of node.listenersFor(event.type, true)) {
      entry.fn(event);
      if (event.stoppedImmediate) return !event.defaultPrevented;
    }
    if (event.stopped) return !event.defaultPrevented;
  }
  const bubbleUp = event.bubbles ? [...topDown].reverse() : [topDown[topDown.length - 1]!];
  for (const node of bubbleUp) {
    event.currentTarget = node;
    for (const entry of node.listenersFor(event.type, false)) {
      entry.fn(event);
      if (event.stoppedImmediate) return !event.defaultPrevented;
    }
    if (event.stopped) return !event.defaultPrevented;
  }
  return !event.defaultPrevented;
}

/** Install minimal global DOM shims and return a cleanup function. */
function installDomShim() {
  const win = new ShimWindow();
  const prev = {
    window: globalThis.window,
    document: globalThis.document,
    Element: globalThis.Element,
    HTMLElement: globalThis.HTMLElement,
    Node: globalThis.Node,
    KeyboardEvent: globalThis.KeyboardEvent,
    requestAnimationFrame: globalThis.requestAnimationFrame,
    cancelAnimationFrame: globalThis.cancelAnimationFrame,
    ResizeObserver: globalThis.ResizeObserver,
    getComputedStyle: globalThis.getComputedStyle,
    innerWidth: globalThis.innerWidth,
    innerHeight: globalThis.innerHeight,
    actEnv: (globalThis as Record<string, unknown>).IS_REACT_ACT_ENVIRONMENT,
  };
  Object.assign(globalThis, {
    window: win,
    document: win.document,
    Element: ShimElement,
    HTMLElement: ShimElement,
    Node: ShimNode,
    KeyboardEvent: ShimEvent,
    requestAnimationFrame: () => 1,
    cancelAnimationFrame: () => {},
    // What a menu measures itself with.
    ResizeObserver: class {
      observe(): void {}
      disconnect(): void {}
    },
    getComputedStyle: () => ({ getPropertyValue: () => '' }),
    innerWidth: 1536,
    innerHeight: 864,
    IS_REACT_ACT_ENVIRONMENT: true,
  });
  return () => {
    Object.assign(globalThis, {
      window: prev.window,
      document: prev.document,
      Element: prev.Element,
      HTMLElement: prev.HTMLElement,
      Node: prev.Node,
      KeyboardEvent: prev.KeyboardEvent,
      requestAnimationFrame: prev.requestAnimationFrame,
      cancelAnimationFrame: prev.cancelAnimationFrame,
      ResizeObserver: prev.ResizeObserver,
      getComputedStyle: prev.getComputedStyle,
      innerWidth: prev.innerWidth,
      innerHeight: prev.innerHeight,
      IS_REACT_ACT_ENVIRONMENT: prev.actEnv,
    });
  };
}

/** Build a Studio adapter backed by TestRig for real React lifecycle tests. */
function makeRigStudio(rig: TestRig) {
  const listeners = new Set<() => void>();
  const dispatched: Action[] = [];
  const studio = {
    catalog: rig.session.catalog(),
    get view(): SessionView {
      return rig.session.view;
    },
    status: emptyStatus(),
    audio: { state: 'running' as const },
    link: { state: 'unsupported' as const, message: '', ports: [] },
    jam: null,
    tuner: {
      state: { open: false, source: 'guitar' as const, reading: null, message: null, mic: 'idle' as const },
      subscribe: () => () => {},
    },
    ai: {
      state: { designer: null },
      subscribe: () => () => {},
      open: async () => {},
    },
    instruments: new Map(),
    subscribe(listener: () => void) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    playheadTick: () => 0,
    dispatch(action: Action) {
      dispatched.push(action);
      rig.dispatch(action);
      for (const listener of listeners) listener();
    },
    openTuner() {},
    closeTuner() {},
  } as unknown as Studio;
  return { studio, dispatched };
}

describe('ActionBar and TidyPanel React lifecycle regressions', () => {
  let restoreDom: (() => void) | null = null;
  let root: ReturnType<typeof createRoot> | null = null;

  afterEach(async () => {
    if (root) {
      await act(async () => {
        root!.unmount();
      });
      root = null;
    }
    restoreDom?.();
    restoreDom = null;
  });

  /** Create two MIDI regions on track 1 and clear the initial undo history. */
  const setupTwoRegions = () => {
    const rig = new TestRig();
    const track = rig.session.view.project.tracks[0]!.id;
    rig.dispatch({ type: 'addRegion', track, start: 0, len: 3840 });
    rig.dispatch({ type: 'addRegion', track, start: 3840, len: 3840 });
    const [rA, rB] = rig.session.view.project.tracks[0]!.regions;
    rig.dispatch({ type: 'addNote', region: rA!.id, note: { start: 60, len: 360, key: 60, vel: 90, string: 0 } });
    rig.dispatch({ type: 'addNote', region: rB!.id, note: { start: 540, len: 360, key: 64, vel: 90, string: 0 } });
    rig.dispatch({ type: 'loadProject', json: rig.session.projectJson() });
    return { rig, ...makeRigStudio(rig) };
  };

  /** Find a rendered button by visible text. */
  const buttonWithText = (container: ShimElement, label: string) =>
    container.querySelectorAll('button').find((btn) => btn.textContent.trim() === label);

  /** Subscribe to SessionView just like ArrangeView/EditorPanel so prop updates re-render children. */
  function LiveActionBar({ index }: { index: number }) {
    const project = useView((view) => view.project);
    const track = project.tracks[0]!;
    return createElement(ActionBar, { place: { track, region: track.regions[index]! }, onEdit: () => {} });
  }

  /** Subscribe to SessionView for direct TidyPanel tests without a key prop. */
  function LiveTidyPanel({ index, onDone }: { index: number; onDone: () => void }) {
    const project = useView((view) => view.project);
    const track = project.tracks[0]!;
    return createElement(TidyPanel, { trackId: track.id, region: track.regions[index]!, onDone });
  }

  it('reverts uncommitted preview on Region A when switching directly to Region B', async () => {
    restoreDom = installDomShim();
    const { rig, studio } = setupTwoRegions();
    const regionAt = (index: number) => rig.session.view.project.tracks[0]!.regions[index]!;

    const container = document.createElement('div') as unknown as ShimElement;
    document.body.appendChild(container as unknown as Node);
    root = createRoot(container as unknown as Element);

    await act(async () => {
      root!.render(createElement(StudioProvider, { studio, children: createElement(LiveActionBar, { index: 0 }) }));
    });
    // It stands behind More, and the menu lies over the page and not in the bar.
    await act(async () => {
      buttonWithText(container, 'More')!.click();
    });
    await act(async () => {
      buttonWithText(document.body as unknown as ShimElement, 'Tidy timing')!.click();
    });
    await act(async () => {
      buttonWithText(container, '1/8')!.click();
    });
    expect(regionAt(0).quantize.grid).toBe(480);

    // Switching selected region while TidyPanel is open must revert Region A and leave no undo step.
    await act(async () => {
      root!.render(createElement(StudioProvider, { studio, children: createElement(LiveActionBar, { index: 1 }) }));
    });
    expect(regionAt(0).quantize.grid).toBe(0);
    expect(rig.session.view.canUndo).toBe(false);
    expect(buttonWithText(container, 'More')).toBeDefined();
  });

  it('isolates region refs even when TidyPanel switches region.id without a key prop', async () => {
    restoreDom = installDomShim();
    const { rig, studio } = setupTwoRegions();
    const regionAt = (index: number) => rig.session.view.project.tracks[0]!.regions[index]!;

    const container = document.createElement('div') as unknown as ShimElement;
    document.body.appendChild(container as unknown as Node);
    root = createRoot(container as unknown as Element);

    await act(async () => {
      root!.render(createElement(StudioProvider, { studio, children: createElement(LiveTidyPanel, { index: 0, onDone: () => {} }) }));
    });
    await act(async () => {
      buttonWithText(container, '1/8')!.click();
    });
    expect(regionAt(0).quantize.grid).toBe(480);

    await act(async () => {
      root!.render(createElement(StudioProvider, { studio, children: createElement(LiveTidyPanel, { index: 1, onDone: () => {} }) }));
    });
    expect(regionAt(0).quantize.grid).toBe(0);
    expect(rig.session.view.canUndo).toBe(false);
  });

  it('captures Escape before bubbling listeners, yields to .sheet/.popover, and cleans up on unmount', async () => {
    restoreDom = installDomShim();
    const { rig, studio } = setupTwoRegions();
    const regionAt = (index: number) => rig.session.view.project.tracks[0]!.regions[index]!;
    const bubbleEscape = vi.fn();
    window.addEventListener('keydown', bubbleEscape as unknown as EventListener);

    const container = document.createElement('div') as unknown as ShimElement;
    document.body.appendChild(container as unknown as Node);
    root = createRoot(container as unknown as Element);
    const onDone = vi.fn();

    await act(async () => {
      root!.render(createElement(StudioProvider, { studio, children: createElement(LiveTidyPanel, { index: 0, onDone }) }));
    });
    await act(async () => {
      buttonWithText(container, '1/8')!.click();
    });
    expect(regionAt(0).quantize.grid).toBe(480);

    // An open .sheet or .popover must take Escape precedence over TidyPanel.
    const sheet = document.createElement('div') as unknown as ShimElement;
    sheet.className = 'sheet';
    document.body.appendChild(sheet as unknown as Node);
    await act(async () => {
      document.body.dispatchEvent(new ShimEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }) as unknown as Event);
    });
    expect(onDone).not.toHaveBeenCalled();
    expect(regionAt(0).quantize.grid).toBe(480);
    expect(bubbleEscape).toHaveBeenCalledTimes(1);

    // Removing the sheet lets TidyPanel capture Escape, revert preview, and stop bubbling.
    document.body.removeChild(sheet as unknown as Node);
    await act(async () => {
      document.body.dispatchEvent(new ShimEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }) as unknown as Event);
    });
    expect(onDone).toHaveBeenCalledTimes(1);
    expect(regionAt(0).quantize.grid).toBe(0);
    expect(rig.session.view.canUndo).toBe(false);
    expect(bubbleEscape).toHaveBeenCalledTimes(1);

    // Unmounting removes the window capture listener cleanly.
    await act(async () => {
      root!.unmount();
    });
    root = null;
    await act(async () => {
      document.body.dispatchEvent(new ShimEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }) as unknown as Event);
    });
    expect(bubbleEscape).toHaveBeenCalledTimes(2);
    window.removeEventListener('keydown', bubbleEscape as unknown as EventListener);
  });

  it('guards rapid synchronous double-click on Apply and Cancel', async () => {
    restoreDom = installDomShim();
    const { rig, studio, dispatched } = setupTwoRegions();
    const regionAt = (index: number) => rig.session.view.project.tracks[0]!.regions[index]!;

    const container = document.createElement('div') as unknown as ShimElement;
    document.body.appendChild(container as unknown as Node);
    root = createRoot(container as unknown as Element);
    const onDone = vi.fn();

    await act(async () => {
      root!.render(createElement(StudioProvider, { studio, children: createElement(LiveTidyPanel, { index: 0, onDone }) }));
    });
    await act(async () => {
      buttonWithText(container, '1/8')!.click();
    });
    const applyBtn = buttonWithText(container, 'Apply')!;
    await act(async () => {
      applyBtn.click();
      applyBtn.click();
    });
    expect(onDone).toHaveBeenCalledTimes(1);
    expect(dispatched.filter((action) => action.type === 'tidyTrack')).toHaveLength(1);
    expect(regionAt(0).quantize.grid).toBe(0);

    // Rapid synchronous double-click on Cancel also reverts and invokes onDone once.
    const onCancelDone = vi.fn();
    await act(async () => {
      root!.render(createElement(StudioProvider, { studio, children: createElement(LiveTidyPanel, { index: 1, onDone: onCancelDone }) }));
    });
    await act(async () => {
      buttonWithText(container, '1/8')!.click();
    });
    const beforeCancelCount = dispatched.length;
    const cancelBtn = buttonWithText(container, 'Cancel')!;
    await act(async () => {
      cancelBtn.click();
      cancelBtn.click();
    });
    expect(onCancelDone).toHaveBeenCalledTimes(1);
    expect(dispatched.slice(beforeCancelCount).filter((action) => action.type === 'quantizeRegion')).toHaveLength(1);
    expect(regionAt(1).quantize.grid).toBe(0);
  });
});
