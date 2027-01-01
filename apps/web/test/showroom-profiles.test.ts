import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  buildDerivation, hashConfig, loadSavedProfiles, parseUploadedProfile, saveProfiles, type SoundMeasurement, type SoundProfile,
} from '../src/core/measureProfile';
import { SessionCore } from '../src/core/session';
import { AMPS, CABS, COMPS, DIRTS, ECHOES, MICS, SPACES } from '../src/ui/board/kinds';
import {
  deleteProfile, editDraft, fileDraft, finished, isEdited, LOOKS, openProfile, profileOf, profileToHit, rigOf, save, takeDraft, withFamily, type Draft,
} from '../src/ui/showroom/profiles';
import { coreModule } from './support/core';

const { patches: sounds } = new SessionCore(coreModule).catalog();

const guitar: SoundMeasurement = {
  sampleRate: 48000, durationSecs: 3, peakDbfs: -6, rmsDbfs: -20, crestDb: 14, fundamentalHz: 220, nearestNote: 'A3', centsOff: 2,
  centroidHz: 2100, lowDb: -14, midDb: -10, highDb: -12, attackMs: 4, decayT60Secs: 2.6, harmonicTiltDb: -6,
};
const low: SoundMeasurement = { ...guitar, fundamentalHz: 55, nearestNote: 'A1', centroidHz: 240, lowDb: -8, midDb: -16, highDb: -40 };

const profile = (name: string): SoundProfile => profileOf({ ...takeDraft(guitar), name }, sounds);

let kept: Map<string, string>;
let isFull: boolean;
beforeEach(() => {
  kept = new Map();
  isFull = false;
  vi.stubGlobal('localStorage', {
    getItem: (key: string) => kept.get(key) ?? null,
    setItem: (key: string, value: string) => {
      if (isFull) throw new DOMException('full', 'QuotaExceededError');
      kept.set(key, value);
    },
  });
});
afterEach(() => {
  vi.unstubAllGlobals();
});
const names = () => loadSavedProfiles().map(({ name }) => name);

describe('a sound in the making', () => {
  it('is taken for a bass when it sounds like one, and looks like what it is', () => {
    expect(takeDraft(guitar)).toMatchObject({ family: 'guitar', model: 'singleCut', name: 'My tone', matched: true });
    expect(takeDraft(low)).toMatchObject({ family: 'bass', model: 'studioBass' });
    for (const family of ['guitar', 'bass'] as const) {
      const it = withFamily(takeDraft(guitar), family);
      expect(LOOKS[family]).toContain(it.model);
      expect(profileOf(it, sounds)).toMatchObject({ family, model: it.model, patch: { category: family } });
    }
  });

  it('keeps every word that was typed when the note is played again', () => {
    const typed: Draft = { ...takeDraft(guitar), name: 'Rehearsal tone', maker: 'Me', family: 'bass', model: 'bass', matched: false };
    expect(takeDraft(low, typed)).toEqual({ ...typed, measured: low });
    // Those of a file belong to the sound in the file.
    expect(takeDraft(low, fileDraft(profile('Theirs'), []))).toEqual(takeDraft(low));
  });

  it('leaves the sound of an opened file alone, whatever else is written about it', () => {
    const [bare] = parseUploadedProfile(JSON.stringify(sounds.find(({ id }) => id === 'velvet-room')));
    const it = fileDraft(bare!, [bare!]);
    expect(profileOf(it, sounds)).toMatchObject({ configHash: bare!.configHash, patch: bare!.patch });
    expect(profileOf({ ...it, maker: 'Somebody', name: '  Velvet Room ' }, sounds).configHash).toBe(bare!.configHash);
    const renamed = profileOf({ ...it, name: 'Late show' }, sounds);
    expect([renamed.name, renamed.patch.name]).toEqual(['Late show', 'Late show']);
    expect({ ...renamed.patch, name: '' }).toEqual({ ...bare!.patch, name: '' });
  });
});

