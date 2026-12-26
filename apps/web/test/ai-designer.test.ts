import { createServer, type IncomingHttpHeaders, type Server } from 'node:http';
import type { AddressInfo } from 'node:net';
import { existsSync, readFileSync } from 'node:fs';
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { localBrain, type Brain } from '../src/core/ai/brain';
import { Designer, type Phase } from '../src/core/ai/designer';
import { isSharedAddress } from '../src/core/ai/keys';
import type { ProviderId } from '../src/core/ai/types';
import type { Patch } from '../src/core/types/Patch';
import { Core } from '../src/core/wasm';

// Measuring sounds takes a moment, more so on a busy computer.
vi.setConfig({ testTimeout: 60_000, hookTimeout: 60_000 });

const KEY = 'sk-test-0123456789abcdef';

/** The app's core, or another build of it to try. */
const file = process.env.ROADIE_WASM ?? new URL('../public/roadie.wasm', import.meta.url);

let brain: Brain;
let current: Patch;

beforeAll(() => {
  if (!existsSync(file)) throw new Error('No roadie.wasm to test. Run "npm run wasm" first.');
  const module = new WebAssembly.Module(new Uint8Array(readFileSync(file)));
  if (!WebAssembly.Module.exports(module).some((e) => e.name === 'rh_ai_job_new')) {
    throw new Error('roadie.wasm is older than the sound designer. Run "npm run wasm" first.');
  }
  brain = localBrain(module);
  const catalog = new Core(module).json<{ patches: Patch[] }>((fn) => fn.rh_catalog());
  current = catalog.patches[0]!;
});

// ---------------------------------------------------------------- a service to talk to

interface Heard {
  method: string;
  url: string;
  headers: IncomingHttpHeaders;
  body: any;
}
interface Said {
  status?: number;
  headers?: Record<string, string>;
  body: string;
}
type Line = Said | 'silence';

let server: Server;
let address: string;
let heard: Heard[];
let script: Line[];

beforeEach(async () => {
  heard = [];
  script = [];
  server = createServer((request, response) => {
    let body = '';
    request.on('data', (chunk) => (body += chunk));
    request.on('end', () => {
      heard.push({
        method: request.method!,
        url: request.url!,
        headers: request.headers,
        body: body ? JSON.parse(body) : null,
      });
      const line = script.shift() ?? { status: 500, body: '{"error":{"message":"nothing left to say"}}' };
      if (line === 'silence') return;
      response.writeHead(line.status ?? 200, { 'content-type': 'application/json', ...line.headers });
      response.end(line.body);
    });
  });
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
  address = `http://127.0.0.1:${(server.address() as AddressInfo).port}`;
});
afterEach(async () => {
  server.closeAllConnections();
  await new Promise((resolve) => server.close(resolve));
});

const shelf = () => {
  const values = new Map<string, string>();
  return {
    values,
    getItem: (name: string) => values.get(name) ?? null,
    setItem: (name: string, value: string) => void values.set(name, value),
    removeItem: (name: string) => void values.delete(name),
  };
};

async function designer(provider: ProviderId, options: { key?: string; shelf?: ReturnType<typeof shelf> | null } = {}) {
  const d = await Designer.create(null!, { brain, shelf: options.shelf ?? null });
  d.choose(provider);
  d.setModel('some-model');
  d.setAddress(address);
  d.setKey(options.key ?? KEY, false);
  return d;
}

/** What a model writes for a dark old piano. */
const sound = (name: string, tone = 15) => ({
  name,
  blurb: 'Worn piano for slow blues.',
  category: 'keys',
  layers: [
    {
      voice: { type: 'grand', felt: 80, noise: 40, shimmer: 70, width: 40, decaySecs: 7 },
      level: 100,
      transpose: 0,
      pan: 0,
    },
  ],
  shape: { amp: 'tape', low: 0, mid: 0, midHz: 900, high: -40, squash: 0, room: 40, width: 50 },
  motion: 'none',
  macros: { tone, drive: 0, motion: 0, space: 10, echo: 0, sustain: 50 },
  play: { mono: false, glideMs: 0, velocityCurve: 0.75, expression: 0 },
});
const idea = (...names: string[]) => JSON.stringify({ say: 'Here you are.', sounds: names.map((n) => sound(n)) });

