import { useState } from 'react';
import type { InputConfig, Patch } from '../../core/model';
import { useStudio } from '../../core/react';
import { Button } from '../controls';

type Snapshot = { version: 1; input: InputConfig; sounds: Patch[] };
type Profile = { revision: string; profile: string; snapshot: Snapshot | null };

/** Only explicit copies. Browser songs, credentials and learned commands stay local. */
export function CloudStudio() {
  const studio = useStudio();
  const [account, setAccount] = useState<Profile>();
  const [busy, setBusy] = useState(false);
  const [message, say] = useState('');
  const [login, setLogin] = useState(false);

  async function run(action: 'open' | 'save' | 'restore' | 'delete') {
    if (busy) return;
    setBusy(true);
    say('');
    try {
      const write = action === 'save' || action === 'delete';
      if (write && !account) return;
      if (action === 'delete' && !window.confirm('Delete your cloud copy? Sounds on this device will stay.')) return;
      if (action === 'save' && !window.confirm('Copy all local My sounds and MIDI input settings into this profile? This replaces its previous cloud copy.')) return;
      const { input, mySounds } = studio.view;
      const snapshot: Snapshot = { version: 1, input, sounds: mySounds };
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
        return say(action === 'save' ? 'Cloud copy saved.' : 'Cloud copy deleted.');
      }
      const current: Profile = await res.json();
      setAccount(current);
      if (action !== 'restore' || !current.snapshot) return;
      if (current.revision !== account?.revision) return say('Profile updated. Check the account and restore again.');
      if (!window.confirm('Add these sounds and replace MIDI settings? They will stay on this browser after sign-out.')) return;
      studio.dispatch({ type: 'importSounds', json: JSON.stringify({ version: 1, sounds: current.snapshot.sounds }) });
      const notice = studio.view.notice;
      studio.dispatch({ type: 'setInput', config: current.snapshot.input });
      say(notice ?? 'MIDI settings applied.');
    } catch {
      say('Cloud unavailable. You can keep working locally.');
    } finally {
      setBusy(false);
    }
  }

  return (
    <section aria-label="Cloud studio">
      {login ? <a href="/oauth2/start?rd=/">Sign in to your studio</a> : account ? (
        <>
          <span>{account.profile} · {account.snapshot?.sounds.length ?? 0} cloud sounds</span>
          <Button disabled={busy} onClick={() => void run('save')}>Save to cloud</Button>
          {account.snapshot && <>
            <Button disabled={busy} onClick={() => void run('restore')}>Restore copy</Button>
            <Button disabled={busy} onClick={() => void run('delete')}>Delete copy</Button>
          </>}
          <a href="/oauth2/sign_out?rd=/">Sign out</a>
        </>
      ) : <Button disabled={busy} onClick={() => void run('open')}>Open cloud studio</Button>}
      <span role="status">{busy ? 'Working…' : message}</span>
    </section>
  );
}
