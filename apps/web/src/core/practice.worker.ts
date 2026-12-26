import { readMidi } from './practiceImport';
import { readNotation } from './notationImport';

self.onmessage = (event: MessageEvent<{ name: string; bytes: ArrayBuffer; midi: boolean }>) => {
  const { name, bytes, midi } = event.data;
  try {
    const score = midi ? readMidi(new Uint8Array(bytes), name) : readNotation(new Uint8Array(bytes), name);
    self.postMessage({ score });
  } catch (error) {
    self.postMessage({ error: error instanceof Error ? error.message.slice(0, 240) : 'Could not read this score.' });
  }
};