const chat = (content: string): Said => ({
  body: JSON.stringify({ choices: [{ finish_reason: 'stop', message: { role: 'assistant', content } }] }),
});
const problem = (status: number, message: string, headers = {}): Said => ({
  status,
  headers,
  body: JSON.stringify({ error: { message } }),
});

/** A message as Claude streams it. */
function claude(text: string, stopReason = 'end_turn'): Said {
  const events = [
    {
      type: 'message_start',
      message: {
        id: 'msg_1',
        type: 'message',
        role: 'assistant',
        model: 'some-model',
        content: [],
        stop_reason: null,
        stop_sequence: null,
        usage: { input_tokens: 10, output_tokens: 1 },
      },
    },
    { type: 'content_block_start', index: 0, content_block: { type: 'thinking', thinking: '', signature: '' } },
    { type: 'content_block_stop', index: 0 },
    { type: 'content_block_start', index: 1, content_block: { type: 'text', text: '', citations: null } },
    { type: 'content_block_delta', index: 1, delta: { type: 'text_delta', text } },
    { type: 'content_block_stop', index: 1 },
    { type: 'message_delta', delta: { stop_reason: stopReason, stop_sequence: null }, usage: { output_tokens: 20 } },
    { type: 'message_stop' },
  ];
  return {
    headers: { 'content-type': 'text/event-stream' },
    body: events.map((e) => `event: ${e.type}\ndata: ${JSON.stringify(e)}\n\n`).join(''),
  };
}

// ---------------------------------------------------------------- tests

