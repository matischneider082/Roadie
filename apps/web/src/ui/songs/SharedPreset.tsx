import { useEffect, useState } from 'react';
import { useStudio } from '../../core/react';
import { PRESET_FRAGMENT, readPresetLink } from '../../core/presetShare';
import { Button } from '../controls';

/** Never import a preset simply because its link was opened. */
export function SharedPreset() {
  // Show only the current link, even when Song is already open.
  const studio = useStudio();
  const [hash, setHash] = useState(() => location.hash);
  useEffect(() => {
    // Navigation to an unrelated fragment must also clear the old prompt.
    const refresh = () => setHash(location.hash);
    window.addEventListener('hashchange', refresh);
    return () => window.removeEventListener('hashchange', refresh);
  }, []);
  if (!hash.startsWith(PRESET_FRAGMENT)) return null;
  // Clear only this sound, leaving a later navigation intact.
  const dismiss = () => {
    if (location.hash !== hash) return;
    history.replaceState(history.state, '', location.pathname + location.search);
    setHash('');
  };
  try {
    // Parse settings locally and wait for a separate explicit import.
    const preset = readPresetLink(hash);
    return <section>
      <h3>Shared sound</h3>
      <p>Import <b>{preset.name}</b> into My sounds? This link contains settings only, not a recording or song. Only import sounds you trust.</p>
      <div className="practice-row">
        <Button variant="answer" onClick={() => { if (location.hash !== hash) return; studio.dispatch({ type: 'importSounds', json: preset.json }); dismiss(); }}>Import sound</Button>
        <Button onClick={dismiss}>Dismiss</Button>
      </div>
    </section>;
  } catch {
    return <section><p role="alert">This preset link could not be read.</p><Button onClick={dismiss}>Dismiss</Button></section>;
  }
}
