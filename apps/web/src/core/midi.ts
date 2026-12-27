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

export interface MidiLink {
  /**
   * `askPermission`: the browser will ask when `connect()` is called. `none`: nothing plugged in.
   * `busy`: the port exists but could not be opened.
   */
  state: 'unsupported' | 'askPermission' | 'denied' | 'none' | 'connected' | 'busy';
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
    'Close it, then unplug your MIDI controller and plug it back in.'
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

  constructor(handlers: MidiHandlers, selected?: string) {
    this.#handlers = handlers;
    this.#selected = selected;
    if (!('requestMIDIAccess' in navigator)) this.link = unsupported();
  }

  /** Connect now if the user has allowed it before, without asking. */
  async connectIfAllowed(): Promise<void> {
    if (this.link.state === 'unsupported') return;
    try {
      const permission = await navigator.permissions.query({ name: 'midi' as PermissionName });
      if (permission.state === 'granted') await this.connect();
      if (permission.state === 'denied') this.#set(this.#denied());
    } catch {
      // This browser cannot tell; connect() will find out.
    }
  }

  /** Ask for permission if needed, then connect. Call again to retry. Never rejects. */
  connect(): Promise<void> {
    this.#connecting ??= this.#requestAccess().finally(() => (this.#connecting = null));
    return this.#connecting;
  }

  /** Use this port, or null to choose automatically. */
  choose(id: string | null): void {
    this.#selected = id ?? undefined;
    if (this.#access) void this.#refresh();
    else this.#set({ ...this.link, selected: this.#selected });
  }

  dispose(): void {
    this.#refreshes++;
    if (this.#access) this.#access.onstatechange = null;
    this.#access = null;
    this.#release();
  }

  async #requestAccess(): Promise<void> {
    if (this.link.state === 'unsupported') return;
    try {
      this.#access ??= await navigator.requestMIDIAccess({ sysex: false });
    } catch (error) {
      console.warn('MIDI access was refused', error);
      this.#set(this.#denied());
      return;
    }
    this.#access.onstatechange = () => void this.#refresh();
    await this.#refresh();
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

  #denied(): MidiLink {
    return {
      state: 'denied',
      message: 'This browser is not allowed to use MIDI. Click the icon left of the address, allow MIDI devices, then reload.',
      ports: [],
      selected: this.#selected,
    };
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

/** Fallback link state for browsers without Web MIDI support for keyboards or MIDI guitars. */
function unsupported(): MidiLink {
  return {
    state: 'unsupported',
    message: 'This browser cannot talk to MIDI controllers (keyboards or MIDI guitars). Use Chrome or Edge.',
    ports: [],
  };
}
