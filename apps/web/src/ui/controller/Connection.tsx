/** What this screen controls, always in sight, and behind it how to connect to a computer or what one may do there. */
import { useRef, useState } from 'react';
import type { Jam } from '../../core/jam';
import { Caret, Lamp, Popover } from '../controls';
import { hostName, ownRightsInFull } from '../jam/peopleWords';
import { connectionSummary, whyStopped } from './logic';

/** In a tab of its own, because the pads stay where they are. */
export function GuideLink() {
  return (
    <a
      className="ctrl-guide"
      href="https://getroadie.cloud/guide/record-and-loop/#companion-controller-mode"
      target="_blank"
      rel="noopener noreferrer"
    >
      How the controller works
    </a>
  );
}

export function Connection({ jam }: { jam: Jam | null }) {
  const [isOpen, setOpen] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  const { label, detail, live, warning } = connectionSummary(jam);
  return (
    <>
      <button
        ref={button}
        type="button"
        className="ctrl-conn"
        aria-haspopup="dialog"
        aria-expanded={isOpen}
        onClick={() => setOpen(!isOpen)}
      >
        {jam && <Lamp on={live} />}
        <span className="ctrl-conn-text">
          <b>{label}</b>
          <small data-warning={warning || undefined}>{detail}</small>
        </span>
        <Caret />
      </button>
      {isOpen && (
        <Popover anchor={button} label="What this controls" className="ctrl-about" onClose={() => setOpen(false)}>
          {jam ? <Paired jam={jam} /> : <Alone />}
          <GuideLink />
        </Popover>
      )}
    </>
  );
}

function Alone() {
  return (
    <>
      <p>The pads change only the song on this device.</p>
      <h2>To control Roadie on a computer</h2>
      <ol>
        <li>
          On the computer, open the song in Roadie for the desktop and choose <b>Session</b>.
        </li>
        <li>
          Choose <b>Same Wi-Fi</b> or <b>Anywhere</b>, and switch on <b>Controller</b>.
        </li>
        <li>Scan the code there with your phone or tablet.</li>
        <li>
          On the computer, choose <b>Let in</b>.
        </li>
      </ol>
    </>
  );
}

function Paired({ jam }: { jam: Jam }) {
  const host = hostName(jam);
  const stopped = whyStopped(jam);
  if (stopped) {
    return (
      <p>
        {stopped.title}. {stopped.text}
      </p>
    );
  }
  return (
    <>
      <p>{ownRightsInFull(jam)}</p>
      {jam.me?.rights === 'control' && (
        <p>
          Want a track of your own? {host.charAt(0).toUpperCase() + host.slice(1)} can switch you to playing.
        </p>
      )}
    </>
  );
}
