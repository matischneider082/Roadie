import { MAX_SCORE_BYTES, type ImportedScore } from './practiceImport';

export async function importPracticeFile(file: File, signal: AbortSignal): Promise<ImportedScore> {
  if (file.size > MAX_SCORE_BYTES) throw new Error('Scores must be 8 MB or smaller.');
  const bytes = await file.arrayBuffer();
  if (signal.aborted) throw new Error('Import cancelled.');
  return new Promise((resolve, reject) => {
    const worker = new Worker(new URL('./practice.worker.ts', import.meta.url), { type: 'module' });
    const finish = () => { clearTimeout(timer); worker.terminate(); signal.removeEventListener('abort', cancel); };
    const cancel = () => { finish(); reject(new Error('Import cancelled.')); };
    const timer = setTimeout(() => { finish(); reject(new Error('This score took too long to read. Try a smaller file.')); }, 15_000);
    signal.addEventListener('abort', cancel, { once: true });
    worker.onmessage = (event: MessageEvent<{ score?: ImportedScore; error?: string }>) => {
      finish();
      if (event.data.score) resolve(event.data.score);
      else reject(new Error(event.data.error || 'Could not read this score.'));
    };
    worker.onerror = () => { finish(); reject(new Error('Could not read this score.')); };
    worker.postMessage({ name: file.name.replace(/\.[^.]+$/, ''), bytes, midi: /\.midi?$/i.test(file.name) }, [bytes]);
  });
}
