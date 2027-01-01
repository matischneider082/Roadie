import { useRef, useState } from 'react';
import { inParts, limit, readCopy, type Snapshot } from '../../core/studioCopy';
import { download } from '../../core/download';
import { useStudio } from '../../core/react';
import { Button, Row, Sheet } from '../controls';
import { CloudStudio } from './CloudStudio';

const TOO_BIG = 'This file is too big for Roadie. Share fewer sounds at a time.';
const NOT_OURS = 'This is not a file from Roadie. Choose one that ends in .roadie.json or .rhsound.json.';

/** Everything My sounds has to do with files, so that the shelf itself is for playing. */
export function MoveSounds({ onClose }: { onClose: () => void }) {
  const studio = useStudio();
  const picker = useRef<HTMLInputElement>(null);
  /** A copy that was opened and waits for the answer. */
  const [copy, setCopy] = useState<Snapshot | null>(null);
  const [message, say] = useState('');
  const hasSounds = studio.view.mySounds.length > 0;

  const save = () => {
    const text = JSON.stringify({ version: 1, input: studio.view.input, sounds: studio.view.mySounds } satisfies Snapshot);
    try {
      readCopy(text);
    } catch {
      return say('There are too many sounds for one file. Share them a few at a time.');
    }
    download('My studio.roadie.json', text, 'application/json');
    say('Saved as “My studio.roadie.json”, where your browser keeps its downloads.');
  };
  const open = async (file: File) => {
    say('');
    if (file.size > 25 * limit) return say(TOO_BIG);
    const text = await file.text();
    const data = parsed(text);
    if (!data) return say(NOT_OURS);
    if (!('input' in data)) {
      // The core knows what sounds are, and says how it went.
      void studio.importSounds(file);
      return onClose();
    }
    try {
      setCopy(readCopy(text));
    } catch {
      say(file.size > limit ? TOO_BIG : NOT_OURS);
    }
  };
  const add = ({ input, sounds }: Snapshot) => {
    for (const part of inParts(sounds)) {
      studio.dispatch({ type: 'importSounds', json: JSON.stringify({ version: 1, sounds: part }) });
    }
    studio.dispatch({ type: 'setInput', config: input });
    onClose();
  };

  return (
    <Sheet title="Back up or move sounds" onClose={onClose}>
      {copy ? (
        <div className="copy-question" role="group" aria-label="Add these sounds?">
          <p>{questionFor(copy.sounds.length)}</p>
          <div>
            <Button variant="second" onClick={() => setCopy(null)}>
              Cancel
            </Button>
            <Button variant="answer" autoFocus onClick={() => add(copy)}>
              {copy.sounds.length ? 'Add' : 'Replace'}
            </Button>
          </div>
        </div>
      ) : (
        <div className="sound-files">
          <Row icon="save" detail="To be safe, or for another computer. Songs are not in it: save those under Songs." onClick={save}>
            Save my sounds and MIDI settings
          </Row>
          <Row icon="share" disabled={!hasSounds} detail="Only the sounds, for somebody else." onClick={() => studio.shareSounds()}>
            Share all as a file
          </Row>
          <Row icon="folder" detail="From either of these files." onClick={() => picker.current!.click()}>
            Import sounds
          </Row>
          <CloudStudio onCopy={setCopy} />
        </div>
      )}
      <p className="hint" role="status">{message}</p>
      <input
        ref={picker}
        type="file"
        hidden
        accept=".json,application/json"
        aria-label="Sound file"
        onChange={(event) => {
          const file = event.currentTarget.files?.[0];
          event.currentTarget.value = '';
          if (file) void open(file);
        }}
      />
    </Sheet>
  );
}

function parsed(text: string): object | null {
  try {
    const data: unknown = JSON.parse(text);
    return typeof data === 'object' ? data : null;
  } catch {
    return null;
  }
}

export function questionFor(sounds: number): string {
  if (sounds === 0) return 'There are no sounds in this file. Replace your MIDI settings with those in it?';
  return `Add ${sounds === 1 ? '1 sound' : `${sounds} sounds`}? Your MIDI settings are replaced.`;
}
