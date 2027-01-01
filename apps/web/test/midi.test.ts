import { afterEach, describe, expect, test, vi } from 'vitest';
import { automaticPorts, MidiInputs, type MidiLink } from '../src/core/midi';
import { fakeBrowser, FakeInput, FakeMidi, settle } from './support/browser';

afterEach(() => vi.unstubAllGlobals());

describe('the automatic choice', () => {
  const choose = (...names: string[]) =>
    automaticPorts(names.map((name, i) => ({ id: String(i), name }))).map((p) => p.name);

  test.each([
    [['Keystation', 'Jamstik MIDI OUT'], ['Jamstik MIDI OUT']],
    [['Jamstik', 'Keystation', 'MIDIIN2 (Jamstik)'], ['Jamstik', 'MIDIIN2 (Jamstik)']],
    [['Default App Loopback (A)', 'Midi Through Port-0', 'Keystation', 'Other'], ['Keystation']],
    [['Default App Loopback (A)'], []],
    [[], []],
  ])('of %j is %j', (names, expected) => expect(choose(...names)).toEqual(expected));

  test('stays with the keyboard in use when another one appears', () => {
    const ports = [
      { id: 'new', name: 'Another' },
      { id: 'old', name: 'Keystation' },
    ];
    expect(automaticPorts(ports, 'old').map((p) => p.id)).toEqual(['old']);
  });
});

