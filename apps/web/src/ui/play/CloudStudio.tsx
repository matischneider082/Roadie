import { useState } from 'react';
import { readCopy, type Snapshot } from '../../core/studioCopy';
import { useStudio } from '../../core/react';
import { Button } from '../controls';

type Profile = { revision: string; profile: string; snapshot: Snapshot | null };

/** Only explicit copies, in builds that have a place for them. Browser songs, credentials and learned commands stay local. */
export function CloudStudio({ onCopy }: { onCopy: (copy: Snapshot) => void }) {
  const studio = useStudio();
  const [account, setAccount] = useState<Profile>();
  const [busy, setBusy] = useState(false);
  const [message, say] = useState('');
  const [login, setLogin] = useState(false);

  const sync = import.meta.env.VITE_STUDIO_SYNC === '1' && location.protocol === 'https:';

  function localCopy(): Snapshot {
    return { version: 1, input: studio.view.input, sounds: studio.view.mySounds };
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
      onCopy(readCopy(JSON.stringify(current.snapshot)));
    } catch {
      say('Cloud unavailable. You can keep working locally.');
    } finally {
      setBusy(false);
    }
  }

  const hasRoom = import.meta.env.VITE_SESSION_ROOM === '1';
  if (!sync && !hasRoom) return null;
  return (
    <section aria-label="Studio copies">
      {hasRoom && <a href="/room/" target="_blank" rel="noopener noreferrer">Session room ↗</a>}
      {sync && (login ? <a href="/oauth2/start?rd=/">Sign in to your studio</a> : account ? (
        <>
          <span>{account.profile} · {account.snapshot?.sounds.length ?? 0} cloud sounds</span>
          <Button disabled={busy} onClick={() => void run('save')}>Save to cloud</Button>
          {account.snapshot && <>
            <Button disabled={busy} onClick={() => void run('restore')}>Restore copy</Button>
            <Button disabled={busy} onClick={() => void run('delete')}>Delete copy</Button>
            <span>What you restore stays in this browser after you sign out.</span>
          </>}
          <a href="/oauth2/sign_out?rd=/">Sign out</a>
        </>
      ) : <Button disabled={busy} onClick={() => void run('open')}>Open cloud studio</Button>)}
      <span role="status">{busy ? 'Working…' : message}</span>
    </section>
  );
}
