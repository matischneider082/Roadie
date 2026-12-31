import { useRef, useState } from 'react';
import { Button, Popover } from '../controls';
import { BARS } from '../frame/words';
import './jam.css';
import { GET_APP } from './links';

/** How others come into one's own song. A browser cannot be called by them, so the desktop app invites. */
export function SessionWords() {
  return (
    <>
      <p>
        Roadie for the desktop does the inviting. Open your song there, tap Session and send the link. Your guests
        need only a browser.
      </p>
      <a className="button answer large session-get" href={GET_APP} target="_blank" rel="noopener noreferrer">
        Get the desktop app
      </a>
      <p className="hint">Has somebody invited you? Open their link in this browser.</p>
    </>
  );
}

/** Playing together, from somebody's own page. The menu of a phone says the same. */
export function SessionButton() {
  const [isOpen, setOpen] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  return (
    <>
      <Button
        ref={button}
        icon="people"
        className="session-button"
        here={isOpen}
        aria-haspopup="dialog"
        aria-expanded={isOpen}
        // Also where only the glyph is left of it.
        aria-label="Session"
        title={BARS.Session}
        onClick={() => setOpen(!isOpen)}
      >
        Session
      </Button>
      {isOpen && (
        <Popover anchor={button} label="Session" className="session-about" onClose={() => setOpen(false)}>
          <h2>Invite people into your song</h2>
          <SessionWords />
        </Popover>
      )}
    </>
  );
}
