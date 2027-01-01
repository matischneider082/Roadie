/**
 * Finds connected MIDI controllers (keyboards or MIDI guitars), keeps them open, and forwards messages straight
 * to `onMessage` without React overhead.
 *
 * Multi-port Jamstik hardware exposes two inputs (e.g. "Jamstik" and "MIDIIN2 (Jamstik)" on Windows), so both
 * are opened automatically and the first port to send a note becomes the active leader.
 */

export interface MidiPort {
  id: string;
  name: string;
}

/** No browser on this `device` has MIDI, none has it on this `page`, or only this `browser` lacks it. */
type Lack = 'device' | 'page' | 'browser';
/** `blocked` in the browser's settings, its question left `unanswered`, or allowed and yet `failed` to start. */
type Refusal = 'blocked' | 'unanswered' | 'failed';

export interface MidiLink {
  /**
   * `askPermission`: the browser will ask when `connect()` is called. `none`: nothing plugged in.
   * `busy`: the port exists but could not be opened.
   */
  state: 'unsupported' | 'askPermission' | 'denied' | 'none' | 'connected' | 'busy';
  /** Why it is `unsupported` or `denied`. */
  reason?: Lack | Refusal;
  /** `connect()` is at work on it. Said even when it will change nothing, so that a retry is seen. */
  trying?: boolean;
  /** The port in use, or the one that is busy. */
  name?: string;
  isJamstik?: boolean;
  /** Plain words for the user, when there is something to do. */
  message?: string;
  /** Every input that can be chosen. */
  ports: MidiPort[];
  /** Id of the port the user picked. Undefined while the choice is automatic. */
  selected?: string;
}

export interface MidiHandlers {
  /** One channel message: note, bend, controller, pressure or program change. */
  message(status: number, data1: number, data2: number, timeStamp: number): void;
  /** The device went away or was swapped; its notes will never end by themselves. */
  lost(): void;
  change(link: MidiLink): void;
}

const isJamstik = (name: string) => /jamstik/i.test(name);
/** Cables between programs, which are always there and never the guitar. */
const isVirtual = (name: string) => /loop|through|virtual/i.test(name);

/** The device's own name, whichever of its inputs this is: "MIDIIN2 (Jamstik)" is a Jamstik. */
export const deviceName = (name: string) => /^MIDIIN\d+ \((.+)\)$/.exec(name)?.[1] ?? name;

/**
 * The inputs to listen to when the user has not chosen one: all of the Jamstik's. Without a Jamstik,
 * stay with `current`, else take the first.
 */
export function automaticPorts<P extends MidiPort>(ports: readonly P[], current?: string): P[] {
  const jamstiks = ports.filter((p) => isJamstik(p.name));
  if (jamstiks.length > 0) return jamstiks;
  const others = ports.filter((p) => !isVirtual(p.name));
  const one = others.find((p) => p.id === current) ?? others[0];
  return one ? [one] : [];
}

/** Actionable recovery copy when another program holds an exclusive lock on a MIDI controller port. */
function busyMessage(name: string): string {
  return (
    `${deviceName(name)} is in use by another program, such as a DAW, companion app, or the Roadie desktop app. ` +
    'Close it and try again. If that does not help, unplug your MIDI controller and plug it back in.'
  );
}

export class MidiInputs {
  link: MidiLink = { state: 'askPermission', ports: [] };
  #handlers: MidiHandlers;
  #access: MIDIAccess | null = null;
  #open: MIDIInput[] = [];
  /** The open input that is being played: the first one that sent a note. */
  #leader: MIDIInput | null = null;
  #selected: string | undefined;
  /** Bumped by every refresh, so that a slow one does not overwrite a newer one. */
  #refreshes = 0;
  #connecting: Promise<void> | null = null;
  /** The browser's settings for this page, which tell when they are changed. */
  #settings: PermissionStatus | null = null;
  #isDisposed = false;

  constructor(handlers: MidiHandlers, selected?: string) {
    this.#handlers = handlers;
    this.#selected = selected;
    if (!('requestMIDIAccess' in navigator)) this.link = unsupported();
  }

