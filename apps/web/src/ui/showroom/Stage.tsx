import { useLayoutEffect, useRef, useState, type RefObject } from 'react';
import { Chooser, IconButton, useReducedMotion } from '../controls';
import type { ShowcaseModel } from './geometry';
import { GUITARS, type Finish } from './guitars';
import { CAMERAS, createRenderer, type Camera } from './renderer';

export interface Look {
  model: ShowcaseModel;
  finish: Finish;
}
/** For a sound that nobody has measured yet. */
export const PLAIN: Look = { model: 'singleCut', finish: GUITARS[0]!.finishes[0] };

/** Whatever has a neck, with pickups below it and a headstock above. */
export const isGuitar = ({ model }: Look): boolean => model === 'bass' || GUITARS.some(({ id }) => id === model);
const AROUND: Record<Camera, string> = { full: 'Front', pickups: 'Detail', headstock: 'Angle' };

interface StageProps {
  /** Null while there is nothing to show. */
  look: Look | null;
  name: string;
  /** Lets the strings swing, and stops them. */
  strings: RefObject<((on: boolean) => void) | null>;
}

/** One thing in the light, to turn, to come closer to, and to see from three sides. */
export function Stage({ look, name, strings }: StageProps) {
  const calm = useReducedMotion();
  const [camera, setCamera] = useState<Camera>('full');
  const host = useRef<HTMLDivElement>(null);
  const renderer = useRef<ReturnType<typeof createRenderer> | null>(null);
  const { model, finish } = look ?? PLAIN;

  useLayoutEffect(() => {
    const view = createRenderer(host.current!, model, finish, calm);
    renderer.current = view;
    view.camera(camera);
    strings.current = view.pluck;
    return () => {
      renderer.current = null;
      strings.current = null;
      view.dispose();
    };
  }, [calm]);
  useLayoutEffect(() => {
    renderer.current?.setModel(model, finish);
  }, [model, finish]);

  return (
    <>
      <div ref={host} className="showroom-canvas" role="img" hidden={!look} aria-label={`${name}. Drag to rotate. Pinch or scroll to zoom.`} />
      <div className="showroom-views" hidden={!look}>
        <Chooser
          size="dense"
          label="View"
          options={CAMERAS.map(({ value, label }) => ({ value, label: look && isGuitar(look) ? label : AROUND[value] }))}
          value={camera}
          onChange={(next) => {
            setCamera(next);
            renderer.current?.camera(next);
          }}
        />
        <IconButton icon="reset" label="Turn model" onClick={() => renderer.current?.turn()} />
        <IconButton className="showroom-zoom" icon="plus" label="Zoom in" onClick={() => renderer.current?.magnify(1.22)} />
        <IconButton className="showroom-zoom" icon="minus" label="Zoom out" onClick={() => renderer.current?.magnify(1 / 1.22)} />
      </div>
    </>
  );
}
