/**
 * The only script of the design pages: it brings the two things on design/ that can be tried to life. Until then, or
 * without scripts, they are pictures that cannot be reached. Also where the styles of both pages are put together.
 */
import '@astryxdesign/core/astryx.css';
import '../../ui/controls/controls.css';
import '../../ui/tokens.css';
import '../../ui/board/board.css';
import '../gear/gear.css';
import './pages.css';
import type { ReactNode } from 'react';
import { createRoot } from 'react-dom/client';
import '../../ui/controls/keyboard';
import { LiveAmp } from './LiveAmp';
import { LiveFinish } from './LiveFinish';

function wake(id: string, what: ReactNode): void {
  const place = document.getElementById(id);
  if (!place) return;
  place.inert = false;
  createRoot(place).render(what);
}

wake('live-amp', <LiveAmp />);
wake('live-finish', <LiveFinish from="../" />);
