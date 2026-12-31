/** Saving and retrying dirty state in `Library`. */
import { IDBFactory } from 'fake-indexeddb';
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { Library } from '../src/core/library';
import { Storage } from '../src/core/storage';

beforeEach(() => {
  vi.stubGlobal('indexedDB', new IDBFactory());
});

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

test('a failed flush keeps song and settings dirty for the next save', async () => {
  const failed = vi.fn();
  const library = new Library({
    name: () => 'Test Song',
    projectJson: () => '{"version":1,"name":"Test Song"}',
    settingsJson: () => '{"volume":0.8}',
    failed,
    copied: vi.fn(),
  });

  const saveSpy = vi.spyOn(Storage.prototype, 'saveSong').mockRejectedValueOnce(new Error('quota'));
  const valueSpy = vi.spyOn(Storage.prototype, 'setValue');
  valueSpy.mockRejectedValueOnce(new Error('quota'));
  const errorSpy = vi.spyOn(console, 'error').mockImplementation(() => {});

  library.songChanged();
  library.settingsChanged();
  expect(await library.flush()).toBe(false);

  expect(failed).toHaveBeenCalledTimes(1);
  expect(errorSpy).toHaveBeenCalled();

  saveSpy.mockRestore();
  valueSpy.mockRestore();

  expect(await library.flush()).toBe(true);

  expect(await library.load(library.current)).toBe('{"version":1,"name":"Test Song"}');
  const restored = await library.restore();
  expect(restored.settings).toBe('{"volume":0.8}');
  expect(restored.project).toBe('{"version":1,"name":"Test Song"}');
  await library.close();
});

// Each window must retain its own edits even when both opened the same saved project.
test.each(['edit', 'delete'])('a stale tab keeps a separate copy after a concurrent %s', async (change) => {
  // Open independent libraries against the same database, as two tabs do.
  let project = 'original';
  const copied = vi.fn();
  const source = { name: () => 'Take', projectJson: () => project, settingsJson: () => '{}', failed: vi.fn(), copied };
  const first = new Library(source);
  const second = new Library(source);
  first.songChanged();
  await first.flush();
  const original = first.current;
  const saved = await second.restore();
  second.startNew(saved.id, saved.project);

  // The older window must never roll back a save or resurrect a deleted id.
  if (change === 'edit') {
    project = 'newer';
    first.songChanged();
    await first.flush();
  } else await first.delete(original);
  project = 'independent';
  second.songChanged();
  const initial = second.flush();
  // A second flush arriving during the first belongs to the same copy.
  project = 'independent again';
  second.songChanged();
  expect(await Promise.all([initial, second.flush()])).toEqual([false, true]);
  expect(await first.load(original)).toBe(change === 'edit' ? 'newer' : undefined);
  expect(second.current).not.toBe(original);
  expect(copied).toHaveBeenCalledTimes(1);
  expect(await first.list()).toHaveLength(change === 'edit' ? 2 : 1);
  expect(await second.restore()).toMatchObject({ id: second.current, project: 'independent again' });
  expect(source.failed).not.toHaveBeenCalled();
  await Promise.all([first.close(), second.close()]);
});
