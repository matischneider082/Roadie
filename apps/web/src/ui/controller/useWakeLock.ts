/** Keep the device screen awake while controller mode is visible, safely guarded for unsupported browsers. */
import { useEffect } from 'react';

interface WakeLockSentinelLike {
  release(): Promise<void>;
}

interface NavigatorWithWakeLock {
  wakeLock?: {
    request(type: 'screen'): Promise<WakeLockSentinelLike>;
  };
}

/** Acquire a screen wake lock while `active` is true, re-acquiring whenever the tab returns to the foreground. */
export function useWakeLock(active = true): void {
  useEffect(() => {
    if (!active) return;
    const nav = globalThis.navigator as NavigatorWithWakeLock | undefined;
    if (!nav?.wakeLock?.request) return;

    let released = false;
    let sentinel: WakeLockSentinelLike | null = null;

    const acquire = async () => {
      if (released || document.visibilityState === 'hidden') return;
      try {
        sentinel = await nav.wakeLock!.request('screen');
        if (released) {
          await sentinel.release();
          sentinel = null;
        }
      } catch {
        // Low-battery mode, background tab, or non-secure origin: stay quiet.
      }
    };

    const onVisibility = () => {
      if (document.visibilityState === 'visible') void acquire();
    };

    void acquire();
    document.addEventListener('visibilitychange', onVisibility);
    return () => {
      released = true;
      document.removeEventListener('visibilitychange', onVisibility);
      void sentinel?.release().catch(() => {});
      sentinel = null;
    };
  }, [active]);
}
