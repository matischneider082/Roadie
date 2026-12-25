/** Runs a `LocalBrain` away from the page, which stays responsive meanwhile. */
import { LocalBrain, type FromWorker, type ToWorker } from './brain';

let brain: LocalBrain | undefined;

self.onmessage = async ({ data }: MessageEvent<ToWorker>) => {
  if ('module' in data) {
    brain = new LocalBrain(data.module);
    return;
  }
  let reply: FromWorker;
  try {
    const skill = brain![data.skill] as (...args: unknown[]) => unknown;
    reply = { id: data.id, result: await skill.apply(brain, data.args) };
  } catch (error) {
    reply = { id: data.id, error: error instanceof Error ? error.message : String(error) };
  }
  self.postMessage(reply);
};
