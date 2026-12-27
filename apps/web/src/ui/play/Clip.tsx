import { useEffect, useRef, useState } from 'react';
import { CLIP_SECONDS, recordClip, videoType, type ClipFormat, type Take } from '../../core/clip';
import { download } from '../../core/download';
import { useJam, useStudio } from '../../core/react';
import { Button, Popover } from '../controls';
import { createStore } from '../store';

// Leaving Play stops a take. Keep the finished file available when the player comes back.
const latest = createStore<File | undefined>(undefined);
let generation = 0;

export function Clip({ closed }: { closed: boolean }) {
  const studio = useStudio();
  const jam = useJam();
  const anchor = useRef<HTMLButtonElement>(null);
  const take = useRef<Take | null>(null);
  const [open, setOpen] = useState(false);
  const [seconds, setSeconds] = useState(0);
  const file = latest.use();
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
    latest.set(undefined);
    setError('');
    try {
      const source = () => anchor.current?.closest('.surface')?.querySelector<HTMLCanvasElement>('canvas.neck') ?? null;
      const recording = recordClip(studio, source, format);
      take.current = recording;
      setOpen(false);
      setSeconds(CLIP_SECONDS);
      const timer = setInterval(() => setSeconds((s) => Math.max(1, s - 1)), 1000);
      try {
        const result = await recording.file;
        if (id === generation) latest.set(result);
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

  return (
    <>
      <Button ref={anchor} disabled={closed && !file} aria-expanded={open} className={seconds ? 'capturing' : ''}
        title={seconds ? 'Stop clip' : 'Share a clip of the neck or keys'}
        onClick={() => take.current ? take.current.stop() : setOpen(!open)}>
        {seconds ? `Stop ${seconds}s` : 'Clip'}
      </Button>
      {open && (
        <Popover anchor={anchor} label="Share a clip" className="clip-panel" onClose={() => setOpen(false)}>
          {file ? (
            <Preview file={file} onDiscard={() => latest.set(undefined)} />
          ) : (
            <>
              <p>Record up to {CLIP_SECONDS} seconds of the neck or keys. Video includes Roadie’s mix.</p>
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

function Preview({ file, onDiscard }: { file: File; onDiscard: () => void }) {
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
        <Button variant="answer" onClick={() => download(file.name, file, file.type)}>Save clip</Button>
        {navigator.canShare?.(data) && <Button onClick={() => navigator.share(data).catch((e) => {
          if (e.name !== 'AbortError') setFailed(true);
        })}>Share</Button>}
        <Button onClick={onDiscard}>New clip</Button>
      </div>
      {failed && <p role="alert">Couldn’t share. Save the clip to send it yourself.</p>}
    </>
  );
}