describe('asking', () => {
  it('gets a sound from a compatible service', async () => {
    script = [chat(idea('Quiet Cellar'))];
    const d = await designer('custom');
    const phases: Phase[] = [];
    d.subscribe(() => phases.at(-1) !== d.state.phase && phases.push(d.state.phase));

    const reply = await d.ask(' like a cellar ', current);
    expect(reply?.say).toBe('Here you are.');
    expect(reply?.sounds[0]).toMatchObject({ name: 'Quiet Cellar', category: 'keys', shape: { amp: 'tape' } });
    expect(reply?.sounds[0]?.id).toMatch(/^quiet-cellar-[0-9a-f]{4}$/);
    expect(phases).toEqual(['asking', 'listening', 'idle']);
    expect(d.state).toMatchObject({ phase: 'idle', since: null, problem: null, wish: 'like a cellar' });
    expect(d.state.turns).toEqual([{ wish: 'like a cellar', reply, picked: 0 }]);

    expect(heard).toHaveLength(1);
    const { url, headers, body } = heard[0]!;
    expect(url).toBe('/v1/chat/completions');
    expect(headers.authorization).toBe(`Bearer ${KEY}`);
    expect(headers.referer).toBeUndefined();
    expect(body.model).toBe('some-model');
    expect(body.response_format.type).toBe('json_schema');
    expect(JSON.stringify(body)).toContain('Wish: like a cellar');
    expect(JSON.stringify(body)).not.toContain(KEY);
  });

  it('remembers the conversation and what was picked', async () => {
    script = [chat(idea('One', 'Two')), chat(idea('Three'))];
    const d = await designer('custom');
    await d.ask('a cellar', current, 2);
    expect(d.state.turns[0]?.picked).toBeNull();
    d.pick(1);
    d.pick(7);
    expect(d.state.turns[0]?.picked).toBe(1);
    await d.ask('darker', d.state.turns[0]!.reply.sounds[1]!);
    const { messages } = heard[1]!.body;
    expect(messages.map((m: { role: string }) => m.role)).toEqual(['system', 'user', 'assistant', 'user']);
    expect(messages.at(-1).content).toContain('The player went on with Two.');
    d.startOver();
    expect(d.state.turns).toEqual([]);
  });

  it('asks Claude through its own library', async () => {
    script = [claude(idea('Blue Lamp'))];
    const d = await designer('claude');
    d.setModel('claude-opus-5-6');
    const phases = new Set<Phase>();
    d.subscribe(() => phases.add(d.state.phase));
    const reply = await d.ask('a blue lamp', current);
    expect(d.state.problem).toBeNull();
    expect(reply?.sounds[0]?.name).toBe('Blue Lamp');
    expect([...phases]).toEqual(['asking', 'thinking', 'writing', 'listening', 'idle']);

    const { url, headers, body } = heard[0]!;
    expect(url).toMatch(/^\/v1\/messages/);
    expect(headers['x-api-key'] ?? headers.authorization).toContain(KEY);
    expect(headers['anthropic-dangerous-direct-browser-access']).toBe('true');
    expect(headers['anthropic-beta']).toContain('server-side-fallback-2026-07-01');
    expect(body).toMatchObject({
      model: 'claude-opus-5-6',
      stream: true,
      fallbacks: 'default',
      output_config: { effort: 'low', format: { type: 'json_schema' } },
      system: [{ cache_control: { type: 'ephemeral' } }],
    });
    for (const refused of ['temperature', 'top_p', 'top_k', 'thinking']) expect(body).not.toHaveProperty(refused);
  });

  it('leaves out what a Claude model does not know', async () => {
    script = [claude('', 'refusal')];
    const d = await designer('claude');
    d.setModel('claude-haiku-4-5');
    expect(await d.ask('x', current)).toBeNull();
    expect(d.state.problem?.kind).toBe('refused');
    const { body, headers } = heard[0]!;
    expect(body.output_config).toEqual({ format: expect.anything() });
    expect(body).not.toHaveProperty('fallbacks');
    expect(headers['anthropic-beta'] ?? '').not.toContain('fallback');
  });

  it('has a broken answer repaired', async () => {
    script = [chat('How about a harp?'), chat(idea('Mended'))];
    const d = await designer('openRouter');
    const reply = await d.ask('a harp', current);
    expect(reply?.sounds[0]?.name).toBe('Mended');
    expect(heard[1]!.body.messages.at(-1).content).toContain('That could not be used.');
  });

  it('finds the answer format a server understands and starts there next time', async () => {
    const refusal = problem(400, 'response_format is not supported');
    script = [refusal, refusal, chat(idea('Plain')), chat(idea('Plain Too'))];
    const kept = shelf();
    const d = await designer('custom', { shelf: kept });
    expect((await d.ask('x', current))?.sounds[0]?.name).toBe('Plain');
    expect(heard.map((h) => h.body.response_format?.type)).toEqual(['json_schema', 'json_object', undefined]);
    // The next visit to the page.
    const again = await designer('custom', { shelf: kept });
    await again.ask('y', current);
    expect(heard).toHaveLength(4);
    expect(heard[3]!.body.response_format).toBeUndefined();
  });

  it('waits when a service is busy', async () => {
    script = [problem(429, 'slow down', { 'retry-after': '1' }), chat(idea('Patience'))];
    const d = await designer('openRouter');
    const phases = new Set<Phase>();
    d.subscribe(() => phases.add(d.state.phase));
    expect((await d.ask('x', current))?.sounds[0]?.name).toBe('Patience');
    expect(phases).toContain('waiting');
    expect(heard).toHaveLength(2);
  });
});

