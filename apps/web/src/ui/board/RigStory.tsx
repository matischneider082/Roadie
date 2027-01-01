import { useRef, useState } from 'react';
import type { Patch } from '../../core/model';
import { useJam } from '../../core/react';
import { Button, Popover } from '../controls';
import { openShowroom } from '../frame/state';
import { ampHistoryOf, cabHistoryOf, micHistoryOf } from '../showroom/catalog';
import { AMPS, AMP_MODS, CABS, kindOf, MICS } from './kinds';
import { resolvedCab } from './pedals';

/** Whether its circuit can be changed. */
export const isModelled = (amp: Patch['shape']['amp']): boolean => amp !== 'none' && amp !== 'tape';

/** Opens where amplifier, cabinet and microphone come from, each under the name it has on the unit. */
export function RigStory({ shape }: Pick<Patch, 'shape'>) {
  const button = useRef<HTMLButtonElement>(null);
  const [isOpen, setOpen] = useState(false);
  const jam = useJam();
  const { amp, cab, mic, ampMod } = shape;
  const head = ampHistoryOf(amp);
  const stories = [
    {
      part: 'Amp',
      name: kindOf(AMPS, amp).name,
      story: head,
      more: head && isModelled(amp) ? { name: kindOf(AMP_MODS, ampMod).name, about: head.mods[ampMod] } : undefined,
    },
    { part: 'Cab', name: kindOf(CABS, cab).name, story: cabHistoryOf(cab) },
    { part: 'Mic', name: kindOf(MICS, mic).name, story: resolvedCab(shape) === 'direct' ? undefined : micHistoryOf(mic) },
  ];
  return (
    <>
      <button
        ref={button}
        type="button"
        className="board-amp-info"
        aria-label="Info about the rig"
        aria-haspopup="dialog"
        aria-expanded={isOpen}
        onClick={() => setOpen(!isOpen)}
      >
        Info
      </button>
      {isOpen && (
        <Popover anchor={button} label="About the rig" onClose={() => setOpen(false)}>
          <div className="rig-popover">
            <div className="rig-stories">
              {stories.map(
                ({ part, name, story, more }) =>
                  story && (
                    <section key={part}>
                      <h3>{name}</h3>
                      <small>
                        {part}, {story.era}
                        {story.name !== name && `. In the Showroom: ${story.name}`}
                      </small>
                      <p>{story.history}</p>
                      {more && (
                        <p>
                          <b>{more.name}:</b> {more.about}
                        </p>
                      )}
                      <a href={story.source.url} target="_blank" rel="noopener noreferrer">
                        Source: {story.source.label}
                      </a>
                    </section>
                  ),
              )}
            </div>
            {/* There is no showroom in a session. */}
            {!jam && (
              <div className="rig-foot">
                <Button
                  icon="guitar"
                  onClick={() => {
                    setOpen(false);
                    openShowroom('amp', amp);
                  }}
                >
                  Open in Showroom
                </Button>
              </div>
            )}
          </div>
        </Popover>
      )}
    </>
  );
}