  /** Connect now if the user has allowed it before, without asking. */
  async connectIfAllowed(): Promise<void> {
    if (this.link.state === 'unsupported') return;
    const permission = await this.#permission();
    if (permission === 'granted') await this.connect();
    if (permission === 'denied') this.#set(this.#denied('blocked'));
  }

  /** Ask for permission if needed, then connect. Call again to retry. Never rejects. */
  connect(): Promise<void> {
    this.#connecting ??= this.#attempt().finally(() => (this.#connecting = null));
    return this.#connecting;
  }

  /** Use this port, or null to choose automatically. */
  choose(id: string | null): void {
    this.#selected = id ?? undefined;
    if (this.#access) void this.#refresh();
    else this.#set({ ...this.link, selected: this.#selected });
  }

  dispose(): void {
    this.#isDisposed = true;
    this.#refreshes++;
    if (this.#settings) this.#settings.onchange = null;
    if (this.#access) this.#access.onstatechange = null;
    this.#access = null;
    this.#release();
  }

  async #attempt(): Promise<void> {
    const { state } = this.link;
    if (state === 'unsupported') return;
    if (state !== 'connected' && state !== 'none') this.#set({ ...this.link, trying: true });
    await this.#requestAccess();
    this.#set({ ...this.link, trying: undefined });
  }

  async #requestAccess(): Promise<void> {
    try {
      this.#access ??= await navigator.requestMIDIAccess({ sysex: false });
    } catch (error) {
      console.warn('MIDI access was refused', error);
      this.#set(this.#denied(refusal(error, await this.#permission())));
      return;
    }
    if (this.#isDisposed) return;
    this.#access.onstatechange = () => void this.#refresh();
    await this.#refresh();
  }

  /** What the browser's settings say, or nothing when it cannot tell. A change there is followed without a reload. */
  async #permission(): Promise<PermissionState | undefined> {
    try {
      const settings = await navigator.permissions.query({ name: 'midi' as PermissionName });
      if (this.#settings) this.#settings.onchange = null;
      this.#settings = settings;
      if (!this.#isDisposed) settings.onchange = () => this.#follow(settings.state);
      return settings.state;
    } catch {
      return undefined;
    }
  }

  #follow(permission: PermissionState): void {
    if (this.#access) return;
    if (permission === 'granted') void this.connect();
    else if (permission === 'denied') this.#set(this.#denied('blocked'));
    else this.#set({ state: 'askPermission', ports: [], selected: this.#selected });
  }

  async #refresh(): Promise<void> {
    if (!this.#access) return;
    const refresh = ++this.#refreshes;
    const inputs = [...this.#access.inputs.values()];
    const named = inputs.map((input) => ({ id: input.id, name: input.name ?? 'MIDI input', input }));
    const present = named.filter((p) => p.input.state === 'connected');
    const chosen = this.#pick(present);
    const ports = present.map(({ id, name }) => ({ id, name }));
    const base = { ports, selected: this.#selected };

    if (this.#open.some((input) => !chosen.some((p) => p.input === input))) this.#release();
    if (chosen.length === 0) {
      // Chrome on Windows lists a port it could not open as "disconnected". An unplugged one looks
      // the same, but only when it was plugged in earlier; either way this is the best advice.
      const [stuck] = this.#pick(named.filter((p) => isJamstik(p.name)));
      this.#set(stuck ? this.#busy(stuck.name, base) : { state: 'none', ...base });
      return;
    }
    let taken: string | undefined;
    for (const { input, name } of chosen) {
      if (this.#open.includes(input)) continue;
      const opened = await open(input);
      if (refresh !== this.#refreshes) return;
      if (opened) {
        this.#open.push(input);
        input.onmidimessage = (event) => this.#receive(input, event);
      } else taken ??= name;
    }
    // While one of the guitar's inputs is taken, only a note tells that it is the other one.
    const { name } = chosen[0]!;
    if (taken !== undefined && !this.#leader) this.#set(this.#busy(taken, base));
    else this.#set({ state: 'connected', name: deviceName(name), isJamstik: isJamstik(name), ...base });
  }

  #pick<P extends MidiPort>(ports: readonly P[]): P[] {
    const selected = ports.find((p) => p.id === this.#selected);
    return selected ? [selected] : automaticPorts(ports, this.#open[0]?.id);
  }

  #release(): void {
    if (this.#open.length === 0) return;
    for (const input of this.#open) {
      input.onmidimessage = null;
      input.close().catch(() => {});
    }
    this.#open = [];
    this.#leader = null;
    this.#handlers.lost();
  }

  #receive(input: MIDIInput, { data, timeStamp }: MIDIMessageEvent): void {
    if (!data || (this.#leader && this.#leader !== input)) return;
    const status = data[0] ?? 0;
    // System messages (clock, active sensing, SysEx) are of no use to the engine.
    if (status < 0x80 || status >= 0xf0) return;
    const data2 = data[2] ?? 0;
    if (!this.#leader && (status & 0xf0) === 0x90 && data2 > 0) {
      this.#leader = input;
      if (this.link.state === 'busy') void this.#refresh();
    }
    this.#handlers.message(status, data[1] ?? 0, data2, timeStamp);
  }

  #busy(name: string, base: Pick<MidiLink, 'ports' | 'selected'>): MidiLink {
    return { state: 'busy', name: deviceName(name), isJamstik: isJamstik(name), message: busyMessage(name), ...base };
  }

  #denied(reason: Refusal): MidiLink {
    return { state: 'denied', reason, message: REFUSED[reason](), ports: [], selected: this.#selected };
  }

  #set(link: MidiLink): void {
    if (JSON.stringify(link) === JSON.stringify(this.link)) return;
    this.link = link;
    this.#handlers.change(link);
  }
}

/** False when the port is taken: Windows lets only one program use a MIDI port. */
async function open(input: MIDIInput): Promise<boolean> {
  try {
    await input.open();
    return input.connection === 'open';
  } catch (error) {
    console.warn(`Could not open ${input.name}`, error);
    return false;
  }
}

function refusal(error: unknown, permission: PermissionState | undefined): Refusal {
  if (permission === 'denied') return 'blocked';
  if (!(error instanceof DOMException) || !['NotAllowedError', 'SecurityError'].includes(error.name)) return 'failed';
  return permission === 'prompt' ? 'unanswered' : 'blocked';
}

const REFUSED: Record<Refusal, () => string> = {
  blocked: () => {
    const press = globalThis.matchMedia?.('(pointer: coarse)').matches ? 'Tap' : 'Click';
    return `MIDI is blocked on this page. ${press} the icon left of the address and allow MIDI devices.`;
  },
  unanswered: () => "The browser's question about MIDI was closed without an answer. Choose Allow when it asks again.",
  failed: () => 'The browser could not start MIDI. Close the browser and open it again.',
};

const LACKING: Record<Lack, string> = {
  device:
    'Play with your fingers here, or connect your keyboard or MIDI guitar to a computer or an Android phone. ' +
    'Browsers on iPhone and iPad have no MIDI.',
  page: 'Browsers allow MIDI only at an address that starts with https. You can still play here without a controller.',
  browser:
    'This browser cannot talk to MIDI controllers (keyboards or MIDI guitars). Use Chrome or Edge, ' +
    'or play here without one.',
};

/** Fallback link state for browsers without Web MIDI support for keyboards or MIDI guitars. */
function unsupported(): MidiLink {
  const reason = isAppleMobile() ? 'device' : globalThis.isSecureContext === false ? 'page' : 'browser';
  return { state: 'unsupported', reason, message: LACKING[reason], ports: [] };
}

/** Every browser there runs on Safari's engine. An iPad says that it is a Mac, but no Mac can be touched. */
function isAppleMobile(): boolean {
  const { userAgent = '', maxTouchPoints = 0 } = navigator;
  return /iPhone|iPad|iPod/.test(userAgent) || (/Macintosh/.test(userAgent) && maxTouchPoints > 1);
}