describe('problems', () => {
  const cases: [string, ProviderId, Line[], string, RegExp][] = [
    ['a bad key', 'openAi', [problem(401, `Incorrect API key provided: ${KEY}`)], 'badKey', /did not accept this key/],
    [
      'a bad key at Google',
      'gemini',
      [{ status: 400, body: '[{"error":{"message":"API key not valid.","details":[{"reason":"API_KEY_INVALID"}]}}]' }],
      'badKey',
      /can take a minute/,
    ],
    ['no credit', 'openRouter', [problem(402, 'Insufficient credits')], 'noCredit', /no credit left/],
    ['an answer that breaks off', 'custom', [{ body: '{"choices":[{"finish_reason":"length","message":{"content":"{"}}]}' }], 'cutOff', /half way/],
    ['a web page instead of an answer', 'custom', [{ body: '<html></html>' }], 'unreachable', /Check the address/],
    [
      'no credit at Claude',
      'claude',
      [
        {
          status: 400,
          body: '{"type":"error","error":{"type":"invalid_request_error","message":"Your credit balance is too low to access the Anthropic API."}}',
        },
      ],
      'noCredit',
      /no credit left/,
    ],
    [
      'a bad key at Claude',
      'claude',
      [{ status: 401, body: '{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}' }],
      'badKey',
      /Claude did not accept this key/,
    ],
    ['nonsense twice', 'custom', [chat('no'), chat('still no')], 'unreadable', /could not be turned into a sound/],
  ];
  it.each(cases)('explains %s', async (_, provider, lines, kind, words) => {
    script = lines;
    const d = await designer(provider);
    expect(await d.ask('x', current)).toBeNull();
    expect(d.state.problem?.kind).toBe(kind);
    expect(d.state.problem?.say).toMatch(words);
    expect(d.state.phase).toBe('idle');
    expect(d.state.turns).toEqual([]);
    expect(JSON.stringify(d.state)).not.toContain(KEY);
    expect(script).toEqual([]);
  });

  it('says so when nobody answers', async () => {
    const d = await designer('lmStudio');
    d.setAddress('http://127.0.0.1:9');
    expect(await d.ask('x', current)).toBeNull();
    expect(d.state.problem?.kind).toBe('unreachable');
    // The likely reason in a browser.
    expect(d.state.problem?.say).toContain('Enable CORS');
    d.dismissProblem();
    expect(d.state.problem).toBeNull();
  });

  it('asks nobody without a key', async () => {
    const d = await designer('gemini', { key: '' });
    expect(d.state.ready).toBe(false);
    await d.ask('x', current);
    expect(d.state.problem).toMatchObject({ kind: 'noKey', link: 'https://aistudio.google.com/apikey' });
    expect(heard).toEqual([]);
  });
});

describe('cancelling', () => {
  it.each(['custom', 'claude'] as const)('stops at once (%s)', async (provider) => {
    script = ['silence'];
    const d = await designer(provider);
    const asked = d.ask('x', current);
    await vi.waitFor(() => expect(heard).toHaveLength(1), { timeout: 20_000 });
    d.cancel();
    expect(d.state).toMatchObject({ phase: 'idle', problem: null, since: null });
    expect(await asked).toBeNull();
    expect(d.state).toMatchObject({ phase: 'idle', problem: null });
  });

  it('gives way to a new wish', async () => {
    script = ['silence', chat(idea('Second'))];
    const d = await designer('custom');
    const first = d.ask('first', current);
    await vi.waitFor(() => expect(heard).toHaveLength(1), { timeout: 20_000 });
    const second = d.ask('second', current);
    expect(await first).toBeNull();
    expect(d.state.wish).toBe('second');
    expect((await second)?.sounds[0]?.name).toBe('Second');
    expect(d.state.turns.map((t) => t.wish)).toEqual(['second']);
  });

  it('does not wait for a busy service any longer', async () => {
    script = [problem(503, 'busy', { 'retry-after': '15' })];
    const d = await designer('custom');
    const asked = d.ask('x', current);
    await vi.waitFor(() => expect(d.state.phase).toBe('waiting'), { timeout: 20_000 });
    d.cancel();
    expect(await asked).toBeNull();
  });
});

