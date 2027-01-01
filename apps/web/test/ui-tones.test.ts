/** "Which song?": finding a song, and what the pinned one does to a real session. */
import { beforeEach, describe, expect, it } from 'vitest';
import type { Patch, SessionView } from '../src/core/model';
import { SessionCore } from '../src/core/session';
import { indexSongs, MOST_RESULTS, nextRow, plain, searchSongs, slipsToBeginning, type Named } from '../src/ui/play/findSongs';
import { asName, currentPart, freeName, hasSteps, letGo, partAfter, pinnedSong, playableSongs, playPart, songOf } from '../src/ui/play/songs';
import { aboutSongs, countOf } from '../src/ui/play/SongSearch';
import { coreModule } from './support/core';

/** All songs, letter by letter, on a computer that is busy with something else. */
const SLOW_MS = 30_000;

const song = (title: string, artist: string): Named => ({ title, artist });
const SONGS = [
  song('Electric Feel', 'MGMT'),
  song('Feels Good', 'Tony! Toni! Toné!'),
  song('Dr. Feelgood', 'Mötley Crüe'),
  song('No Rain, No Flowers', 'The Black Keys'),
  song('Lean On', 'Major Lazer, DJ Snake & MØ'),
  song('T-Shirt', 'Migos'),
  song('FE!N', 'Travis Scott, Playboi Carti'),
  song('6:45', 'Naïka'),
  song('Rebelión (No Le Pegue a la Negra)', 'Joe Arroyo y La Verdad'),
  song('The Attention Deficit Track', 'Skream & Jackmaster'),
  song('Black Star', 'Skream & Jackmaster'),
];
const index = indexSongs(SONGS);
const find = (typed: string) => searchSongs(index, typed).map(({ title }) => title);

describe('what is typed', () => {
  it('loses everything that people leave out', () => {
    // The desktop app has the same list, in apps/native/src/ui/play/search.rs.
    for (const [written, expected] of [
      ['  Mötley   CRÜE ', 'motley crue'],
      ['Dr. Feelgood', 'dr feelgood'],
      ["I Guess That's Why", 'i guess thats why'],
      ['Simon & Garfunkel', 'simon and garfunkel'],
      ['DJ Snake & MØ', 'dj snake and mo'],
      ['Erlko\u0308nig', 'erlkonig'],
      ['Weiß, Łódź, Œuvre', 'weiss lodz oeuvre'],
      ['Toné!', 'tone'],
      ['FE!N', 'fein'],
      ['6:45', '645'],
      ['#1 Stunna', '1 stunna'],
      ['One Night/All Night', 'one night all night'],
      ['...', ''],
    ] as const) {
      expect(plain(written), written).toBe(expected);
    }
  });
});

