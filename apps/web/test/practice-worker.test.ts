import { afterAll, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { MAX_SCORE_BYTES } from '../src/core/practiceImport';

const worker = {
  onmessage: null as null | ((event: MessageEvent<unknown>) => void),
  postMessage: vi.fn(),
};
const request = { name: 'Exercise', midi: true, bytes: new Uint8Array([
  77,84,104,100,0,0,0,6,0,0,0,1,1,224,
  77,84,114,107,0,0,0,13,0,144,64,90,131,96,128,64,0,0,255,47,0,
]).buffer };
function send(data: unknown, overrides: Record<string, unknown> = {}) {
  worker.onmessage!({ origin: '', source: null, isTrusted: true, ports: [], data, ...overrides } as unknown as MessageEvent);
}

describe('practice worker message boundary', () => {
  beforeAll(async () => {
    vi.stubGlobal('self', worker);
    await import('../src/core/practice.worker');
  });
  beforeEach(() => { worker.postMessage.mockClear(); });
  afterAll(() => { vi.unstubAllGlobals(); });

  it('accepts a score from the dedicated worker port', () => {
    send(request);
    expect(worker.postMessage).toHaveBeenCalledWith({ score: expect.objectContaining({ name: 'Exercise' }) });
  });

  it('ignores window origins, senders, extra ports and synthetic events', () => {
    for (const metadata of [{ origin: 'https://example.com' }, { origin: 'null' }, { source: {} },
      { ports: [{}] }, { isTrusted: false }]) send(request, metadata);
    expect(worker.postMessage).not.toHaveBeenCalled();
  });

  it('rejects invalid requests before invoking a parser', () => {
    for (const data of [null, {}, { ...request, name: 123 }, { ...request, name: 'x'.repeat(1025) },
      { ...request, midi: 'yes' }, { ...request, bytes: [] }, { ...request, bytes: new ArrayBuffer(0) },
      { ...request, bytes: new ArrayBuffer(MAX_SCORE_BYTES + 1) }]) {
      send(data);
      expect(worker.postMessage).toHaveBeenLastCalledWith({ error: 'Invalid score import request.' });
      worker.postMessage.mockClear();
    }
  });
});