describe('the connection', () => {
  async function connect(midi: FakeMidi, selected?: string) {
    fakeBrowser(midi);
    const messages: number[][] = [];
    const links: MidiLink[] = [];
    let lost = 0;
    const inputs = new MidiInputs(
      { message: (s, a, b) => messages.push([s, a, b]), lost: () => lost++, change: (link) => links.push(link) },
      selected,
    );
    await inputs.connect();
    return { inputs, messages, links, lost: () => lost };
  }

  test('follows the guitar in and out', async () => {
    const midi = new FakeMidi();
    const { inputs, messages, lost } = await connect(midi);
    expect(inputs.link.state).toBe('none');

    const guitar = new FakeInput('j', 'Jamstik MIDI OUT');
    midi.plug(guitar);
    await settle(3);
    expect(inputs.link).toMatchObject({ state: 'connected', isJamstik: true });
    guitar.play(0xe3, 1, 65);
    guitar.play(0xf8);
    expect(messages).toEqual([[0xe3, 1, 65]]);

    midi.unplug(guitar);
    await settle(3);
    expect(lost()).toBe(1);
    midi.plug(guitar);
    await settle(3);
    expect(inputs.link.state).toBe('connected');
  });

  test('moves from a keyboard to the guitar when that is plugged in', async () => {
    const keyboard = new FakeInput('k', 'Keystation');
    const midi = new FakeMidi(keyboard);
    const { inputs, messages, lost } = await connect(midi);
    expect(inputs.link).toMatchObject({ name: 'Keystation', isJamstik: false });
    midi.plug(new FakeInput('j', 'Jamstik 1'));
    await settle(3);
    expect(inputs.link.name).toBe('Jamstik 1');
    expect(lost()).toBe(1);
    keyboard.play(0x90, 60, 100);
    expect(messages).toEqual([]);
  });

  test.each([0, 1])('listens to both inputs of the guitar until input %i plays', async (played) => {
    const inputs = [new FakeInput('a', 'Jamstik'), new FakeInput('b', 'MIDIIN2 (Jamstik)')];
    const midi = new FakeMidi(...inputs);
    const { inputs: host, messages, lost } = await connect(midi);
    expect(host.link).toMatchObject({ state: 'connected', name: 'Jamstik', isJamstik: true });

    const guitar = inputs[played]!;
    const other = inputs[1 - played]!;
    guitar.play(0x91, 40, 90);
    other.play(0x91, 40, 90);
    guitar.play(0x91, 40, 0);
    other.play(0x91, 40, 0);
    expect(messages).toEqual([
      [0x91, 40, 90],
      [0x91, 40, 0],
    ]);
    midi.unplug(other);
    await settle(3);
    expect(lost()).toBe(1);
    guitar.play(0x92, 45, 80);
    expect(messages.at(-1)).toEqual([0x92, 45, 80]);
  });

  test('does not claim a connection while one of the guitar inputs is taken, until a note proves it', async () => {
    const free = new FakeInput('a', 'Jamstik');
    const taken = new FakeInput('b', 'MIDIIN2 (Jamstik)');
    taken.busy = true;
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    const { inputs } = await connect(new FakeMidi(free, taken));
    expect(inputs.link).toMatchObject({ state: 'busy', name: 'Jamstik' });
    free.play(0x91, 40, 90);
    await settle(3);
    expect(inputs.link.state).toBe('connected');
  });

  test('explains how to free a busy controller port generically, and recovers', async () => {
    const guitar = new FakeInput('j', 'Jamstik MIDI OUT');
    guitar.busy = true;
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    const { inputs } = await connect(new FakeMidi(guitar));
    expect(inputs.link.state).toBe('busy');
    expect(inputs.link.message).toMatch(/in use by another program.*Roadie desktop app.*MIDI controller/);
    guitar.busy = false;
    await inputs.connect();
    expect(inputs.link.state).toBe('connected');
  });

  test('reports unsupported browsers generically for keyboards and MIDI guitars', () => {
    vi.stubGlobal('navigator', {});
    const inputs = new MidiInputs({ message: () => {}, lost: () => {}, change: () => {} });
    expect(inputs.link.state).toBe('unsupported');
    expect(inputs.link.message).toMatch(/MIDI controllers.*keyboards or MIDI guitars/);
  });

  test('a Jamstik that Chrome lists but could not open counts as busy', async () => {
    const guitar = new FakeInput('j', 'Jamstik MIDI OUT');
    guitar.state = 'disconnected';
    const { inputs } = await connect(new FakeMidi(guitar));
    expect(inputs.link).toMatchObject({ state: 'busy', name: 'Jamstik MIDI OUT', ports: [] });
  });

  test('honours the port the user picked, even over a Jamstik', async () => {
    const midi = new FakeMidi(new FakeInput('j', 'Jamstik 1'), new FakeInput('k', 'Keystation'));
    const { inputs } = await connect(midi, 'k');
    expect(inputs.link).toMatchObject({ name: 'Keystation', selected: 'k' });
    inputs.choose(null);
    await settle(3);
    expect(inputs.link.name).toBe('Jamstik 1');
    expect(inputs.link.selected).toBeUndefined();
  });

  test('explains a refused permission', async () => {
    const midi = new FakeMidi();
    midi.permission = 'denied';
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    const { inputs } = await connect(midi);
    expect(inputs.link.state).toBe('denied');
    expect(inputs.link.message).toMatch(/allow MIDI/);
  });

  /** A browser that refuses while its settings say `permission`. */
  async function refuse(permission: PermissionState, error: DOMException) {
    const midi = new FakeMidi();
    fakeBrowser(midi);
    midi.permission = permission;
    vi.stubGlobal('navigator', { ...midi.navigator(), requestMIDIAccess: () => Promise.reject(error) });
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    const links: MidiLink[] = [];
    const inputs = new MidiInputs({ message: () => {}, lost: () => {}, change: (link) => links.push(link) });
    await inputs.connect();
    return { inputs, links };
  }
  const notAllowed = new DOMException('no', 'NotAllowedError');

  test('says what to do in the order in which it works, by the finger or the mouse, and asks for no reload', async () => {
    const byMouse = await refuse('denied', notAllowed);
    expect(byMouse.inputs.link.message).toMatch(/blocked.*Click the icon left of the address and allow MIDI/);
    expect(byMouse.inputs.link.message).not.toMatch(/reload/);
    vi.stubGlobal('matchMedia', (query: string) => ({ matches: query === '(pointer: coarse)' }));
    const byFinger = await refuse('denied', notAllowed);
    expect(byFinger.inputs.link.message).toMatch(/Tap the icon left of the address/);
  });

  test('does not call a question blocked that was only closed', async () => {
    const { inputs } = await refuse('prompt', notAllowed);
    expect(inputs.link).toMatchObject({ state: 'denied', reason: 'unanswered' });
    expect(inputs.link.message).toMatch(/closed.*Allow/);
    expect(inputs.link.message).not.toMatch(/blocked|address/);
  });

  test('does not blame the settings when MIDI itself could not be started', async () => {
    const { inputs } = await refuse('granted', new DOMException('no', 'InvalidStateError'));
    expect(inputs.link).toMatchObject({ state: 'denied', reason: 'failed' });
    expect(inputs.link.message).toMatch(/could not start MIDI/);
    expect(inputs.link.message).not.toMatch(/blocked|address/);
  });

  test('shows that it tries, and when it is over, even if nothing came of it', async () => {
    const { inputs, links } = await refuse('denied', notAllowed);
    links.length = 0;
    const again = inputs.connect();
    expect(links).toMatchObject([{ state: 'denied', trying: true }]);
    await again;
    expect(links).toHaveLength(2);
    expect(inputs.link.trying).toBeUndefined();
    expect(inputs.link.state).toBe('denied');

    const guitar = new FakeInput('j', 'Jamstik MIDI OUT');
    guitar.busy = true;
    const busy = await connect(new FakeMidi(guitar));
    busy.links.length = 0;
    await busy.inputs.connect();
    expect(busy.links.map(({ state, trying }) => [state, trying])).toEqual([['busy', true], ['busy', undefined]]);
  });

  test('follows the settings of the browser without a reload', async () => {
    const midi = new FakeMidi(new FakeInput('k', 'Keystation'));
    fakeBrowser(midi);
    midi.permission = 'denied';
    const settings: { state: PermissionState; onchange: (() => void) | null } = { state: 'denied', onchange: null };
    vi.stubGlobal('navigator', { ...midi.navigator(), permissions: { query: async () => settings } });
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    const inputs = new MidiInputs({ message: () => {}, lost: () => {}, change: () => {} });
    await inputs.connectIfAllowed();
    expect(inputs.link).toMatchObject({ state: 'denied', reason: 'blocked' });
    const change = async (permission: PermissionState) => {
      settings.state = midi.permission = permission;
      settings.onchange?.();
      await settle(3);
    };
    await change('prompt');
    expect(inputs.link).toMatchObject({ state: 'askPermission' });
    expect(inputs.link.message).toBeUndefined();
    await change('granted');
    expect(inputs.link).toMatchObject({ state: 'connected', name: 'Keystation' });
    inputs.dispose();
    expect(settings.onchange).toBeNull();
  });

  test('has nothing to try while it is connected', async () => {
    const { inputs, links } = await connect(new FakeMidi(new FakeInput('k', 'Keystation')));
    links.length = 0;
    await inputs.connect();
    expect(links).toEqual([]);
  });
});

