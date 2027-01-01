/** Minimal Node DOM shim for testing real React 19 lifecycles against TestRig, without a browser. */
import type { Action, SessionView } from '../../src/core/model';
import { emptyStatus } from '../../src/core/status';
import type { Studio } from '../../src/core/studio';
import type { TestRig } from './core';

type DomListener = { fn: (event: ShimEvent) => void; capture: boolean };

export class ShimEvent {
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

export class ShimTarget {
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

export class ShimNode extends ShimTarget {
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

export class ShimElement extends ShimNode {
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
  toggleAttribute(name: string, isOn = !this.hasAttribute(name)): boolean {
    if (isOn) this.setAttribute(name, '');
    else this.removeAttribute(name);
    return isOn;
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

export class ShimDocument extends ShimNode {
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

export class ShimWindow extends ShimTarget {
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

/**
 * The history of the browser, whose way back closes a menu. It is counted a moment after the menu is gone, when a test
 * may be over already, so it is there for good.
 */
Object.assign(globalThis, {
  history: {
    state: null as unknown,
    pushState(state: unknown) { this.state = state; },
    replaceState(state: unknown) { this.state = state; },
    go(): void {},
  },
  addEventListener: (): void => {},
});

/** Install minimal global DOM shims and return a cleanup function. */
export function installDomShim() {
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
    MutationObserver: globalThis.MutationObserver,
    DOMRect: globalThis.DOMRect,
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
    // What the foot of Arrange keeps the focus with.
    MutationObserver: class {
      observe(): void {}
      disconnect(): void {}
    },
    DOMRect: class {
      constructor(readonly x = 0, readonly y = 0, readonly width = 0, readonly height = 0) {}
      get left() { return this.x; }
      get top() { return this.y; }
      get right() { return this.x + this.width; }
      get bottom() { return this.y + this.height; }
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
      MutationObserver: prev.MutationObserver,
      DOMRect: prev.DOMRect,
      getComputedStyle: prev.getComputedStyle,
      innerWidth: prev.innerWidth,
      innerHeight: prev.innerHeight,
      IS_REACT_ACT_ENVIRONMENT: prev.actEnv,
    });
  };
}

/** Build a Studio adapter backed by TestRig for real React lifecycle tests. */
export function makeRigStudio(rig: TestRig) {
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
