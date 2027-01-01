import { useRef, useState } from 'react';
import type { Jam } from '../../core/jam';
import { Button, Popover, useBackCloses, type ButtonProps } from '../controls';
import './jam.css';
import { hostName } from './peopleWords';

interface LeaveButtonProps extends Pick<ButtonProps, 'size' | 'variant'> {
  jam: Jam;
  label?: string;
}

/** Asks once, because coming back takes another yes from the host. The way back of the phone asks the same. */
export function LeaveButton({ jam, label = 'Leave', ...look }: LeaveButtonProps) {
  const [asking, setAsking] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  const host = hostName(jam);
  useBackCloses(() => setAsking(true), !asking);
  return (
    <>
      <Button ref={button} {...look} className="leave-button" aria-haspopup="dialog" aria-expanded={asking} onClick={() => setAsking(!asking)}>
        {label}
      </Button>
      {asking && (
        <Popover anchor={button} label="Leave the session" className="leave-question" onClose={() => setAsking(false)}>
          <p>
            Leave the session?{' '}
            {jam.hasLink === false
              ? `To come back, open the link you were sent once more. Then ${host} has to let you in again.`
              : `To come back, ${host} has to let you in again.`}
          </p>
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
