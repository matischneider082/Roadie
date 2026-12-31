/** What the panel decides around its two conversations: where its pages lead, who answers, and which button helps. */
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { DesignerState, ProviderInfo, Turn } from '../src/core/ai';
import type { Brain } from '../src/core/ai/brain';
import { Designer } from '../src/core/ai/designer';
import type { Patch } from '../src/core/model';
import { Studio } from '../src/core/studio';
import { faceFor, moodAfter } from '../src/ui/ai/pickLook';
import { pageBehind, pageFor, pagesBehind } from '../src/ui/ai/state';
import { helpFor, phaseLine, whoAnswers } from '../src/ui/ai/words';
import { fakeBrowser, settle } from './support/browser';

const claude: ProviderInfo = {
  id: 'claude', name: 'Claude', note: '', keyPage: 'https://example.com/keys', billingPage: '', needsKey: true,
  local: false, defaultModel: 'one', models: [], defaultAddress: '', editAddress: false, webNote: '',
};
const turn: Turn = { wish: 'darker', reply: { say: 'Here you are.', sounds: [] }, picked: null };

describe('pages', () => {
  it('show a conversation that has an answer, whoever gave it', () => {
    expect(pageFor('ask', { ready: false, turns: [turn] }, false)).toBe('ask');
    expect(pageFor('ask', { ready: false, turns: [turn] }, true)).toBe('ask');
    expect(pageFor('ask', { ready: false, turns: [] }, false)).toBe('services');
    expect(pageBehind('services', { ready: false, turns: [turn] })).toBe('ask');
    expect(pageBehind('services', { ready: false, turns: [] })).toBe('roadie');
  });

  it('lead back to the conversation when that is where they were opened', () => {
    for (const page of ['service', 'models', 'signin'] as const) {
      expect(pageBehind(page, { ready: true }, page)).toBe('ask');
      expect(pageBehind(page, { ready: true }, 'apps')).toBe(page === 'models' ? 'service' : 'services');
      // Without anybody to ask, and nothing answered yet, there is none.
      expect(pageBehind(page, { ready: false, turns: [] }, page)).toBe(page === 'models' ? 'service' : 'services');
    }
  });

  it('are known all the way back, for the way back of a phone', () => {
    expect(pagesBehind('roadie', { ready: true })).toEqual([]);
    expect(pagesBehind('models', { ready: true })).toEqual(['roadie', 'ask', 'services', 'service']);
    expect(pagesBehind('models', { ready: false, turns: [] })).toEqual(['roadie', 'services', 'service']);
    // Past those that a button in the conversation has skipped.
    expect(pagesBehind('service', { ready: true }, 'service')).toEqual(['roadie', 'ask']);
    expect(pagesBehind('models', { ready: true }, 'service')).toEqual(['roadie', 'ask', 'service']);
  });
});

describe('who answers', () => {
  const by = (more: Partial<DesignerState>) => whoAnswers({ provider: claude, subscription: null, keychainApi: null, ...more });

  it('is named, with what it gets', () => {
    expect(by({}).name).toBe('Claude');
    expect(by({}).gets).toMatch(/your wish and the settings of this sound.*Your songs and your playing stay here/);
    expect(by({ provider: { ...claude, id: 'ollama', name: 'Ollama', local: true } }).gets).toMatch(/nothing leaves it/);
    expect(by({ provider: { ...claude, id: 'custom', name: 'Other service' } }).name).toBe('Your own service');
  });

  it('is the subscription or the key on the computer that is in use, not the service chosen before', () => {
    const chatgpt = by({ subscription: { provider: 'chatgpt', model: '' } });
    expect(chatgpt.name).toBe('ChatGPT');
    expect(chatgpt.gets).toMatch(/subscription.*your wish and the settings/i);
    const gemini = by({ keychainApi: { provider: 'gemini', model: '' } });
    expect(gemini.name).toBe('Gemini');
    expect(gemini.gets).toMatch(/keychain.*your wish and the settings/i);
  });

  it('says in the same words what it is doing, however it is reached', () => {
    const chatgpt = by({ subscription: { provider: 'chatgpt', model: '' } });
    expect(phaseLine('asking', chatgpt)).toBe('Asking ChatGPT');
    for (const step of ['invoke_subscription', 'invoke_keychain_api']) expect(phaseLine('asking', chatgpt, step)).toBe('ChatGPT is thinking');
    expect(phaseLine('asking', chatgpt, 'render_cards')).toBe('ChatGPT is writing the sound');
  });
});

describe('Roadie on the computer, which asks a subscription', () => {
  afterEach(() => vi.unstubAllGlobals());

  const problemAfter = async (answer: () => Promise<Response>) => {
    vi.stubGlobal('fetch', answer);
    const brain = { catalogue: async () => [claude], dispose: () => {} } as unknown as Brain;
    const designer = await Designer.create(null!, { brain, shelf: null });
    designer.useSubscription('claude', '');
    expect(await designer.ask('darker', {} as Patch)).toBeNull();
    return designer.state.problem!;
  };

  it.each([
    ['is not there', () => Promise.reject(new TypeError('Failed to fetch'))],
    ['does not know this browser any more', async () => new Response('', { status: 401 })],
    ['hangs up', async () => new Response('')],
  ])('leads to where it is paired when it %s', async (_, answer) => {
    const problem = await problemAfter(answer);
    expect(problem.say).toMatch(/^Roadie for the desktop did not answer/);
    expect(problem.say).not.toMatch(/AG-UI|stream|fetch|bridge/i);
    expect(problem.detail).not.toBe('');
    expect(helpFor(problem, 3, true)).toEqual({ label: 'Pair again', does: 'signin' });
  });

  it('says what the service said when that is what went wrong', async () => {
    const problem = await problemAfter(async () => new Response('data: {"type":"RUN_ERROR","message":"Claude is out of messages until 5 pm."}\n\n'));
    expect(problem.say).toBe('Claude is out of messages until 5 pm.');
    expect(helpFor(problem, 3, true).does).toBe('again');
  });
});

describe('the pick', () => {
  it('is glad for as long as sounds wait to be tried', () => {
    expect(faceFor({ mood: null, typing: false, playing: false, waits: true })).toBe('glad');
    expect(faceFor({ mood: 'speaks', typing: true, playing: true, waits: true })).toBe('speaks');
    expect(faceFor({ mood: null, typing: true, playing: true, waits: false })).toBe('listens');
  });

  it('is glad after it went to another bar', async () => {
    fakeBrowser();
    const studio = await Studio.create();
    await settle();
    expect(moodAfter(studio.roadie(1, 'go to bar 5'), false)).toBe('glad');
    await studio.dispose();
    vi.unstubAllGlobals();
  });
});
