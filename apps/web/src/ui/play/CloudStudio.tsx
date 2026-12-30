import { useRef, useState } from 'react';
import { inParts, limit, readCopy, type Snapshot } from '../../core/studioCopy';
import { download } from '../../core/download';
import { useStudio } from '../../core/react';
import { Button } from '../controls';

type Profile = { revision: string; profile: string; snapshot: Snapshot | null };

/** Only explicit copies. Browser songs, credentials and learned commands stay local. */
export function CloudStudio() {
  const studio = useStudio();
  const [account, setAccount] = useState<Profile>();
  const picker = useRef<HTMLInputElement>(null);
  const [busy, setBusy] = useState(false);
  const [message, say] = useState('');
  const [login, setLogin] = useState(false);

  const sync = import.meta.env.VITE_STUDIO_SYNC === '1' && location.protocol === 'https:';

  function localCopy(): Snapshot {
    return { version: 1, input: studio.view.input, sounds: studio.view.mySounds };
  }

  function exportCopy() {
    try {
      const text = JSON.stringify(localCopy());
      readCopy(text);
      download('My studio.roadie.json', text, 'application/json');
      say('Local copy exported. Songs are saved separately.');
    } catch {
      say('Could not export this copy. Check the 2 MiB limit or share sounds separately.');
    }
  }

  function applyCopy(copy: Snapshot) {
    if (!window.confirm('Add these sounds and replace MIDI settings? They will stay on this browser after sign-out.')) return;
    const before = studio.view.mySounds.length;
    for (const sounds of inParts(copy.sounds)) {
      studio.dispatch({ type: 'importSounds', json: JSON.stringify({ version: 1, sounds }) });
    }
    const added = studio.view.mySounds.length - before;
    studio.dispatch({ type: 'setInput', config: copy.input });
    say(`${added} of ${copy.sounds.length} sounds added; any others were already here or did not fit. MIDI settings applied.`);
  }

  async function importCopy(file: File) {
    setBusy(true);
    try {
      if (file.size > limit) return say('The file exceeds 2 MiB.');
      applyCopy(readCopy(await file.text()));
    } catch {
      say('Could not read this studio file.');
    } finally {
      setBusy(false);
    }
  }

  // Use the open revision so a save cannot silently overwrite another tab’s changes.
  async function run(action: 'open' | 'save' | 'restore' | 'delete') {
    if (busy) return;
    setBusy(true);
    say('');
    try {
      const write = action === 'save' || action === 'delete';
      if (write && !account) return;
      if (action === 'delete' && !window.confirm('Delete your cloud copy? Sounds on this device will stay.')) return;
      if (action === 'save' && !window.confirm('Copy all local My sounds and MIDI input settings into this profile? This replaces its previous cloud copy.')) return;
      const snapshot = localCopy();
      const res = await fetch('/api/studio', {
        cache: 'no-store', redirect: 'error',
        method: action === 'save' ? 'PUT' : action === 'delete' ? 'DELETE' : 'GET',
        headers: write ? { 'If-Match': account!.revision, 'Content-Type': 'application/json' } : {},
        body: action === 'save' ? JSON.stringify(snapshot) : undefined,
      });
      if (res.status === 401) {
        setLogin(true);
        setAccount(undefined);
        return;
      }
      if (res.status === 409) {
        setAccount(undefined);
        return say('The cloud copy changed. Open your profile again before saving.');
      }
      if (!res.ok) return say(res.status === 413 ? 'The studio exceeds 2 MiB.' : 'Cloud request failed. Check your profile.');
      if (write) {
        const { revision } = await res.json();
        setAccount({ ...account!, revision, snapshot: action === 'save' ? snapshot : null });
        return say(action === 'save' ? 'Cloud copy saved. Songs are saved separately.' : 'Cloud copy deleted.');
      }
      const current: Profile = await res.json();
      setAccount(current);
      if (action !== 'restore' || !current.snapshot) return;
      if (current.revision !== account?.revision) return say('Profile updated. Check the account and restore again.');
      applyCopy(readCopy(JSON.stringify(current.snapshot)));
    } catch {
      say('Cloud unavailable. You can keep working locally.');
    } finally {
      setBusy(false);
    }
  }

  return (
    <section aria-label="Studio copies">
      {import.meta.env.VITE_SESSION_ROOM === '1' && (
        <a href="/room/" target="_blank" rel="noopener noreferrer">Session room ↗</a>
      )}
      <Button disabled={busy} onClick={exportCopy}>Export studio</Button>
      <Button disabled={busy} onClick={() => picker.current!.click()}>Import studio</Button>
      <input ref={picker} type="file" accept=".json,application/json" aria-label="Import studio" hidden onChange={(event) => {
        const file = event.currentTarget.files?.[0];
        event.currentTarget.value = '';
        if (file) void importCopy(file);
      }} />
      {sync && (login ? <a href="/oauth2/start?rd=/">Sign in to your studio</a> : account ? (
        <>
          <span>{account.profile} · {account.snapshot?.sounds.length ?? 0} cloud sounds</span>
          <Button disabled={busy} onClick={() => void run('save')}>Save to cloud</Button>
          {account.snapshot && <>
            <Button disabled={busy} onClick={() => void run('restore')}>Restore copy</Button>
            <Button disabled={busy} onClick={() => void run('delete')}>Delete copy</Button>
          </>}
          <a href="/oauth2/sign_out?rd=/">Sign out</a>
        </>
      ) : <Button disabled={busy} onClick={() => void run('open')}>Open cloud studio</Button>)}
      <span role="status">{busy ? 'Working…' : message}</span>
    </section>
  );
}
