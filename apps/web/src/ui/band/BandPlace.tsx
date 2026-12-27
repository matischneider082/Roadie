/** Where a view gives the band room. Without the switch nothing is there, and nothing of the band is loaded. */
import { lazy, Suspense } from 'react';
import { useExtra } from '../extras/extras';
import { Boundary } from '../frame/Boundary';

const Band = lazy(async () => ({ default: (await import('./Band')).Band }));

export function BandPlace() {
  // If the band falls over, the view goes on without it.
  return useExtra('band') ? <Boundary fallback={null}><Suspense fallback={null}><Band /></Suspense></Boundary> : null;
}