describe('what is kept', () => {
  it('needs a name', () => {
    expect(save({ ...takeDraft(guitar), name: '  ' }, sounds)).toEqual({ refused: 'Give it a name first.', field: 'name' });
    expect(names()).toEqual([]);
  });

  it('takes the address of a source as its name, and says what is wrong with one', () => {
    const from = (url: string, label = '') => finished({ ...takeDraft(guitar), url, label }, sounds);
    expect(from('')).toMatchObject({ profile: { name: 'My tone' } });
    expect(from('')).not.toHaveProperty('profile.source');
    expect(from(' https://example.org/a ')).toMatchObject({ profile: { source: { label: 'https://example.org/a', url: 'https://example.org/a' } } });
    expect(from('https://example.org/a', 'The shop')).toMatchObject({ profile: { source: { label: 'The shop' } } });
    for (const wrong of ['example.org', 'ftp://example.org', 'https://me:secret@example.org']) {
      expect(from(wrong), wrong).toEqual({
        refused: 'The source has to be a web address that begins with https://, without a name or a password in it.', field: 'url',
      });
    }
    expect(from('', 'The shop')).toEqual({ refused: 'Add the web address of the source, or leave its name out.', field: 'url' });
  });

  it('can be opened again just as it was', () => {
    const answer = finished({ ...takeDraft(guitar), name: 'Late show', maker: 'Me' }, sounds);
    if ('refused' in answer) throw new Error(answer.refused);
    expect(parseUploadedProfile(answer.json)).toEqual([answer.profile]);
    expect(answer.profile.configHash).toBe(hashConfig(answer.profile.patch));
  });

  it('comes first in the list, once', () => {
    save({ ...takeDraft(guitar), name: 'One' }, sounds);
    save({ ...takeDraft(guitar), name: 'Two' }, sounds);
    save({ ...takeDraft(guitar), name: 'One', maker: 'Me' }, sounds);
    expect(names()).toEqual(['One', 'Two']);
    expect(loadSavedProfiles()[0]!.maker).toBe('Me');
  });

  it('takes the place of what it was before it was edited, and of nothing else', () => {
    saveProfiles(['One', 'Two', 'Three'].map(profile));
    const two = loadSavedProfiles()[1]!;
    save({ ...editDraft(two), name: 'Late show', maker: 'Me' }, sounds);
    expect(names().sort()).toEqual(['Late show', 'One', 'Three']);
    const [edited] = loadSavedProfiles();
    expect(edited).toMatchObject({ name: 'Late show', maker: 'Me', measurements: two.measurements });
    expect({ ...edited!.patch, name: '' }).toEqual({ ...two.patch, name: '' });
  });

  it('is edited without pushing aside a note that waits to be saved', () => {
    saveProfiles([profile('One')]);
    const waiting = takeDraft(guitar);
    const edit = editDraft(loadSavedProfiles()[0]!, waiting);
    expect(edit.under).toBe(waiting);
    // Looked at and left as it was, it is nothing that would have to be saved.
    expect(isEdited(edit, loadSavedProfiles())).toBe(false);
    expect(isEdited({ ...edit, maker: 'Me' }, loadSavedProfiles())).toBe(true);
    expect(isEdited(waiting, loadSavedProfiles())).toBe(true);
  });

  it('is not lost without a word when the browser is full', () => {
    isFull = true;
    expect(save(takeDraft(guitar), sounds)).toEqual({ refused: 'This browser has no room for it. Download the profile to keep it.' });
  });
});

