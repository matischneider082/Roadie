/** What the search of the website (site/assets/search.js) makes of what somebody types, without a page around it. */
import { describe, expect, it } from 'vitest';

type Entry = [title: string, heading: string, url: string, text: string];
type Hit = { title: string; heading: string; url: string; about: string };
const script = new URL('../../../site/assets/search.js', import.meta.url).href;
const { reader } = (await import(/* @vite-ignore */ script)) as { reader: (index: Entry[]) => (typed: string) => Hit[] };

/** A small guide. Each part is there for the words that lead to it, or must not. */
const find = reader([
  ['What Roadie is', 'What it costs', 'guide/what-roadie-is/#what-it-costs', 'Nothing. Roadie is free and open source.'],
  ['Get Roadie', 'In the browser', 'guide/get-roadie/#in-the-browser', 'It runs on laptops, tablets and phones.'],
  ['Record, loop and capture', '', 'guide/record-and-loop/', 'Press the red button and play.'],
  ['Record, loop and capture', 'Loop', 'guide/record-and-loop/#loop', 'Each time round adds a layer. Record again to change it.'],
  ['Arrange and mix', 'Save and share', 'guide/arrange-and-mix/#save-and-share', 'Songs are saved while you work. Export the song as a file.'],
  ['Song tones', 'Import a score and practise privately', 'guide/song-tones/#import-a-score', 'Choose a song of my own. It is saved in the song, and my song stays here. Saved songs, one song after the other.'],
  ['When notes feel late', 'Fast response', 'guide/when-notes-feel-late/#fast-response', 'A low latency needs a wired connection.'],
  ['When notes feel late', 'Clicks and gaps', 'guide/when-notes-feel-late/#clicks-and-gaps', 'If the sound crackles, make the buffer larger. No sound stops then.'],
  ['Troubleshooting', 'No sound', 'guide/troubleshooting/#no-sound', 'Look at the volume first.'],
  ['Song tones', 'The pinned song', 'guide/song-tones/#the-pinned-song', 'Choosing a song pins it. The song keeps its tone, and a saved song has it still. Another song takes its place.'],
  ['Play a song', '', 'guide/play-a-song/', 'Choose a song and play it. The song waits for you.'],
  ['Tune', '', 'guide/tune/', 'With a microphone. The strings are tuned one by one.'],
  ['Licences', 'Which recordings can be used', 'develop/licences/#recordings', 'A recording needs a licence.'],
  // As in the real one, most parts have to do with a song.
  ...Array.from({ length: 12 }, (_, i): Entry => ['Shortcuts', `Key ${i}`, `guide/shortcuts/#key-${i}`, 'It works on the open song.']),
]);
const urls = (typed: string) => find(typed).map((hit) => hit.url);

describe('the search of the website', () => {
  it('puts the page about something before a part that only mentions it', () => {
    expect(urls('record')[0]).toBe('guide/record-and-loop/');
    expect(urls('record')).toContain('develop/licences/#recordings');
  });

  it('does not ask for the small words', () => {
    expect(urls('save my song')[0]).toBe('guide/arrange-and-mix/#save-and-share');
    expect(urls('how do I tune')).toEqual(['guide/tune/']);
    // With nothing else to go by, they are what is looked for.
    expect(urls('what it')).toContain('guide/what-roadie-is/#what-it-costs');
  });

  it('counts a word the more, the fewer parts have it', () => {
    // "Song" is nearly everywhere, and in the title of whole pages.
    expect(urls('save song')[0]).toBe('guide/arrange-and-mix/#save-and-share');
  });

  it('puts words that stand together in a heading first', () => {
    expect(urls('no sound')[0]).toBe('guide/troubleshooting/#no-sound');
  });

  it.each([
    ['crackling', 'guide/when-notes-feel-late/#clicks-and-gaps'],
    ['recorded', 'guide/record-and-loop/'],
    ['tuning', 'guide/tune/'],
    ['costing', 'guide/what-roadie-is/#what-it-costs'],
    ['microphones', 'guide/tune/'],
  ])('knows other forms of a word: %s', (typed, url) => expect(urls(typed)[0]).toBe(url));

  it.each([
    ['lataency', 'guide/when-notes-feel-late/#fast-response'],
    ['latancy', 'guide/when-notes-feel-late/#fast-response'],
    ['mircophone', 'guide/tune/'],
    ['tabelt', 'guide/get-roadie/#in-the-browser'],
  ])('forgives one wrong letter: %s', (typed, url) => expect(urls(typed)).toEqual([url]));

  it.each([
    ['price', 'guide/what-roadie-is/#what-it-costs'],
    ['android', 'guide/get-roadie/#in-the-browser'],
    ['iPad', 'guide/get-roadie/#in-the-browser'],
    ['chromebook', 'guide/get-roadie/#in-the-browser'],
    ['lag', 'guide/when-notes-feel-late/#fast-response'],
  ])('knows what else people call it: %s', (typed, url) => expect(urls(typed)[0]).toBe(url));

  it('finds nothing where there is nothing, and does not guess at short words', () => {
    expect(urls('xylophone')).toEqual([]);
    expect(urls('tax')).toEqual([]);
    expect(urls('')).toEqual([]);
    expect(urls('?!')).toEqual([]);
  });

  it('shows the place where the word stands', () => {
    expect(find('crackling')[0]!.about).toContain('crackles');
  });
});
