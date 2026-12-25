/** What travels between the page and `crates/rh-ai`. The Rust side documents every field. */
import type { Patch } from '../types/Patch';

export type ProviderId = 'claude' | 'gemini' | 'openAi' | 'openRouter' | 'ollama' | 'lmStudio' | 'custom';

/** What a settings page shows about a service. */
export interface ProviderInfo {
  id: ProviderId;
  name: string;
  /** One short line under the name. */
  note: string;
  /** Where to create a key. Empty when none is needed. */
  keyPage: string;
  /** Where to add credit. Empty when it is free. */
  billingPage: string;
  needsKey: boolean;
  /** Runs on the player's own computer. */
  local: boolean;
  /** Empty when the player has to pick or type one. */
  defaultModel: string;
  /** Good choices to show before the real list is loaded: id and a word about it. */
  models: [id: string, word: string][];
  defaultAddress: string;
  /** Whether to offer the address for editing. */
  editAddress: boolean;
  /** An extra step in the browser version. Empty when there is none. */
  webNote: string;
}

/** Which service to ask and how to reach it. Holds no key. */
export interface Service {
  provider: ProviderId;
  model: string;
  address: string;
}

export interface ModelInfo {
  id: string;
  name: string;
}

export type ProblemKind =
  | 'noKey'
  | 'badKey'
  | 'noCredit'
  | 'limitReached'
  | 'tooFast'
  | 'busy'
  | 'badModel'
  | 'badFormat'
  | 'refused'
  | 'cutOff'
  | 'unreadable'
  | 'unreachable'
  | 'timedOut'
  /** Only here: a browser may not go there, or not with a key. */
  | 'badAddress'
  | 'other';

/** Why it did not work. `say` is the exact sentence for the player. Never contains the key. */
export interface Problem {
  kind: ProblemKind;
  say: string;
  /** A page that helps. Empty when there is none. */
  link: string;
  /** What the service itself said, for a "details" line. */
  detail: string;
  retryAfterSecs: number | null;
}

export interface Reply {
  /** One or two sentences to the player. */
  say: string;
  /** Never empty. */
  sounds: Patch[];
}

/** One exchange: what the player asked for and what came back. */
export interface Turn {
  wish: string;
  reply: Reply;
  /** Which of the reply's sounds the player went on with. */
  picked: number | null;
}

/** Everything the model gets to know. */
export interface Ask {
  wish: string;
  current: Patch;
  turns: Turn[];
  /** 1 to 3. */
  ideas: number;
}

export interface HttpRequest {
  method: 'GET' | 'POST';
  url: string;
  headers: [name: string, value: string][];
  body: string | null;
  timeoutSecs: number;
}

/** A call through Anthropic's own library. What is empty or null is to be left out. */
export interface ClaudeCall {
  model: string;
  address: string;
  maxTokens: number;
  system: string;
  messages: { role: 'user' | 'assistant'; text: string }[];
  schema: Record<string, unknown> | null;
  effort: string;
  beta: string;
  fallbacks: string;
  timeoutSecs: number;
}

/** How the answer format is requested; servers that refuse one get the next. */
export type SchemaMode = 'schema' | 'json' | 'words';

/** What to do next. */
export type Step =
  | { type: 'http'; request: HttpRequest }
  | { type: 'claude'; call: ClaudeCall }
  | { type: 'wait'; secs: number }
  | { type: 'done'; reply: Reply }
  | { type: 'failed'; problem: Problem };

/** What came of a step. */
export type Answer =
  | { type: 'http'; status: number; retryAfter: string | null; body: string }
  | { type: 'claude'; stopReason: string | null; text: string }
  | { type: 'unreachable' }
  | { type: 'timedOut' };

/** Measurements of a sound playing a short phrase. See `rh_ai::listen::Heard`. */
export interface Heard {
  loudness: number;
  peakDb: number;
  attackMs: number;
  decaySecs: number;
  releaseSecs: number;
  brightnessHz: number;
  lateBrightnessHz: number;
  bands: [number, number, number, number, number];
  warmth: number;
  noise: number;
  lowEnd: number;
  width: number;
  movementHz: number;
  movementDb: number;
  dynamicsDb: number;
}
