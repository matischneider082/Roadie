/** An answer of Roadie in the panel: what of it can be tapped, and that nothing of it gets lost. */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { Studio } from '../src/core/studio';
import { partsOf, withoutCommonWay, type Part } from '../src/ui/ai/answer';
import { fakeBrowser, settle } from './support/browser';

describe('an answer', () => {
  it('is made of what is read, what can be sent, and where it leads', () => {
    expect(partsOf('Say it.\nLike this:\n“Tempo 100” “Mute track 1”\n\nMore\n“Undo”')).toEqual([
      { kind: 'text', text: 'Say it.\nLike this:' },
      { kind: 'requests', requests: ['Tempo 100', 'Mute track 1'] },
      { kind: 'text', text: 'More' },
      { kind: 'requests', requests: ['Undo'] },
    ]);
    expect(partsOf('1. Switch Cycle on.\n2. Press Record.\n\nGuide · Record · Loop')).toEqual([
      { kind: 'steps', from: 1, steps: ['Switch Cycle on.', 'Press Record.'] },
      { kind: 'places', places: ['Guide · Record · Loop'] },
    ]);
    expect(partsOf('You need:\n• A cable.\n• A guitar.\nThat is all.')).toEqual([
      { kind: 'text', text: 'You need:' },
      { kind: 'points', points: ['A cable.', 'A guitar.'] },
      { kind: 'text', text: 'That is all.' },
    ]);
    expect(partsOf('Sound design can make it:\nSound design · “a dusty “lo-fi” organ”')).toEqual([
      { kind: 'text', text: 'Sound design can make it:' },
      { kind: 'wish', words: 'a dusty “lo-fi” organ' },
    ]);
  });

  it('leaves alone what only looks like it', () => {
    for (const text of ['Try “Tempo 100” instead.', 'Guide', '10 bars were added.', '- 3 dB on the bass.', 'Undone: add “Bass”.']) {
      expect(partsOf(text), text).toEqual([{ kind: 'text', text }]);
    }
  });
});

describe('places', () => {
  it('leave out the way they have in common, and one alone is named in full', () => {
    expect(withoutCommonWay(['Guide · Song sheets', 'Guide · Share or save a copy'])).toEqual(['Song sheets', 'Share or save a copy']);
    expect(withoutCommonWay(['Guide · Share · To one person', 'Guide · Share · To all'])).toEqual(['To one person', 'To all']);
    expect(withoutCommonWay(['Guide · Share', 'Guide · Share · To all'])).toEqual(['Share', 'Share · To all']);
    expect(withoutCommonWay(['Guide · Share · To all'])).toEqual(['Guide · Share · To all']);
  });
});

describe('what the core says', () => {
  let studio: Studio;
  beforeEach(async () => {
    vi.spyOn(console, 'error').mockImplementation(() => {});
    fakeBrowser();
    studio = await Studio.create();
    await settle();
  });
  afterEach(async () => {
    await studio.dispose();
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });

  let run = 0;
  const say = (request: string) =>
    studio.roadie(++run, request)
      .flatMap((event) => (event.type === 'TEXT_MESSAGE_CONTENT' ? [event.delta] : event.type === 'TOOL_CALL_RESULT' ? [event.content] : []))
      .join('\n');
  const words = (part: Part): string[] => {
    switch (part.kind) {
      case 'text': return [part.text];
      case 'steps': return part.steps;
      case 'points': return part.points;
      case 'requests': return part.requests;
      case 'places': return part.places;
      case 'wish': return [part.words];
    }
  };

  it('is all there', () => {
    const letters = (text: string) => text.replace(/^\d+\. |^• /gm, '').replace(/Sound design · |[“”\s]/g, '');
    for (const request of ['Commands', 'The guide', 'How do I loop?', 'keyboard shortcuts', 'make it purple', 'A warm electric piano in a small club', 'Check my mix']) {
      const answer = say(request);
      expect(letters(partsOf(answer).flatMap(words).join('')), request).toBe(letters(answer));
    }
  });

  it('has something to tap wherever it did not understand, and in its list of commands', () => {
    const kinds = (request: string) => partsOf(say(request)).map(({ kind }) => kind);
    expect(kinds('make it purple')).toEqual(['text', 'requests']);
    expect(kinds('A warm electric piano in a small club')).toEqual(['text', 'wish']);
    expect(kinds('Write me a song')).toEqual(['text', 'places']);
    expect(kinds('Commands').filter((kind) => kind === 'requests')).toHaveLength(5);
    expect(kinds('The guide')).toEqual(['text', 'places']);
  });
});
