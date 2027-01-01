/**
 * The only script of the design pages: it brings the amplifier on design/ to life. Until then, or without scripts, it is a
 * picture that cannot be reached, and the words over it say why. Also where the styles of both pages are put together.
 */
import '@astryxdesign/core/astryx.css';
import '../../ui/controls/controls.css';
import '../../ui/tokens.css';
import '../../ui/board/board.css';
import '../gear/gear.css';
import './pages.css';
import { createRoot } from 'react-dom/client';
import '../../ui/controls/keyboard';
import { LiveAmp } from './LiveAmp';

const place = document.getElementById('live-amp');
if (place) {
  place.inert = false;
  createRoot(place).render(<LiveAmp />);
}
