/**
 * Pretend language models for trying the panel without a key or the internet. Development only: production
 * builds drop the whole file. With the flag, the page reaches no other computer at all.
 *
 *     ?ai=pretend     a key is there already
 *     ?ai=new         as on the first day
 *
 *     ?ai=empty       a program on this computer without any models
 *
 * A wish that contains one of these words gets that answer: slow, busy, bad key, no credit, limit, no model,
 * bad format, refuse, half way, nonsense, offline, odd. A key with "bad" in it is not accepted, and one with
 * "slow" takes its time.
 */
import { nameOf } from './words';

const mode = import.meta.env.DEV ? new URLSearchParams(location.search).get('ai') : null;

if (import.meta.env.DEV && mode) {
  const pause = (ms: number, signal?: AbortSignal | null) =>
    new Promise<void>((resolve, reject) => {
      const stop = () => reject(new DOMException('Aborted', 'AbortError'));
      if (signal?.aborted) return stop();
      signal?.addEventListener('abort', stop, { once: true });
      setTimeout(resolve, ms);
    });

  const voices = {
    keys: { type: 'electric', bark: 30, bell: 40, brightness: 35, decaySecs: 6 },
    grand: { type: 'grand', felt: 80, noise: 40, shimmer: 70, width: 40, decaySecs: 7 },
  };
  const sound = (name: string, blurb: string, tone: number, voice: object = voices.grand) => ({
    name,
    blurb,
    category: 'keys',
    layers: [{ voice, level: 100, transpose: 0, pan: 0 }],
    shape: { amp: 'tape', low: 10, mid: 0, midHz: 900, high: tone - 60, squash: 10, room: 40, width: 50 },
    motion: 'none',
    macros: { tone, drive: 5, motion: 0, space: tone, echo: 0, sustain: 50 },
    play: { mono: false, glideMs: 0, velocityCurve: 0.75, expression: 0 },
  });
  const ANSWERS = [
    {
      say: 'I took the top off, moved the piano further back in the room and let the hammers go soft.',
      sounds: [
        sound('Cellar Keys', 'Worn piano for slow blues.', 14),
        sound('Low Lamp', 'The same room with the lid closed.', 26, voices.keys),
        sound('Wet Brick', 'Dark, with the walls answering.', 44),
      ],
    },
    {
      say: 'Three ways to open it up. The last one is the widest and leaves the most room for your singing.',
      sounds: [
        sound('Late Train', 'Soft, with a long tail behind each chord.', 55, voices.keys),
        sound('The Very Last Song Before Everybody Goes Home', 'For the end of the night, when only the chords should be left ringing in the room.', 35),
        sound('Open Window', 'Light and far away.', 78),
      ],
    },
  ];
  let answered = 0;

  const json = (body: unknown, status = 200, headers = {}) =>
    new Response(JSON.stringify(body), { status, headers: { 'content-type': 'application/json', ...headers } });
  const trouble = (status: number, message: string, type = 'api_error', headers = {}) =>
    json({ type: 'error', error: { type, code: type, message } }, status, headers);

  const TROUBLES: [RegExp, () => Response | Promise<Response>][] = [
    [/bad key/, () => trouble(401, 'invalid x-api-key', 'authentication_error')],
    [/no credit/, () => trouble(400, 'Your credit balance is too low to access the API.', 'invalid_request_error')],
    [/limit/, () => trouble(429, 'You exceeded your current quota, please check your plan.', 'insufficient_quota')],
    [/busy/, () => trouble(529, 'Overloaded', 'overloaded_error', { 'retry-after': '3' })],
    [/no model/, () => trouble(404, 'model not found', 'not_found_error')],
    [/odd/, () => trouble(500, 'Internal error 0x7f, please include request id req_0123456789 when you write to us about it.')],
    [/offline/, () => Promise.reject(new TypeError('Failed to fetch'))],
  ];

  /** In the shape of the service that was asked. */
  function speak(url: URL, text: string, reason: 'done' | 'refused' | 'cutOff', signal?: AbortSignal | null): Response {
    if (url.pathname.endsWith('/v1/messages')) return stream(text, reason, signal);
    if (url.hostname.startsWith('generativelanguage')) {
      const finishReason = { done: 'STOP', refused: 'SAFETY', cutOff: 'MAX_TOKENS' }[reason];
      return json({ candidates: [{ finishReason, content: { role: 'model', parts: [{ text }] } }] });
    }
    if (url.pathname.endsWith('/api/chat')) {
      return json({ done: true, done_reason: reason === 'cutOff' ? 'length' : 'stop', message: { role: 'assistant', content: text } });
    }
    if (url.pathname.endsWith('/responses')) {
      const status = reason === 'cutOff' ? 'incomplete' : 'completed';
      return json({ status, output: [{ type: 'message', role: 'assistant', content: [{ type: 'output_text', text }] }] });
    }
    const finish_reason = { done: 'stop', refused: 'content_filter', cutOff: 'length' }[reason];
    return json({ choices: [{ finish_reason, message: { role: 'assistant', content: text } }] });
  }

  /** A message as Claude streams it, thinking first. */
  function stream(text: string, reason: 'done' | 'refused' | 'cutOff', signal?: AbortSignal | null): Response {
    const stop_reason = { done: 'end_turn', refused: 'refusal', cutOff: 'max_tokens' }[reason];
    const message = {
      id: 'msg_1', type: 'message', role: 'assistant', model: 'pretend', content: [], stop_reason: null,
      stop_sequence: null, usage: { input_tokens: 10, output_tokens: 1 },
    };
    const events: [wait: number, event: { type: string; [field: string]: unknown }][] = [
      [300, { type: 'message_start', message }],
      [100, { type: 'content_block_start', index: 0, content_block: { type: 'thinking', thinking: '', signature: '' } }],
      [1800, { type: 'content_block_stop', index: 0 }],
      [0, { type: 'content_block_start', index: 1, content_block: { type: 'text', text: '', citations: null } }],
      [1500, { type: 'content_block_delta', index: 1, delta: { type: 'text_delta', text } }],
      [0, { type: 'content_block_stop', index: 1 }],
      [0, { type: 'message_delta', delta: { stop_reason, stop_sequence: null }, usage: { output_tokens: 20 } }],
      [0, { type: 'message_stop' }],
    ];
    const body = new ReadableStream<Uint8Array>({
      async start(controller) {
        try {
          for (const [wait, event] of events) {
            await pause(wait, signal);
            controller.enqueue(new TextEncoder().encode(`event: ${event.type}\ndata: ${JSON.stringify(event)}\n\n`));
          }
          controller.close();
        } catch (error) {
          controller.error(error);
        }
      },
    });
    return new Response(body, { headers: { 'content-type': 'text/event-stream' } });
  }

  const MODELS = [
    'claude-opus-5-6', 'claude-sonnet-5-6', 'claude-haiku-5-5', 'claude-opus-5-5',
    'a-model-with-a-remarkably-long-name-that-somebody-made-at-home-q4-k-m-instruct',
    ...Array.from({ length: 24 }, (_, i) => `pretend-${i + 1}`),
  ];
  function models(url: URL): Response {
    if (mode === 'empty') return json({ models: [], data: [] });
    if (url.pathname.endsWith('/api/tags')) {
      return json({ models: ['qwen3:8b', 'llama3.3:70b'].map((name) => ({ name, model: name })) });
    }
    if (url.hostname.startsWith('generativelanguage')) {
      return json({
        models: ['gemini-helium', 'gemini-4-hydrogen', 'gemini-4-neon'].map((id) => ({
          name: `models/${id}`, displayName: id, supportedGenerationMethods: ['generateContent'],
        })),
      });
    }
    if (url.pathname.endsWith('/key')) return json({ data: { label: 'pretend', limit: null, usage: 0 } });
    return json({ data: MODELS.map((id) => ({ id, type: 'model', display_name: id, created_at: '2026-01-01T00:00:00Z' })), has_more: false });
  }

  async function answer(url: URL, headers: Headers, body: string, signal?: AbortSignal | null): Promise<Response> {
    const key = [headers.get('x-api-key'), headers.get('authorization'), headers.get('x-goog-api-key')].join(' ');
    await pause(key.includes('slow') ? 5000 : 500, signal);
    if (key.includes('bad')) return trouble(401, 'invalid x-api-key', 'authentication_error');
    if (!body) return models(url);
    // The newest wish is the last one in the conversation.
    const wish = (body.split('Wish: ').at(-1) ?? '').split('\\n')[0]!.toLowerCase();
    if (wish.includes('slow')) await pause(75_000, signal);
    const found = TROUBLES.find(([word]) => word.test(wish));
    if (found) return found[1]();
    if (wish.includes('bad format')) return trouble(400, 'output_config.format: schema is not supported', 'invalid_request_error');
    if (wish.includes('refuse')) return speak(url, '', 'refused', signal);
    if (wish.includes('half way')) return speak(url, '{"say": "Dark', 'cutOff', signal);
    if (wish.includes('nonsense')) return speak(url, 'I would rather talk about the weather.', 'done', signal);
    const { say, sounds } = ANSWERS[answered++ % ANSWERS.length]!;
    const wanted = Number(/Sounds to return: (\d)/.exec(body.split('Wish: ').at(-1) ?? '')?.[1] ?? 1);
    return speak(url, JSON.stringify({ say, sounds: sounds.slice(0, wanted) }), 'done', signal);
  }

  const real = window.fetch.bind(window);
  window.fetch = async (input, init) => {
    const request = new Request(input, init);
    const url = new URL(request.url);
    if (url.origin === location.origin) return real(input, init);
    return answer(url, request.headers, await request.text(), init?.signal ?? request.signal);
  };

  const { studio } = window as unknown as { studio: import('../../core/studio').Studio };
  void studio.ai.open().then(() => {
    const { designer } = studio.ai;
    if (designer && mode === 'pretend' && designer.state.provider.needsKey) designer.setKey('pretend-key', false);
    console.info(`Pretend answers from ${nameOf(designer!.state.provider)} are on`);
  });
}

export {};
