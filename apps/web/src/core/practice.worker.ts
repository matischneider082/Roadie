import { MAX_SCORE_BYTES, readMidi } from './practiceImport';
import { readNotation } from './notationImport';

// Never install this handler as a page's cross-window message listener.
if (typeof window !== 'undefined') throw new Error('Score import requires a worker.');

self.onmessage = (event: MessageEvent<unknown>) => {
  // A dedicated worker receives browser-delivered messages on its private port.
  // The implicit port has an empty origin and no source or transferred ports.
  if (event.origin !== '' || event.source !== null || !event.isTrusted || event.ports.length !== 0) return;

  const request = event.data;
  if (!request || typeof request !== 'object' ||
      !('name' in request) || typeof request.name !== 'string' || request.name.length > 1024 ||
      !('midi' in request) || typeof request.midi !== 'boolean' ||
      !('bytes' in request) || !(request.bytes instanceof ArrayBuffer) ||
      !request.bytes.byteLength || request.bytes.byteLength > MAX_SCORE_BYTES) {
    self.postMessage({ error: 'Invalid score import request.' });
    return;
  }
  const { name, bytes, midi } = request;
  try {
    const score = midi ? readMidi(new Uint8Array(bytes), name) : readNotation(new Uint8Array(bytes), name);
    self.postMessage({ score });
  } catch (error) {
    self.postMessage({ error: error instanceof Error ? error.message.slice(0, 240) : 'Could not read this score.' });
  }
};
