import type { Track } from '../../core/model';
import { DIRTS, MOTIONS } from '../board/kinds';
import { withDirt, withMotion } from '../board/pedals';
import { Row, Sheet } from '../controls';
import { useIsPhone } from '../mobile/viewport';
import { useSetSound } from './useSound';

export type EmptyPlace = 'dirt' | 'motion';

/** What an empty place can have, over the pads, which stay where they are. The first tap fills it. */
export function AddKind({ place, track, onClose }: { place: EmptyPlace; track: Track; onClose: () => void }) {
  const isPhone = useIsPhone();
  const setSound = useSetSound(track);
  const kinds =
    place === 'dirt'
      ? DIRTS.map((kind) => ({ ...kind, sound: () => withDirt(track.patch, kind.value) }))
      : MOTIONS.map((kind) => ({ ...kind, sound: () => withMotion(track.patch, kind.value) }));
  return (
    <Sheet title={`Add ${place}`} side={isPhone ? 'bottom' : 'right'} onClose={onClose}>
      <div className="ctrl-add">
        {kinds
          .filter(({ value }) => value !== 'none')
          .map(({ value, name, about, sound }) => (
            <Row
              key={value}
              detail={about}
              onClick={() => {
                setSound(sound());
                onClose();
              }}
            >
              {name}
            </Row>
          ))}
      </div>
    </Sheet>
  );
}
