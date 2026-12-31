/** What the panel says, and what to offer when something went wrong. */
import type { DesignerState, Phase, Problem, ProviderInfo } from '../../core/ai';

/** One tap sends these. */
export const STARTERS: readonly string[] = ['Darker', 'More space', 'Like an old record', 'Softer attack', 'Surprise me'];

/** For the first time, when nobody knows yet what can be said. */
export const EXAMPLES: readonly string[] = [
  'A warm electric piano in a small club at night',
  'Deep, round bass that slides between notes',
  'Strings that swell slowly behind me',
];

type Named = Pick<ProviderInfo, 'name'> & { id: string };

/** The service as part of a sentence. */
export const nameOf = ({ id, name }: Named): string => (id === 'custom' ? 'The service' : name);

const SUBSCRIPTIONS = { antigravity: 'Antigravity', claude: 'Claude', chatgpt: 'ChatGPT' } as const;
const KEYCHAIN = { claude: 'Claude', openAi: 'OpenAI', gemini: 'Gemini', openRouter: 'OpenRouter' } as const;

/** Who answers now, and what it gets of the player's. */
export function whoAnswers({ provider, subscription, keychainApi }: Pick<DesignerState, 'provider' | 'subscription' | 'keychainApi'>): Named & { gets: string } {
  const gets = 'It gets your wish and the settings of this sound. Your songs and your playing stay here.';
  if (subscription) return { id: subscription.provider, name: SUBSCRIPTIONS[subscription.provider], gets: `Through your subscription. ${gets}` };
  if (keychainApi) return { id: keychainApi.provider, name: KEYCHAIN[keychainApi.provider], gets: `With the key in your keychain. ${gets}` };
  if (provider.local) return { id: provider.id, name: provider.name, gets: 'It runs on this computer, and nothing leaves it.' };
  return { id: provider.id, name: provider.id === 'custom' ? 'Your own service' : provider.name, gets };
}

/** What is going on, in one line. Whoever is asked through the computer says it in `step`. */
export function phaseLine(phase: Phase, who: Named, step: string | null = null): string {
  const name = nameOf(who);
  if (step) return step === 'render_cards' ? `${name} is writing the sound` : `${name} is thinking`;
  switch (phase) {
    case 'idle':
      return '';
    case 'asking':
      return who.id === 'custom' ? 'Asking the service' : `Asking ${name}`;
    case 'thinking':
      return `${name} is thinking`;
    case 'writing':
      return `${name} is writing the sound`;
    case 'waiting':
      return `${name} is busy. Asking again in a moment`;
    case 'listening':
      return 'Trying out the sound';
  }
}

/** Seconds are only of interest once it takes a while. */
export function waitedFor(ms: number): string {
  const secs = Math.floor(ms / 1000);
  if (secs < 5) return '';
  if (secs < 60) return `${secs} s`;
  return `${Math.floor(secs / 60)} min ${secs % 60} s`;
}

export interface Help {
  label: string;
  /**
   * `again` sends the wish once more, `one` asks for a single sound, `reword` puts the wish back into the
   * field, `service`, `models` and `signin` open those pages, `link` opens `problem.link`.
   */
  does: 'again' | 'one' | 'reword' | 'service' | 'models' | 'signin' | 'link';
}

/** The one button that helps. `isPaired`: the wish went through Roadie on the computer. */
export function helpFor(problem: Pick<Problem, 'kind' | 'link'>, ideas: number, isPaired = false): Help {
  switch (problem.kind) {
    case 'unreachable':
      if (isPaired) return { label: 'Pair again', does: 'signin' };
      break;
    case 'noKey':
      return { label: 'Add a key', does: 'service' };
    case 'badKey':
      return { label: 'Change the key', does: 'service' };
    case 'noCredit':
    case 'limitReached':
      if (!problem.link) break;
      return { label: problem.kind === 'noCredit' ? 'Add credit' : 'See the limits', does: 'link' };
    case 'badAddress':
      return { label: 'Change the address', does: 'service' };
    case 'badModel':
    case 'badFormat':
      return { label: 'Choose a model', does: 'models' };
    case 'refused':
      return { label: 'Change the words', does: 'reword' };
    case 'cutOff':
      if (ideas > 1) return { label: 'Ask for one sound', does: 'one' };
  }
  return { label: 'Try again', does: 'again' };
}

/** What a service costs, in one line. Its own page says more. */
export function whatItTakes({ id, note }: Pick<ProviderInfo, 'id' | 'note'>): string {
  switch (id) {
    case 'gemini':
      return 'Free to start with';
    case 'claude':
      return 'Needs credit at Anthropic';
    case 'openAi':
      return 'The makers of ChatGPT. Needs credit there';
    case 'openRouter':
      return 'Models of many makers, some of them free';
    default:
      return note.replace(/\.$/, '');
  }
}

/** Where the browser does not hand over by itself what was copied. */
export function howToPaste(byFinger: boolean, onMac: boolean): string {
  return byFinger ? 'Hold your finger on the field, then tap Paste.' : `Click the field and press ${onMac ? 'Command' : 'Ctrl'} + V.`;
}

/** Whom the wish goes to, and what of the player's goes with it. */
export function whatIsSent(provider: ProviderInfo): string {
  const what = 'Your wish and the settings of the sound you are playing';
  if (provider.local) return `${what} go to ${provider.name} on this computer. Nothing leaves it.`;
  const whom = provider.id === 'custom' ? 'the address above' : provider.name;
  return `${what} go to ${whom}. Your songs and your playing stay here.`;
}
