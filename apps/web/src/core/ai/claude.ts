/**
 * Claude, through Anthropic's own library. It is loaded when it is first needed, so the page itself stays
 * small.
 */
import type Anthropic from '@anthropic-ai/sdk';
import type { Answer, ClaudeCall } from './types';

/** `thinking` until the first word of the answer is written. */
export type Stage = 'thinking' | 'writing';

const library = () => import('@anthropic-ai/sdk');

interface Line {
  key: string;
  /** Empty for the library's own. */
  address: string;
  timeoutSecs: number;
}

async function connect({ key, address, timeoutSecs }: Line): Promise<Anthropic> {
  const { default: Client } = await library();
  return new Client({
    apiKey: key,
    authToken: null,
    // The key belongs to the person in front of this page and goes nowhere but to Anthropic.
    dangerouslyAllowBrowser: true,
    // `rh_ai::job` decides about trying again, for every service alike.
    maxRetries: 0,
    timeout: timeoutSecs * 1000,
    logLevel: 'off',
    // The key must not travel on to another address, nor anything about this page along with it.
    fetchOptions: { redirect: 'error', credentials: 'omit', referrerPolicy: 'no-referrer' },
    ...(address && { baseURL: address }),
  });
}

/** Ask for sounds. Never throws. */
export async function askClaude(
  call: ClaudeCall,
  key: string,
  usualAddress: string,
  signal: AbortSignal,
  onStage: (stage: Stage) => void,
): Promise<Answer> {
  const address = call.address === usualAddress ? '' : call.address;
  return answerOf(async () => {
    const client = await connect({ key, address, timeoutSecs: call.timeoutSecs });
    const stream = client.beta.messages.stream(paramsOf(call), { signal });
    stream.on('streamEvent', (event) => {
      if (event.type === 'content_block_start') {
        onStage(event.content_block.type === 'text' ? 'writing' : 'thinking');
      }
    });
    const message = await stream.finalMessage();
    const text = message.content.findLast((block) => block.type === 'text');
    return { type: 'claude', stopReason: message.stop_reason, text: text?.text ?? '' };
  });
}

/** What is empty is left out: not every model knows it. */
function paramsOf(call: ClaudeCall): Anthropic.Beta.MessageCreateParamsNonStreaming {
  return {
    model: call.model,
    max_tokens: call.maxTokens,
    // The same for every wish, so from the second one on it is nearly free.
    system: [{ type: 'text', text: call.system, cache_control: { type: 'ephemeral' } }],
    messages: call.messages.map(({ role, text }) => ({ role, content: text })),
    output_config: {
      ...(call.effort && { effort: call.effort as Anthropic.Beta.BetaOutputConfig['effort'] }),
      ...(call.schema && { format: { type: 'json_schema' as const, schema: call.schema } }),
    },
    // If the model declines a harmless wish by mistake, Anthropic passes it to another one by itself.
    ...(call.beta && { betas: [call.beta], fallbacks: 'default' as const }),
  };
}

/** The models this key can use, in the shape of the web request it stands for. Never throws. */
export function listClaudeModels(key: string, address: string, timeoutSecs: number, signal: AbortSignal): Promise<Answer> {
  return answerOf(async () => {
    const client = await connect({ key, address, timeoutSecs });
    const page = await client.models.list({ limit: 1000 }, { signal });
    return { type: 'http', status: 200, retryAfter: null, body: JSON.stringify({ data: page.data }) };
  });
}

async function answerOf(work: () => Promise<Answer>): Promise<Answer> {
  try {
    return await work();
  } catch (error) {
    return explain(error, await library().catch(() => null));
  }
}

/** Errors that arrive in the middle of an answer have no status of their own. */
const STATUS_OF: Record<string, number> = {
  invalid_request_error: 400,
  authentication_error: 401,
  billing_error: 402,
  permission_error: 403,
  not_found_error: 404,
  rate_limit_error: 429,
  timeout_error: 504,
  overloaded_error: 529,
};

function explain(error: unknown, sdk: typeof import('@anthropic-ai/sdk') | null): Answer {
  if (!sdk) return { type: 'unreachable' };
  if (error instanceof sdk.APIConnectionTimeoutError) return { type: 'timedOut' };
  if (error instanceof sdk.APIUserAbortError || error instanceof sdk.APIConnectionError) return { type: 'unreachable' };
  if (error instanceof sdk.APIError) {
    return {
      type: 'http',
      status: error.status ?? STATUS_OF[error.type ?? ''] ?? 500,
      retryAfter: error.headers?.get('retry-after') ?? null,
      body: JSON.stringify(error.error ?? {}),
    };
  }
  // The library could not make sense of what came back.
  return { type: 'claude', stopReason: null, text: '' };
}
