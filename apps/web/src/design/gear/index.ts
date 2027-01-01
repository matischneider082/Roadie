/**
 * Instruments, amps and cabinets, for the app and for the website. docs/develop/design-system.md shows when to use which.
 *
 *     <Room on="stage">                                   everything below stands in a room
 *       <AmpCard amp={ampHistoryOf('tweed')!} />      drawing, name, origin, tone, source
 *       <GuitarCard guitar={GUITARS[0]} />            website only: its finishes can be chosen without a script
 *       <InstrumentCard entry={instrumentHistoryOf('hearthCello')!} />   website only
 *       <AmpDrawing amp={amp} on />                   only the picture; `on` lights the lamp
 *       <GuitarPicture guitar={GUITARS[0]} finish={1} />   website only
 *       <ToneBars stats={[['Gain', 63]]} />
 *       <SpecList rows={[['Speakers', 'Four 12 in']]} />
 *       <FinishPicker finishes={guitar.finishes} chosen={i} onChoose={setI} />
 *     </Room>
 */
import './gear.css';

export { Room } from '../Room';
export { AmpDrawing } from './AmpDrawing';
export { AmpCard, Away, GearCard, GuitarCard, InstrumentCard } from './cards';
export { CircuitMods, FinishChoice, FinishPicker, inWords, SpecList, ToneBars } from './facts';
export { GuitarPicture, InstrumentPicture } from './pictures';
