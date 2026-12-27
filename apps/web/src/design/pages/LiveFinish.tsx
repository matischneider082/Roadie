import { useState } from 'react';
import { GUITARS } from '../../ui/showroom/guitars';
import { FinishPicker, GuitarPicture, Room } from '../gear';

const guitar = GUITARS[1]!;

/** A guitar whose finish can be changed. */
export function LiveFinish({ from }: { from?: string }) {
  const [chosen, setChosen] = useState(0);
  return (
    <Room>
      <GuitarPicture guitar={guitar} finish={chosen} from={from} />
      <FinishPicker finishes={guitar.finishes} chosen={chosen} onChoose={setChosen} />
    </Room>
  );
}
