/** What the "Sound design" panel decides: which page, which words, which button helps, and MCP docs. */
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import type { Phase, ProblemKind, ProviderInfo } from '../src/core/ai';
import { AppsPage } from '../src/ui/ai/AppsPage';
import { listModels } from '../src/ui/ai/models';
import { pageBehind, pageFor, type AskPage } from '../src/ui/ai/state';
import { helpFor, phaseLine, waitedFor, whatIsSent } from '../src/ui/ai/words';

const service = (more: Partial<ProviderInfo> = {}): ProviderInfo => ({
  id: 'claude',
  name: 'Claude',
  note: '',
  keyPage: 'https://example.com/keys',
  billingPage: '',
  needsKey: true,
  local: false,
  defaultModel: 'one',
  models: [],
  defaultAddress: '',
  editAddress: false,
  webNote: '',
  ...more,
});
const ready = { ready: true };
const notReady = { ready: false };

describe('pages', () => {
  it('start with somebody to ask', () => {
    expect(pageFor('ask', notReady, false)).toBe('services');
    expect(pageFor('ask', ready, false)).toBe('ask');
  });
  it('go straight to the key when only that is missing', () => {
    expect(pageFor('ask', notReady, true)).toBe('service');
  });
  it('leave alone what the player opened', () => {
    for (const page of ['services', 'signin', 'service', 'models', 'apps'] as const) {
      expect(pageFor(page, notReady, true)).toBe(page);
      expect(pageFor(page, ready, true)).toBe(page);
    }
  });
  it('always lead back to the conversation, or to where one can choose', () => {
    const wayFrom = (page: AskPage, state: { ready: boolean }) => {
      const way: AskPage[] = [];
      for (let at = pageBehind(page, state); at; at = pageBehind(at, state)) way.push(at);
      return way;
    };
    expect(wayFrom('models', ready)).toEqual(['service', 'services', 'ask', 'roadie']);
    expect(wayFrom('signin', ready)).toEqual(['services', 'ask', 'roadie']);
    expect(wayFrom('apps', ready)).toEqual(['services', 'ask', 'roadie']);
    expect(wayFrom('models', notReady)).toEqual(['service', 'services', 'roadie']);
  });
});

describe('problems', () => {
  const help = (kind: ProblemKind, link = '', ideas = 3) => helpFor({ kind, link }, ideas).does;

  it('each come with the button that helps', () => {
    expect(help('noKey')).toBe('service');
    expect(help('badKey')).toBe('service');
    expect(help('noCredit', 'https://example.com')).toBe('link');
    expect(help('limitReached', 'https://example.com')).toBe('link');
    expect(help('badModel')).toBe('models');
    expect(help('badFormat')).toBe('models');
    expect(help('refused')).toBe('reword');
    for (const kind of ['tooFast', 'busy', 'unreadable', 'unreachable', 'timedOut', 'other'] as const) {
      expect(help(kind)).toBe('again');
    }
  });
  it('never offer a page that is not there', () => {
    expect(help('noCredit')).toBe('again');
    expect(help('limitReached')).toBe('again');
  });
  it('offer a shorter answer only when it can be shorter', () => {
    expect(help('cutOff')).toBe('one');
    expect(help('cutOff', '', 1)).toBe('again');
  });
});

describe('waiting', () => {
  it('says what is going on, in every phase', () => {
    const phases: Phase[] = ['asking', 'thinking', 'writing', 'waiting', 'listening'];
    for (const phase of phases) expect(phaseLine(phase, service())).not.toBe('');
    expect(phaseLine('asking', service())).toBe('Asking Claude');
    expect(phaseLine('asking', service({ id: 'custom', name: 'Other service' }))).toBe('Asking the service');
    expect(phaseLine('waiting', service({ id: 'custom', name: 'Other service' }))).toMatch(/^The service is busy/);
  });
  it('counts only once it takes a while', () => {
    expect(waitedFor(4900)).toBe('');
    expect(waitedFor(48_200)).toBe('48 s');
    expect(waitedFor(75_000)).toBe('1 min 15 s');
  });
});

describe('what is sent', () => {
  it('names who gets it', () => {
    expect(whatIsSent(service())).toContain('go to Claude.');
    expect(whatIsSent(service({ id: 'ollama', name: 'Ollama', local: true }))).toContain('Nothing leaves it.');
    expect(whatIsSent(service({ id: 'custom', name: 'Other service' }))).toContain('the address above');
  });
});

describe('models', () => {
  const recommended = [['large', 'best choice']] as const;
  const found = [
    { id: 'small', name: 'Small and quick' },
    { id: 'large', name: 'large' },
    { id: 'maker/large-2', name: 'maker/large-2' },
  ];
  const ids = (typed: string) => listModels(recommended, found, typed).choices.map(({ id }) => id);

  it('come once each, recommended ones first', () => {
    expect(ids('')).toEqual(['large', 'small', 'maker/large-2']);
    expect(listModels(recommended, found, '').choices[0]).toEqual({ id: 'large', word: 'Best choice' });
  });
  it('are found by any part of their name or of what is said about them', () => {
    expect(ids('LARGE')).toEqual(['large', 'maker/large-2']);
    expect(ids('quick small')).toEqual(['small']);
  });
  it('can be typed when they are not in the list', () => {
    expect(listModels(recommended, found, ' my-own ').own).toBe('my-own');
    expect(listModels(recommended, found, 'small').own).toBe('');
    expect(listModels(recommended, found, '  ').own).toBe('');
  });
});

describe('AppsPage MCP and derivation docs', () => {
  it('keeps the three desktop setup steps and documents roadie-mcp tools, resources, and derivations', () => {
    const html = renderToStaticMarkup(createElement(AppsPage));
    expect(html).toContain('Open Roadie, then Sound design. Choose Connect an AI app');
    expect(html).toContain('Switch on Let AI apps change my sounds and notes.');
    expect(html).toContain('Choose your app there and follow its steps.');
    for (const token of [
      'roadie-mcp',
      'search_gear',
      'get_sound_profile',
      'import_sound_profile',
      'match_tone',
      'roadie://encyclopedia/*',
      'roadie://lock',
      'roadie://profiles/schema',
      'roadie-derivation/v1',
    ]) {
      expect(html, token).toContain(token);
    }
  });
});
