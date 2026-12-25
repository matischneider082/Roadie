import { useRef, useState } from 'react';
import type { Jam } from '../../core/jam';
import { Button, Popover } from '../controls';
import './jam.css';
import { hostName } from './peopleWords';

/** Asks once, because coming back takes another yes from the host. */
export function LeaveButton({ jam }: { jam: Jam }) {
  const [asking, setAsking] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  return (
    <>
      <Button ref={button} className="leave-button" aria-haspopup="dialog" aria-expanded={asking} onClick={() => setAsking(!asking)}>
        Leave
      </Button>
      {asking && (
        <Popover anchor={button} label="Leave the session" className="leave-question" onClose={() => setAsking(false)}>
          <p>Leave the session? To come back, {hostName(jam)} has to let you in again.</p>
          <div>
            <Button variant="second" onClick={() => setAsking(false)}>
              Stay
            </Button>
            <Button variant="answer" onClick={jam.leave}>
              Leave
            </Button>
          </div>
        </Popover>
      )}
    </>
  );
}
