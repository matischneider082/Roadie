/**
 * Shared controls, drawn by the rules of docs/develop/look.md. All are at least 48 px to touch, work with the
 * keyboard, and are styled by controls.css with the tokens of tokens.css.
 *
 *     <Button icon="pencil" onClick={edit}>Edit</Button>                  a deed: an ivory word with its glyph
 *     <Button variant="switch" on={looping}>Cycle</Button>                a word with a lamp
 *     <Button variant="answer">Let in</Button>                            the one filled answer on a screen
 *     <Button variant="second">Stay</Button>                              the other answer, outlined
 *     <IconButton icon="mute" label="Mute Bass" variant="switch" on={muted} />
 *     <Chooser label="View" options={[{ value: 'a', label: 'A' }]} value={v} onChange={setV} />
 *
 *     <Slider name="Drive" value={drive} usual={0.3} onChange={setDrive} onEnd={done} />
 *         Number, line and name in one column. With `onSwitchOn` it says "Off".
 *     <Fader label="Bass volume" value={mix.volume} defaultValue={0.8} look="level" format={asDb}
 *       onChange={(volume) => studio.dispatch({ type: 'setMix', track, mix: { ...mix, volume } })}
 *       onEnd={() => studio.dispatch({ type: 'endGesture' })} />
 *         Only the line. Fills its parent, so size the parent or pass a className. Drag anywhere; it never jumps;
 *         sideways is finer; a double tap returns to defaultValue.
 *     <Meter channels={2} read={(status, channel) => status.masterPeak[channel] ?? 0} />
 *     <Knob name="Gain" value={gain} usual={0.4} onChange={setGain} onEnd={done} />
 *         Its number in the middle. Drag up or down anywhere on it. `usual` is marked, and a tap on the name goes back to it.
 *     <Footswitch label="Echo" on={on} figure={5} onPress={press} />
 *
 *     <Row current={isIt} detail="Warm and round" onClick={choose}>Velvet Room</Row>
 *     <Switch label="Click while recording" detail="..." on={on} onChange={setOn} />
 *     <Stepper label="Transpose" value={n} min={-12} max={12} onChange={setN} />
 *     <Field label="Name" value={name} onChange={...} />                  or the class `text-field` on an input
 *     <input {...useDraft(track.name, rename)} className="text-field" aria-label="Track name" />
 *         commits on Enter or leaving
 *
 *     {isOpen && <Sheet title="Guitar" onClose={close}>...</Sheet>}       side: right (default), left, bottom
 *     {isOpen && <SidePanel title="Session" onClose={close}>...</SidePanel>}   beside the view, not over it
 *     {isOpen && <Popover anchor={buttonRef} label="Tempo" onClose={close}>...</Popover>}
 *         The way back of a phone closes these as well, see back.ts. `{isOpen && <BackCloses onClose={close} />}` does
 *         it for anything else that covers the view.
 *     <MenuButton label="More for Bass" icon="more" items={[{ label: 'Delete', icon: 'trash', danger: true, onSelect }]} />
 *     {at && <Menu label="Add track" items={items} anchor={at} onClose={close} />}   anchor: a ref, or { x, y }
 *
 *     <Lamp on={isOn} />                                                  only for "on"
 *     <StringDot string={6} size={24} numbered />                         1 = high e, 6 = low E, 0 = none
 *     <Icon name="drum" />, <LargeGlyph name="next" />                    names: icons.tsx
 *
 * For canvas code: `palette`, `stringColor(string)`, `AT_REST`, `RECORDED`, `GAUGES`, `mix(a, b, share)`, the font
 * families `READ` and `HAND`, `useReducedMotion()`, `lengthOf(element, '--nut')` for a length from the styles, and
 * `useCanvas(redraw)`, which keeps a canvas sharp. For gestures:
 * `useLongPress(onLongPress, onClick)`, `useRepeat(action)` return button props. `isKeyboardUser()` tells whether arrow
 * keys belong to the control in focus or to the app.
 *
 * An area that scrolls needs the class `scrolls`; everywhere else a finger never scrolls or zooms
 * the page. Selection shared between views is in `../selection.ts`.
 */
import './controls.css';

export { BackCloses, dropFragment, useBackCloses } from './back';
export { Button, Caret, IconButton, type ButtonProps, type IconButtonProps } from './Button';
export { lengthOf, useCanvas, type CanvasSize } from './canvas';
export { Chooser, type ChooserProps, type Option } from './Chooser';
export { Fader, type FaderProps } from './Fader';
export { Field, type FieldProps } from './Field';
export { Footswitch, type FootswitchProps } from './Footswitch';
export { Icon, LargeGlyph, type IconName, type LargeGlyphName } from './icons';
export { isKeyboardUser } from './keyboard';
export { Knob, type KnobProps } from './Knob';
export { Lamp } from './Lamp';
export { Menu, MenuButton, type MenuItem, type MenuProps } from './Menu';
export { Meter } from './Meter';
export { AT_REST, fromPalette, GAUGES, HAND, mix, palette, READ, RECORDED, STRING_COLORS, stringColor } from './palette';
export { useReducedMotion } from './motion';
export { whenOpened } from './opened';
export { Popover, type Anchor, type PopoverProps } from './Popover';
export { Row, type RowProps } from './Row';
export { Sheet, type SheetProps } from './Sheet';
export { SidePanel, type SidePanelProps } from './SidePanel';
export { Slider, type SliderProps } from './Slider';
export { Stepper, StringDot, Switch, useLongPress, useRepeat } from './small';
export { useDraft } from './useDraft';