describe('a browser without MIDI', () => {
  const IPHONE = 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko)';
  const MAC = 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.5 Safari/605.1.15';
  const linkOf = (navigator: object) => {
    vi.stubGlobal('navigator', navigator);
    return new MidiInputs({ message: () => {}, lost: () => {}, change: () => {} }).link;
  };

  test.each([
    ['Safari on an iPhone', { userAgent: `${IPHONE} Version/18.5 Mobile/15E148 Safari/604.1`, maxTouchPoints: 5 }],
    ['another browser on an iPhone', { userAgent: `${IPHONE} CriOS/137.0.7151.79 Mobile/15E148 Safari/604.1`, maxTouchPoints: 5 }],
    ['an iPad, which says that it is a Mac', { userAgent: MAC, maxTouchPoints: 5 }],
  ])('sends nobody to another one from %s', (_, navigator) => {
    const link = linkOf(navigator);
    expect(link).toMatchObject({ state: 'unsupported', reason: 'device' });
    expect(link.message).toMatch(/with your fingers here.*computer or an Android phone.*iPhone and iPad/);
    expect(link.message).not.toMatch(/Chrome|Edge/);
  });

  test('names the browsers that have it on a computer', () => {
    const link = linkOf({ userAgent: MAC, maxTouchPoints: 0 });
    expect(link).toMatchObject({ state: 'unsupported', reason: 'browser' });
    expect(link.message).toMatch(/Use Chrome or Edge, or play here/);
  });

  test('says what is missing on a page that is not secure, where no browser has it', () => {
    vi.stubGlobal('isSecureContext', false);
    const link = linkOf({ userAgent: MAC, maxTouchPoints: 0 });
    expect(link).toMatchObject({ state: 'unsupported', reason: 'page' });
    expect(link.message).toMatch(/starts with https.*play here/);
    expect(link.message).not.toMatch(/Chrome|Edge/);
  });
});