describe('a file', () => {
  const file = (text: string, name = 'a.json') => new File([text], name);

  it('is opened at its first sound, with all others in reach', async () => {
    const bank = JSON.stringify([profile('One'), profile('Two')]);
    expect(await openProfile(file(bank))).toMatchObject({ name: 'One', bank: [{ name: 'One' }, { name: 'Two' }] });
  });

  it('is refused in words that help', async () => {
    const refused = (words: RegExp) => ({ refused: expect.stringMatching(words) });
    expect(await openProfile(file('[]'))).toEqual({ refused: 'There is no sound in this file. Choose another one.' });
    expect(await openProfile(file('{"hello":1}'))).toEqual(refused(/^This file is not a Roadie profile\./));
    expect(await openProfile(file('hello'))).toEqual(refused(/^This file is not a Roadie profile\./));
    const changed = JSON.stringify({ ...profile('One'), configHash: 'sha256:' + '0'.repeat(64) });
    expect(await openProfile(file(changed))).toEqual(refused(/^This profile was changed after Roadie saved it/));
    // Not even read, because it may be a whole film.
    const film = file('[]');
    Object.defineProperty(film, 'size', { value: 3e9 });
    film.text = vi.fn();
    expect(await openProfile(film)).toEqual(refused(/^This file is too large/));
    expect(film.text).not.toHaveBeenCalled();
  });
});

describe('Delete', () => {
  it('can be taken back, to the very same place', () => {
    saveProfiles(['One', 'Two', 'Three'].map(profile));
    const before = kept.get('roadie:profiles:v1');
    const gone = deleteProfile(profile('Two'))!;
    expect(names()).toEqual(['One', 'Three']);
    expect(gone.putBack()).toBe(true);
    expect(kept.get('roadie:profiles:v1')).toBe(before);
  });

  it('leaves alone what another window has saved in the meantime', () => {
    saveProfiles([profile('One')]);
    const gone = deleteProfile(profile('One'))!;
    saveProfiles([profile('Theirs')]);
    gone.putBack();
    expect(names().sort()).toEqual(['One', 'Theirs']);
  });

  it('says so when the browser does not let it', () => {
    saveProfiles([profile('One')]);
    isFull = true;
    expect(deleteProfile(profile('One'))).toBeNull();
    expect(names()).toEqual(['One']);
  });
});

describe('the rig of a profile', () => {
  it('has the names of the pedalboard and none from inside the program', () => {
    const inside = new Set([AMPS, CABS, MICS, DIRTS, COMPS, ECHOES, SPACES].flatMap((kinds) => kinds.map(({ value }) => value as string)));
    for (const heard of [guitar, low]) {
      const rows = rigOf(profileOf(takeDraft(heard), sounds).patch);
      expect(rows.map(([place]) => place).slice(0, 3)).toEqual(['Amp', 'Cabinet', 'Microphone']);
      for (const [, value] of rows) expect(inside.has(value), value).toBe(false);
    }
    expect(rigOf(profile('A').patch)).toContainEqual(['Amp', 'Night wire, hot rod']);
  });

  it('leaves out what is not heard', () => {
    const { patch } = profile('A');
    const places = (sound: typeof patch) => rigOf(sound).map(([place]) => place);
    const off = { ...patch, bypass: { ...patch.bypass, amp: true, echo: true } };
    expect(places(off)).not.toContain('Cabinet');
    expect(places(off)).not.toContain('Echo');
    expect(rigOf(off)[0]).toEqual(['Amp', 'Switched off']);
    const straight = { ...patch, shape: { ...patch.shape, cab: 'direct' as const } };
    expect(places(straight)).not.toContain('Microphone');
    expect(places({ ...patch, dirt: { ...patch.dirt, kind: 'none' } })).not.toContain('Drive');
  });

  it('stands on its card with how long it rings, and without a checksum', () => {
    const { specs, stats } = profileToHit(profile('A'));
    expect(specs).toMatchObject({ Amp: 'Night wire, hot rod', 'Rings for': '2.6 s' });
    expect(JSON.stringify(specs)).not.toMatch(/sha256|Hz|dB/);
    expect(stats).toBeDefined();
    // Nobody has measured what came from a file without a recording.
    const bare = profileToHit(buildDerivation(profile('A').patch, { ...guitar, durationSecs: 0 }));
    expect(bare).not.toHaveProperty('stats');
    expect(bare.specs).not.toHaveProperty('Rings for');
  });
});
