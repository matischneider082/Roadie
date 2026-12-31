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
    parted: vi.fn(),
  });

  const saveSpy = vi.spyOn(Storage.prototype, 'saveSong').mockRejectedValueOnce(new Error('quota'));
  const valueSpy = vi.spyOn(Storage.prototype, 'setValue');
  valueSpy.mockRejectedValueOnce(new Error('quota'));
  const errorSpy = vi.spyOn(console, 'error').mockImplementation(() => {});

  library.songChanged();
  library.settingsChanged();
  await library.flush();

  expect(failed).toHaveBeenCalledTimes(1);
  expect(errorSpy).toHaveBeenCalled();

  saveSpy.mockRestore();
  valueSpy.mockRestore();

  await library.flush();

  expect(await library.load(library.current)).toBe('{"version":1,"name":"Test Song"}');
  const restored = await library.restore();
  expect(restored.settings).toBe('{"volume":0.8}');
  expect(restored.project).toBe('{"version":1,"name":"Test Song"}');
  await library.close();
});