describe('the search', () => {
  it('puts what fits better higher', () => {
    expect(find('feel')).toEqual(['Feels Good', 'Electric Feel', 'Dr. Feelgood']);
    expect(find('black')).toEqual(['Black Star', 'No Rain, No Flowers']);
    expect(find('feels good')[0]).toBe('Feels Good');
  });
  it('does not mind accents, punctuation, case, spaces and The', () => {
    expect(find('motley crue')).toEqual(['Dr. Feelgood']);
    expect(find('THE BLACK KEYS')).toEqual(['No Rain, No Flowers']);
    expect(find('attention deficit')).toEqual(['The Attention Deficit Track']);
    expect(find('rebelion')).toEqual(['Rebelión (No Le Pegue a la Negra)']);
    for (const typed of ['tshirt', 't shirt', 'T-shirt']) expect(find(typed)).toEqual(['T-Shirt']);
    for (const typed of ['6:45', '645', '6 45']) expect(find(typed)).toEqual(['6:45']);
    expect(find('fein')).toEqual(['FE!N']);
  });
  it('wants every word to be somewhere, in the title or the artist', () => {
    expect(find('mgmt electric')).toEqual(['Electric Feel']);
    expect(find('feel metallica')).toEqual([]);
  });
  it('forgives one slip for every five letters', () => {
    expect(find('elecrtic feel')).toEqual(['Electric Feel']);
    expect(find('skreem')).toEqual(['The Attention Deficit Track', 'Black Star']);
    expect(slipsToBeginning('eletric', 'electricity')).toBe(1);
    expect(slipsToBeginning('', 'word')).toBe(0);
  });
  it('forgives one for every three letters when that would find nothing', () => {
    expect(find('mgmd')).toEqual(['Electric Feel']);
    expect(find('skroom')).toEqual(['The Attention Deficit Track', 'Black Star']);
    expect(find('blck keys')).toEqual(['No Rain, No Flowers']);
    expect(find('xy')).toEqual([]);
    // With one that fits better in sight, the others stay out of it: "feal" is also close to "FE!N".
    expect(find('feel')).not.toContain('FE!N');
  });
  it('finds a song of the real list when a letter was left out', () => {
    const { songs } = new SessionCore(coreModule).catalog();
    const all = indexSongs(songs);
    for (const [typed, title] of [
      ['mony for nothing', 'Money for Nothing'], ['love bits', 'Love Bites'], ['blck sabbath', null], ['eltn john', null],
    ] as const) {
      const found = searchSongs(all, typed);
      expect(found.length, typed).toBeGreaterThan(0);
      if (title) expect(found[0]!.title).toBe(title);
    }
    // The third letter is where a finger slips most easily.
    const words = songs.filter(({ title }) => title.length > 3);
    const lost = words.filter((one) => !searchSongs(all, one.title.slice(0, 2) + one.title.slice(3)).includes(one));
    expect(lost.length / words.length).toBeLessThan(0.05);
  }, SLOW_MS);
  it('says how much it found, and what a song leads to before it is tapped', () => {
    expect([0, 1, 12, 298].map((count) => countOf('songs', count))).toEqual(['No songs', '1 song', '12 songs', '298 songs']);
    expect([0, 1, 6].map((count) => countOf('sounds', count))).toEqual(['No sounds', '1 sound', '6 sounds']);
    expect(aboutSongs(298, true, 'Flash FM')).toBe('These are on Flash FM. Unofficial tones. A tap plays a short example.');
    expect(aboutSongs(12, true)).toBe('Unofficial tones. A tap plays a short example.');
    // Not over a song that plays, and not for a guest.
    expect(aboutSongs(12, false)).toBe('Unofficial tones.');
    expect(aboutSongs(0, true)).toBe('Nothing like that in the list.');
  });
  it('lets the arrows stay in their column', () => {
    // Seven results in two columns: 0 1, 2 3, 4 5, 6. The desktop app has the same test.
    expect([0, 1, 4].map((at) => nextRow(at, 2, 7, true))).toEqual([2, 3, 6]);
    expect(nextRow(5, 2, 7, true)).toBe(6);
    expect(nextRow(6, 2, 7, true)).toBe(6);
    expect([6, 3, 1, 0].map((at) => nextRow(at, 2, 7, false))).toEqual([4, 1, 1, 0]);
    expect(nextRow(0, 1, 3, true)).toBe(1);
  });
  it('finds nothing for nothing, and keeps long lists short and in order', () => {
    expect(find('')).toEqual([]);
    expect(find(' !? ')).toEqual([]);
    const many = Array.from({ length: 90 }, (_, i) => song(`Song ${i}`, 'Somebody'));
    expect(searchSongs(indexSongs(many), 'song')).toEqual(many.slice(0, MOST_RESULTS));
  });
  it('finds every song of the real list by its title, and by title and artist in any order', () => {
    const { songs } = new SessionCore(coreModule).catalog();
    const all = indexSongs(songs);
    expect(songs.length).toBeGreaterThan(200);
    for (const one of songs) {
      expect(searchSongs(all, one.title)[0]).toBe(one);
      expect(searchSongs(all, `${one.artist} ${one.title}`)).toContain(one);
    }
  }, SLOW_MS);
});

