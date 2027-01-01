/** Keeps the screen on for hands that are on an instrument and not on the screen, and says so where it cannot. */
import { useEffect, useState } from 'react';

/**
 * `missing`: this page has no way to ask, as on every plain http address, which is what the "Same Wi-Fi" link is.
 * `refused`: the browser says no, for instance to save the battery. `asking`: it has not answered yet.
 */
export type ScreenState = 'asking' | 'awake' | 'refused' | 'missing';

interface Lock extends EventTarget {
  release(): Promise<void>;
}
interface Browser {
  wakeLock?: { request?(type: 'screen'): Promise<Lock> };
}

/** Some browsers want a touch before they say yes. After this long nobody waits for one any more. */
const PATIENCE_MS = 6000;
/** A lock that is gone this soon would only go again. */
const AT_ONCE_MS = 1000;

/** Tells every change, and starts with a first answer as soon as there is one. Returns how to let go. */
export function keepScreenOn(tell: (state: ScreenState) => void): () => void {
  const lock = (globalThis.navigator as Browser | undefined)?.wakeLock;
  if (typeof lock?.request !== 'function') {
    tell('missing');
    return () => {};
  }
  let told: ScreenState = 'asking';
  let held: Lock | null = null;
  let isAsking = false;
  let isOver = false;
  let patience: ReturnType<typeof setTimeout> | undefined;
  const say = (state: ScreenState) => {
    clearTimeout(patience);
    if (state === told) return;
    told = state;
    tell(state);
  };

  const ask = async (wasTouched: boolean) => {
    if (isOver || isAsking || held || document.visibilityState === 'hidden') return;
    isAsking = true;
    try {
      const given = await lock.request!('screen');
      if (isOver) return void given.release().catch(() => {});
      held = given;
      const since = Date.now();
      given.addEventListener('release', () => {
        held = null;
        // A page that is not seen loses it every time, and asks again when it is.
        if (isOver || document.visibilityState === 'hidden') return;
        if (Date.now() - since < AT_ONCE_MS) say('refused');
        else void ask(false);
      });
      say('awake');
    } catch {
      if (isOver) return;
      if (wasTouched) say('refused');
      else if (told !== 'refused') {
        clearTimeout(patience);
        patience = setTimeout(() => say('refused'), PATIENCE_MS);
      }
    } finally {
      isAsking = false;
    }
  };

  const onVisible = () => void ask(false);
  const onTouch = () => void ask(true);
  document.addEventListener('visibilitychange', onVisible);
  document.addEventListener('pointerup', onTouch, { capture: true });
  void ask(false);
  return () => {
    isOver = true;
    clearTimeout(patience);
    document.removeEventListener('visibilitychange', onVisible);
    document.removeEventListener('pointerup', onTouch, { capture: true });
    void held?.release().catch(() => {});
  };
}

/** For as long as the component is there. */
export function useWakeLock(): ScreenState {
  const [state, setState] = useState<ScreenState>('asking');
  useEffect(() => keepScreenOn(setState), []);
  return state;
}
