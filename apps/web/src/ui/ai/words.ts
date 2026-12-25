/** What the panel says, and what to offer when something went wrong. */
import type { Phase, Problem, ProviderInfo } from '../../core/ai';

/** One tap sends these. */
export const STARTERS: readonly string[] = ['Darker', 'More space', 'Like an old record', 'Softer attack', 'Surprise me'];

/** For the first time, when nobody knows yet what can be said. */
export const EXAMPLES: readonly string[] = [
  'A warm electric piano in a small club at night',
  'Deep, round bass that slides between notes',
  'Strings that swell slowly behind me',
];

/** The service as part of a sentence. */
export const nameOf = (provider: ProviderInfo): string => (provider.id === 'custom' ? 'The service' : provider.name);

/** What is going on, in one line. */
export function phaseLine(phase: Phase, provider: ProviderInfo): string {
  const name = nameOf(provider);
  switch (phase) {
    case 'idle':
      return '';
    case 'asking':
      return provider.id === 'custom' ? 'Asking the service' : `Asking ${name}`;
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
   * field, `service` and `models` open those pages, `link` opens `problem.link`.
   */
  does: 'again' | 'one' | 'reword' | 'service' | 'models' | 'link';
}

/** The one button that helps. */
export function helpFor(problem: Pick<Problem, 'kind' | 'link'>, ideas: number): Help {
  switch (problem.kind) {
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

/** Whom the wish goes to, and what of the player's goes with it. */
export function whatIsSent(provider: ProviderInfo): string {
  const what = 'Your wish and the settings of the sound you are playing';
  if (provider.local) return `${what} go to ${provider.name} on this computer. Nothing leaves it.`;
  const whom = provider.id === 'custom' ? 'the address above' : provider.name;
  return `${what} go to ${whom}. Your songs and your playing stay here.`;
}