describe('songs to play along with', () => {
  const catalog = new SessionCore(coreModule).catalog();
  const [keys] = catalog.patches.filter((p) => p.category === 'keys') as [Patch];
  const [bass] = catalog.patches.filter((p) => p.category === 'bass') as [Patch];
  const [groove] = catalog.grooves;
  const stock = (parts: [role: 'chords' | 'bass' | 'lead', preset: string][]) =>
    playableSongs({
      ...catalog,
      stations: [{ id: 'here', name: 'Here', music: '', sounds: [], groove: groove!.id }],
      songs: [{ title: 'A', artist: 'B', station: 'here', parts: parts.map(([role, preset]) => ({ role, preset, hint: 'Slowly' })) }],
    });

  it('leave out parts without a sound, and songs without parts', () => {
    const [one] = stock([['chords', 'still-being-made'], ['bass', bass.id]]);
    expect(one!.parts.map(({ name, patch }) => [name, patch.id])).toEqual([['Bass', bass.id]]);
    expect(one!.groove?.id).toBe(groove!.id);
    expect(stock([['chords', 'still-being-made']])).toEqual([]);
  });
  it('bring their own drummer when no station plays them', () => {
    const other = catalog.grooves[1]!;
    const parts = [{ role: 'bass' as const, preset: bass.id, hint: 'Slowly' }];
    const [one] = playableSongs({ ...catalog, songs: [{ title: 'A', artist: 'B', groove: other.id, parts }] });
    expect(one!.station).toBeNull();
    expect(one!.groove).toEqual(other);
  });
  it('tell two parts of a kind apart', () => {
    const [one] = stock([['chords', keys.id], ['bass', bass.id], ['chords', bass.id]]);
    expect(one!.parts.map(({ name }) => name)).toEqual(['Chords 1', 'Bass', 'Chords 2']);
  });

  describe('once pinned', () => {
    const [two] = stock([['bass', bass.id], ['chords', keys.id]]);
    const studio = () => {
      const core = new SessionCore(coreModule);
      core.dispatch({ type: 'newProject', template: 'justPlay' });
      return {
        get view(): SessionView {
          return core.view;
        },
        dispatch: (action: Parameters<SessionCore['dispatch']>[0]) => void core.dispatch(action),
      };
    };
    const sound = (view: SessionView) => view.project.tracks.find(({ id }) => id === view.armed)!.patch;
    beforeEach(() => pinnedSong.set(null));

    it('plays a tuned part without adding it to the factory shelf', () => {
      const at = studio();
      const [song] = playableSongs(catalog);
      const part = catalog.songs[0]!.parts[0]!;
      playPart(at, song!, 0);
      expect(sound(at.view).id).toBe(part.tone);
      const base = catalog.patches.find((p) => p.id === part.preset)!;
      expect(sound(at.view).macros).not.toEqual(base.macros);
      expect(catalog.patches.some((p) => p.id === part.tone)).toBe(false);
    });

    it('give the track the sound of a part at once, as a step of its own', () => {
      const at = studio();
      const before = sound(at.view).id;
      playPart(at, two!, 0);
      expect(sound(at.view).id).toBe(bass.id);
      expect(pinnedSong.get()).toEqual({ song: two, part: 0 });
      playPart(at, two!, 1);
      expect(sound(at.view).id).toBe(keys.id);
      at.dispatch({ type: 'undo' });
      expect(sound(at.view).id).toBe(bass.id);
      expect(currentPart(pinnedSong.get(), sound(at.view))).toBe(0);
      at.dispatch({ type: 'undo' });
      expect(sound(at.view).id).toBe(before);
    });
    it('lead the arrows round the parts, and back from any other sound', () => {
      const pinned = { song: two!, part: 0 };
      expect(partAfter(pinned, bass, 1)).toBe(1);
      expect(partAfter({ ...pinned, part: 1 }, keys, 1)).toBe(0);
      expect(partAfter(pinned, bass, -1)).toBe(1);
      expect(currentPart(pinned, { id: 'something-else' })).toBeNull();
      expect(partAfter(pinned, { id: 'something-else' }, 1)).toBe(0);
    });
    it('know which of two parts with the same sound was meant', () => {
      const [twice] = stock([['chords', keys.id], ['lead', keys.id]]);
      expect(currentPart({ song: twice!, part: 1 }, keys)).toBe(1);
      expect(partAfter({ song: twice!, part: 1 }, keys, 1)).toBe(0);
    });
    it('are what a pedal steps through as well, until the song is let go', () => {
      const at = studio();
      const pedal = () => {
        at.dispatch({ type: 'runRemote', command: 'nextSound' });
        return sound(at.view).id;
      };
      playPart(at, two!, 0);
      expect([pedal(), pedal(), pedal()]).toEqual([keys.id, bass.id, keys.id]);
      letGo(at);
      expect(pinnedSong.get()).toBeNull();
      expect([bass.id, keys.id]).not.toContain(pedal());
      // With one part there is nothing to go round, so the pedal does what the arrows do.
      const [one] = stock([['bass', bass.id]]);
      playPart(at, one!, 0);
      expect(hasSteps(pinnedSong.get(), sound(at.view))).toBe(false);
      expect(pedal()).not.toBe(bass.id);
    });
    it('are not for a drummer, whose pattern would end up on a piano', () => {
      const at = studio();
      const kit = catalog.patches.find(({ category }) => category === 'drums')!;
      at.dispatch({ type: 'setPreset', track: at.view.armed!, preset: kit.id });
      playPart(at, two!, 1);
      expect(sound(at.view).id).toBe(kit.id);
      expect(pinnedSong.get()).toEqual({ song: two, part: 1 });
      expect(hasSteps(pinnedSong.get(), sound(at.view))).toBe(false);
      expect(hasSteps(pinnedSong.get(), keys)).toBe(true);
    });
    it('do nothing without a track', () => {
      const at = studio();
      at.dispatch({ type: 'deleteTrack', track: at.view.armed! });
      playPart(at, two!, 0);
      expect(pinnedSong.get()).toBeNull();
    });
  });
});

describe('a song that had to be asked for', () => {
  const asked = ['bohemian rhapsody', 'Africa'];
  it('gives its name to what is kept, also after quick wishes about it', () => {
    expect(songOf(['The sound of bohemian rhapsody'], asked)).toBe('bohemian rhapsody');
    expect(songOf(['The sound of Bohemian Rhapsody, but softer'], asked)).toBe('bohemian rhapsody');
    expect(songOf(['The sound of Africa', 'Darker', 'More space'], asked)).toBe('Africa');
    expect(songOf(['The sound of Africa', 'A warm organ'], asked)).toBeNull();
    expect(songOf(['Darker'], asked)).toBeNull();
  });
  it('is written like a name, which nothing else has', () => {
    expect(asName('bohemian rhapsody')).toBe('Bohemian Rhapsody');
    expect(asName('élan vital')).toBe('Élan Vital');
    expect(asName('NO rain')).toBe('NO rain');
    expect(freeName('Africa', ['Keys', 'africa', 'Africa 2'])).toBe('Africa 3');
    expect(freeName('Africa', ['Keys'])).toBe('Africa');
  });
});
