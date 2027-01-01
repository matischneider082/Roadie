/**
 * An answer of Roadie, taken apart into what is read and what can be tapped.
 *
 * The core writes plain lines, which the desktop app shows as they are. A line made only of requests in “quotation
 * marks”, the name of a place in the guide, and a wish for Sound design say what a tap would send. See
 * `crates/rh-ai/src/roadie/`.
 */
export type Part =
  | { kind: 'text'; text: string }
  | { kind: 'steps'; from: number; steps: string[] }
  | { kind: 'points'; points: string[] }
  | { kind: 'requests'; requests: string[] }
  | { kind: 'places'; places: string[] }
  | { kind: 'wish'; words: string };

const STEP = /^(\d+)\. (.+)$/;
const POINT = /^• (.+)$/;
const REQUESTS = /^(?:“[^”]+”\s*)+$/;
const PLACE = /^Guide · .+$/;
const WISH = /^Sound design · “(.+)”$/;

function partOf(line: string): Part {
  const step = STEP.exec(line);
  if (step) return { kind: 'steps', from: Number(step[1]), steps: [step[2]!] };
  const point = POINT.exec(line);
  if (point) return { kind: 'points', points: [point[1]!] };
  const wish = WISH.exec(line);
  if (wish) return { kind: 'wish', words: wish[1]! };
  if (REQUESTS.test(line)) return { kind: 'requests', requests: [...line.matchAll(/“([^”]+)”/g)].map(([, words]) => words!) };
  if (PLACE.test(line)) return { kind: 'places', places: [line] };
  return { kind: 'text', text: line };
}

/** Lines of the same kind belong together until an empty one parts them. */
function joined(last: Part | undefined, next: Part): Part | null {
  if (last?.kind === 'text' && next.kind === 'text') return { ...last, text: `${last.text}\n${next.text}` };
  if (last?.kind === 'steps' && next.kind === 'steps') return { ...last, steps: [...last.steps, ...next.steps] };
  if (last?.kind === 'points' && next.kind === 'points') return { ...last, points: [...last.points, ...next.points] };
  if (last?.kind === 'places' && next.kind === 'places') return { ...last, places: [...last.places, ...next.places] };
  return null;
}

export function partsOf(answer: string): Part[] {
  const parts: Part[] = [];
  let apart = true;
  for (const line of answer.split('\n')) {
    if (!line.trim()) {
      apart = true;
      continue;
    }
    const part = partOf(line);
    const both = apart ? null : joined(parts.at(-1), part);
    if (both) parts.splice(-1, 1, both);
    else parts.push(part);
    apart = false;
  }
  return parts;
}

/** For a list of places: what tells them apart, after the steps that all of them begin with. */
export function withoutCommonWay(places: readonly string[]): string[] {
  const ways = places.map((place) => place.split(' · '));
  const shortest = Math.min(...ways.map((way) => way.length - 1));
  let common = 0;
  while (places.length > 1 && common < shortest && ways.every((way) => way[common] === ways[0]![common])) common++;
  return ways.map((way) => way.slice(common).join(' · '));
}
