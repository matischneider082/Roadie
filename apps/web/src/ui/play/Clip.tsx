import { useEffect, useRef, useState } from 'react';
import { CLIP_SECONDS, recordClip, videoType, type ClipFormat, type Take } from '../../core/clip';
import { download } from '../../core/download';
import { useJam, useStudio } from '../../core/react';
import { Button, Popover } from '../controls';
import { createStore } from '../store';

interface Finished {
  file: File;
  isSaved: boolean;
}
// Leaving Play stops a take. Keep the finished file available when the player comes back.
const latest = createStore<Finished | undefined>(undefined);
let generation = 0;

export function Clip({ closed }: { closed: boolean }) {
  const studio = useStudio();
  const jam = useJam();
  const anchor = useRef<HTMLButtonElement>(null);
  const take = useRef<Take | null>(null);
  const [open, setOpen] = useState(false);
  const [seconds, setSeconds] = useState(0);
  const finished = latest.use();
  const isWaiting = !!finished && !finished.isSaved;
  /** On the way to another clip. The last one stays until that is there. */
  const [again, setAgain] = useState(false);
  const [error, setError] = useState('');
  useEffect(() => () => {
    take.current?.stop();
    take.current = null;
  }, []);
  useEffect(() => {
    if (closed || jam) take.current?.stop();
  }, [closed, jam]);
  if (jam) return null;

  async function start(format: ClipFormat) {
    const id = ++generation;
    setError('');
    try {
      const source = () => anchor.current?.closest('.surface')?.querySelector<HTMLCanvasElement>('canvas.neck') ?? null;
      const recording = recordClip(studio, source, format);
      take.current = recording;
      setOpen(false);
      setSeconds(CLIP_SECONDS);
      const timer = setInterval(() => setSeconds((s) => Math.max(1, s - 1)), 1000);
      try {
        const file = await recording.file;
        if (id === generation) latest.set({ file, isSaved: false });
        setAgain(false);
      } finally {
        clearInterval(timer);
        if (take.current === recording) {
          take.current = null;
          setSeconds(0);
          setOpen(true);
        }
      }
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : 'Could not record this clip.');
      setOpen(true);
    }
  }

  const close = () => {
    setOpen(false);
    setAgain(false);
    setError('');
  };
  return (
    <>
      <Button ref={anchor} disabled={closed && !finished} aria-expanded={open} className={seconds ? 'clip-button capturing' : 'clip-button'}
        data-waiting={(isWaiting && !seconds) || undefined} icon={seconds ? 'stop' : isWaiting ? 'check' : 'record'} opens={!seconds}
        title={seconds ? 'Stop clip' : isWaiting ? 'Look at your clip, save it or share it' : 'Share a clip of the neck or keys'}
        onClick={() => take.current ? take.current.stop() : open ? close() : setOpen(true)}>
        {seconds ? `Stop ${seconds}s` : isWaiting ? 'Clip ready' : 'Clip'}
      </Button>
      {open && (
        <Popover anchor={anchor} label="Share a clip" className="clip-panel" onClose={close}>
          {finished && !again ? (
            <Preview file={finished.file} onSaved={() => latest.set({ ...finished, isSaved: true })} onAgain={() => setAgain(true)} />
          ) : (
            <>
              <p>
                Record up to {CLIP_SECONDS} seconds of the neck or keys. Video includes Roadie’s mix.
                {isWaiting && ' Your last clip stays until the new one is there.'}
              </p>
              <div>
                {videoType() && <Button variant="answer" onClick={() => start('video')}>Record video</Button>}
                <Button onClick={() => start('gif')}>Silent GIF</Button>
              </div>
              {!videoType() && <p>This browser can only record GIFs.</p>}
            </>
          )}
          {error && <p role="alert">{error}</p>}
        </Popover>
      )}
    </>
  );
}

function Preview({ file, onSaved, onAgain }: { file: File; onSaved: () => void; onAgain: () => void }) {
  const [url, setUrl] = useState('');
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    const src = URL.createObjectURL(file);
    setUrl(src);
    return () => URL.revokeObjectURL(src);
  }, [file]);
  const data = { files: [file] };
  return (
    <>
      {url && (file.type === 'image/gif' ? <img src={url} alt="Recorded notes" /> : <video src={url} loop playsInline controls />)}
      <p>{file.name} · {Math.ceil(file.size / 1024)} KB</p>
      <div>
        <Button variant="answer" onClick={() => {
          download(file.name, file, file.type);
          onSaved();
        }}>Save clip</Button>
        {navigator.canShare?.(data) && <Button onClick={() => navigator.share(data).then(onSaved, (e) => {
          if (e.name !== 'AbortError') setFailed(true);
        })}>Share</Button>}
        <Button onClick={onAgain}>New clip</Button>
      </div>
      {failed && <p role="alert">Couldn’t share. Save the clip to send it yourself.</p>}
    </>
  );
}
