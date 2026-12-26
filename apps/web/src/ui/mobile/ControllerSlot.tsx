/** Typed integration slot replaced by ControllerView from controller-neon during Wave 3 integration. */
import { Button } from '../controls';

/** Props shared with ControllerView so App.tsx can swap components cleanly at integration. */
export interface ControllerSlotProps {
  onExit?: () => void;
}

/** Placeholder stage-controller surface rendered while ControllerView lives on its parallel branch. */
export function ControllerSlot({ onExit }: ControllerSlotProps) {
  return (
    <section className="controller-slot" aria-label="Controller">
      <div className="controller-slot-body">
        <h1>Controller</h1>
        <p>Stomp deck, stage shortcuts, and expression pad connect here once ControllerView is wired in.</p>
        {onExit && (
          <Button variant="second" icon="left" onClick={onExit}>
            Back to Play
          </Button>
        )}
      </div>
    </section>
  );
}