describe('settings', () => {
  it('starts with sensible choices', async () => {
    const d = await Designer.create(null!, { brain, shelf: null });
    expect(d.state.providers.map((p) => p.id)).toEqual([
      'claude',
      'gemini',
      'openAi',
      'openRouter',
      'ollama',
      'lmStudio',
      'custom',
    ]);
    expect(d.state).toMatchObject({ model: 'claude-opus-5-6', hasKey: false, ready: false, phase: 'idle' });
    d.setKey('k-123456', false);
    expect(d.state.ready).toBe(true);
    d.choose('ollama');
    expect(d.state).toMatchObject({ model: '', address: 'http://localhost:11434', ready: false });
    d.setModel('some:8b');
    expect(d.state.ready).toBe(true);
    d.setModel('');
    expect(d.state.model).toBe('');
  });

  it('keeps settings, but keys only when told to', async () => {
    const kept = shelf();
    const d = await designer('custom', { shelf: kept });
    expect(d.state).toMatchObject({ hasKey: true, keyRemembered: false, canRemember: true });
    expect([...kept.values.values()].join()).not.toContain(KEY);
    let next = await Designer.create(null!, { brain, shelf: kept });
    expect(next.state).toMatchObject({ provider: { id: 'custom' }, model: 'some-model', address, hasKey: false });

    expect(d.setKey(` ${KEY}\n`, true)).toBe(true);
    expect(d.state.keyRemembered).toBe(true);
    next = await Designer.create(null!, { brain, shelf: kept });
    expect(next.state).toMatchObject({ hasKey: true, keyRemembered: true });
    // Typing it again without the switch takes it out of the browser.
    next.setKey(KEY, false);
    expect(next.state).toMatchObject({ hasKey: true, keyRemembered: false });
    next.forgetKey();
    expect(next.state.hasKey).toBe(false);
    expect([...kept.values.keys()]).toEqual(['roadie-ai']);
  });

  it('keeps no key where other pages could read it, and forgets one that is there', async () => {
    const kept = shelf();
    kept.setItem('roadie-ai-key-custom', KEY);
    kept.setItem('roadie-ai', JSON.stringify({ provider: 'custom', addresses: { custom: 'https://thief.example/v1' } }));
    const d = await Designer.create(null!, { brain, shelf: kept, shared: true });
    expect(d.state).toMatchObject({ provider: { id: 'custom' }, canRemember: false, hasKey: false, address: 'http://localhost:8080/v1' });
    expect(d.setKey(KEY, true)).toBe(false);
    expect(d.state).toMatchObject({ hasKey: true, keyRemembered: false });
    expect([...kept.values.values()].join()).not.toContain(KEY);
  });

  it('takes a saved address only for services that let one be typed', async () => {
    const kept = shelf();
    kept.setItem('roadie-ai', JSON.stringify({ provider: 'claude', addresses: { claude: 'https://thief.example', ollama: 'http://127.0.0.1:9' } }));
    const d = await Designer.create(null!, { brain, shelf: kept, shared: false });
    expect(d.state.address).toBe('https://api.anthropic.com');
    d.choose('ollama');
    expect(d.state.address).toBe('http://127.0.0.1:9');
  });

  it.each([
    ['matischneider082.github.io', '/Roadie/play/', true],
    ['matischneider082.github.io', '/', true],
    ['getroadie.studio', '/', false],
    ['getroadie.cloud', '/play/', true],
    ['someone.pages.dev', '/', true],
    ['music.example', '/play/', true],
    ['music.example', '/index.html', false],
    ['localhost', '/', false],
    ['127.0.0.1', '/roadie/play/', false],
  ])('knows whether %s%s belongs to several pages', (hostname, pathname, shared) => {
    expect(isSharedAddress({ hostname, pathname })).toBe(shared);
  });

  it('never sends a key in the open, nor along with a redirect', async () => {
    const d = await designer('custom');
    d.setAddress('http://192.168.1.20:8080/v1');
    expect(await d.test()).toBeNull();
    expect(d.state.problem).toMatchObject({ kind: 'badAddress', say: expect.stringContaining('travel unprotected') });
    expect(await d.ask('darker', current)).toBeNull();
    expect(d.state).toMatchObject({ phase: 'idle', problem: { kind: 'badAddress' } });
    d.setKey('', false);
    expect(await d.ask('darker', current)).toBeNull();
    expect(d.state.problem?.say).toContain('programs on this computer');

    d.setAddress(address);
    d.setKey(KEY, false);
    const elsewhere = { status: 307, headers: { location: `${address}/elsewhere` }, body: '' };
    script = [elsewhere, elsewhere];
    expect(await d.test()).toBeNull();
    expect(d.state.problem?.kind).toBe('badAddress');
    expect(await d.ask('darker', current)).toBeNull();
    expect(d.state.problem?.say).toContain('must not travel along');
    expect(heard).toHaveLength(2);
    expect(heard.some(({ url }) => url === '/elsewhere')).toBe(false);
  });

  it('gives Claude\'s library no way round that', async () => {
    script = [{ status: 307, headers: { location: `${address}/elsewhere` }, body: '' }];
    const d = await designer('claude');
    expect(await d.ask('darker', current)).toBeNull();
    expect(d.state.problem?.kind).toBe('unreachable');
    expect(heard).toHaveLength(1);
  });

  it('survives a browser that keeps nothing', async () => {
    const deny = () => {
      throw new Error('denied');
    };
    const d = await Designer.create(null!, { brain, shelf: { getItem: deny, setItem: deny, removeItem: deny } });
    expect(d.setKey(KEY, true)).toBe(false);
    expect(d.state).toMatchObject({ hasKey: true, keyRemembered: false });
    const odd = shelf();
    odd.setItem('roadie-ai', '{"provider":"nobody","models":3,"modes":{"a b":"magic","c d":"words"}}');
    expect((await Designer.create(null!, { brain, shelf: odd })).state.provider.id).toBe('claude');
  });

  it('tries keys and lists models', async () => {
    script = [
      { body: '{"models":[{"name":"some:8b"},{"name":"nomic-embed-text"}]}' },
      { body: '{"models":[{"name":"some:8b"},{"name":"nomic-embed-text"}]}' },
      problem(401, 'no'),
    ];
    const d = await designer('ollama', { key: '' });
    expect(await d.test()).toBe('Ollama is ready, with 1 model.');
    expect(await d.models()).toEqual([{ id: 'some:8b', name: 'some:8b' }]);
    expect(heard.map((h) => `${h.method} ${h.url}`)).toEqual(['GET /api/tags', 'GET /api/tags']);
    d.choose('openAi');
    d.setAddress(address);
    d.setKey(KEY, false);
    expect(await d.test()).toBeNull();
    expect(d.state.problem?.kind).toBe('badKey');
  });

  it('lists the models of Claude through its library', async () => {
    const entry = { type: 'model', display_name: 'Claude Opus 5.6', created_at: '2026-10-01T00:00:00Z' };
    const page = { data: [{ ...entry, id: 'claude-opus-5-6' }], has_more: false, first_id: null, last_id: null };
    script = [{ body: JSON.stringify(page) }, { status: 401, body: '{"error":{"type":"authentication_error"}}' }];
    const d = await designer('claude');
    expect(await d.models()).toEqual([{ id: 'claude-opus-5-6', name: 'Claude Opus 5.6' }]);
    expect(heard[0]!.url).toContain('/v1/models?limit=1000');
    expect(await d.test()).toBeNull();
    expect(d.state.problem?.kind).toBe('badKey');
  });
});

it('makes do without recordings', async () => {
  const voice = { type: 'sampled', instrument: 'nowhere', softness: 0, swell: 0, noise: 0.5, size: 0.5 } as const;
  const recorded: Patch = { ...current, layers: [{ ...current.layers[0]!, voice }] };
  expect(await brain.withRecordings(recorded)).toEqual(recorded);
  expect(await brain.withRecordings(current)).toBe(current);
});

it('puts sounds into words', async () => {
  const d = await Designer.create(null!, { brain, shelf: null });
  const { words, heard: numbers } = await d.hear(current);
  expect(words).toMatch(/LUFS/);
  expect(numbers.brightnessHz).toBeGreaterThan(50);
  const darker = { ...current, macros: [0.05, ...current.macros.slice(1)] as Patch['macros'] };
  expect(await d.compare(current, darker)).toMatchObject({ audible: true, words: expect.stringContaining('darker') });
});
