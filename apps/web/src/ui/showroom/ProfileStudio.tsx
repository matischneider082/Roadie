import { useEffect, useRef, useState } from 'react';
import { download, fileName } from '../../core/download';
import {
  buildDerivation,
  loadSavedProfiles,
  measureAudioFile,
  measurementToPatch,
  parseUploadedProfile,
  PROFILE_BYTES,
  PROFILE_FAMILIES,
  recordMicSample,
  saveProfiles,
  serializeProfile,
  type SoundMeasurement,
  type SoundProfile,
} from '../../core/measureProfile';
import type { Patch } from '../../core/model';
import { AMPS, AMP_MODS, CABS, COMPS, DIRTS, ECHOES, kindOf, MICS, PICKUPS, SPACES } from '../board/kinds';
import { Button, Field } from '../controls';
import { SHOWCASE_MODELS } from './geometry';
import { GUITARS } from './guitars';
import './showroom.css';

export interface ProfileStudioProps {
  basePatch: Patch;
  onSave?: (profile: SoundProfile) => void;
  onEquip?: (profile: SoundProfile) => void;
  onPreviewChange?: (model: SoundProfile['model'], finish: SoundProfile['finish']) => void;
  onClose?: () => void;
}

// Summarize the measurement in the units used by the Rust reference and showroom comparison bars.
function Readout({ profile }: { profile: SoundProfile }) {
  // A patch-only upload carries no recording, so never present the placeholder as a measurement.
  const { measurements: m, matchedRig: rig, configHash } = profile;
  // Display levels at the same precision in single and grouped readings.
  const db = (value: number) => value.toFixed(1);
  return (
    <>
      <div className="showroom-price">
        <strong>{profile.name}</strong>
        <code title={configHash}>{configHash.slice(0, 19)}…</code>
      </div>
      {!m.durationSecs ? (
        <p>Imported sound · no audio measurements</p>
      ) : (
        <>
          <dl className="profile-metrics">
            <div>
              <dt>Centroid</dt>
              <dd>{Math.round(m.centroidHz)} Hz</dd>
            </div>
            <div>
              <dt>T60 sustain</dt>
              <dd>{m.decayT60Secs ? m.decayT60Secs.toFixed(2) + ' s' : 'No measurable decay'}</dd>
            </div>
            <div>
              <dt>Attack</dt>
              <dd>{m.attackMs.toFixed(2)} ms</dd>
            </div>
            <div>
              <dt>Peak / RMS</dt>
              <dd>
                {db(m.peakDbfs)} / {db(m.rmsDbfs)} dBFS
              </dd>
            </div>
            <div>
              <dt>Low / Mid / High</dt>
              <dd>{[m.lowDb, m.midDb, m.highDb].map(db).join(' / ')} dB</dd>
            </div>
            <div>
              <dt>Fundamental</dt>
              <dd>
                {m.fundamentalHz
                  ? m.nearestNote +
                    ' · ' +
                    m.fundamentalHz.toFixed(1) +
                    ' Hz · ' +
                    (m.centsOff > 0 ? '+' : '') +
                    m.centsOff.toFixed(1) +
                    ' cents'
                  : 'No stable pitch'}
              </dd>
            </div>
          </dl>
          <div className="showroom-stats" role="group" aria-label="Measured tone">
            {Object.entries(profile.stats).map(([key, value]) => (
              <div key={key}>
                <span>{key[0]!.toUpperCase() + key.slice(1)}</span>
                <span className="showroom-bar" aria-hidden="true">
                  <i style={{ transform: 'scaleX(' + value / 100 + ')' }} />
                </span>
                <strong>{value}</strong>
              </div>
            ))}
          </div>
          <section className="profile-rig" aria-label="Matched Studio Rig">
            <h3>Matched Studio Rig</h3>
            <p>{rig.rationale}</p>
            <dl>
              <div>
                <dt>Pickup</dt>
                <dd>{kindOf(PICKUPS, rig.pickup).name}</dd>
              </div>
              <div>
                <dt>Head</dt>
                <dd>
                  {kindOf(AMPS, rig.amp).name} · {kindOf(AMP_MODS, rig.ampMod).name}
                </dd>
              </div>
              <div>
                <dt>Cab / mic</dt>
                <dd>
                  {kindOf(CABS, rig.cab).name} · {kindOf(MICS, rig.mic).name}
                </dd>
              </div>
              <div>
                <dt>Drive / comp</dt>
                <dd>
                  {kindOf(DIRTS, rig.dirt).name} · {kindOf(COMPS, rig.comp).name}
                </dd>
              </div>
              <div>
                <dt>Echo / space</dt>
                <dd>
                  {kindOf(ECHOES, rig.echoKind).name} · {kindOf(SPACES, rig.spaceKind).name}
                </dd>
              </div>
            </dl>
          </section>
        </>
      )}
    </>
  );
}

// Format camelCase identifiers into readable Title Case labels for Profile Studio selectors.
const titleLabel = (raw: string) =>
  raw
    .replace(/([a-z])([A-Z])/g, '$1 $2')
    .replace(/([a-z])([0-9])/g, '$1 $2')
    .replace(/^./, (ch) => ch.toUpperCase());

// Keep takes local and let the host decide which track to equip after a successful save.
export function ProfileStudio({ basePatch, onSave, onEquip, onPreviewChange, onClose }: ProfileStudioProps) {
  // Preserve exact imported engine settings until a new take is explicitly measured.
  const [library, setLibrary] = useState(loadSavedProfiles);
  const [imported, setImported] = useState<SoundProfile>();
  const [take, setTake] = useState<SoundMeasurement>();
  const [matched, setMatched] = useState(true);
  const [name, setName] = useState('My tone'),
    [maker, setMaker] = useState(''),
    [era, setEra] = useState('');
  const [family, setFamily] = useState<SoundProfile['family']>('guitar');
  const [model, setModel] = useState<SoundProfile['model']>('singleCut');
  const [url, setUrl] = useState(''),
    [sourceLabel, setSourceLabel] = useState('');
  // Aborting a superseded task also prevents a slow file read from replacing the current take.
  const task = useRef<AbortController | null>(null);
  const audio = useRef<HTMLInputElement>(null),
    upload = useRef<HTMLInputElement>(null);
  const [busy, setBusy] = useState(''),
    [error, setError] = useState(''),
    [notice, setNotice] = useState('');
  useEffect(() => () => task.current?.abort(), []);

  // Update the hash immediately as the user adjusts the patch, keeping optional URLs out of the audio hash.
  const patch = take
    ? measurementToPatch(take, { basePatch, family, name, matchedRig: matched })
    : imported && { ...imported.patch, name: name.trim() === imported.name ? imported.patch.name : name.trim() };
  const measurements = take ?? imported?.measurements;
  const activeFinish = imported?.finish ?? (GUITARS.find((guitar) => guitar.id === model) ?? GUITARS[0]!).finishes[0];
  useEffect(() => {
    // Keep the 3D stage synchronized with the model selected in Profile Studio.
    onPreviewChange?.(model, activeFinish);
  }, [model, activeFinish, onPreviewChange]);
  const profile =
    patch && measurements
      ? buildDerivation(patch, measurements, {
          name: name.trim(),
          maker,
          era,
          family,
          model,
          finish: activeFinish,
        })
      : undefined;

  // Load one entry from an uploaded bank without changing the track or persisting the rest.
  function choose(entry: SoundProfile): void {
    setImported(entry);
    setTake(undefined);
    setName(entry.name);
    setMaker(entry.maker);
    setEra(entry.era);
    setFamily(entry.family);
    setModel(entry.model);
    setUrl(entry.source?.url ?? '');
    setSourceLabel(entry.source?.label ?? '');
    setError('');
    setNotice('');
  }

  // Return control immediately even if the browser has not yet answered a microphone permission request.
  function cancel(): void {
    task.current?.abort();
    task.current = null;
    setBusy('');
    setNotice('Cancelled.');
  }

  // Share progress, permission errors and cancellation across both file pickers and the live recorder.
  async function read(kind: 'audio' | 'profile' | 'mic', file?: File): Promise<void> {
    if (kind !== 'mic' && !file) return;
    // A per-request controller also guards against stale promises after unmount.
    const controller = new AbortController();
    task.current?.abort();
    task.current = controller;
    setBusy(kind === 'mic' ? 'Recording a 3-second sample…' : 'Reading file…');
    setNotice('');
    setError('');
    try {
      if (kind === 'profile') {
        if (file!.size > PROFILE_BYTES) throw new Error('Profiles must fit in 512 KB.');
        // Offer all decoded sounds before the user decides which one to keep.
        const entries = parseUploadedProfile(await file!.text());
        if (controller.signal.aborted) return;
        if (!entries.length) throw new Error('No sounds found in that file.');
        setLibrary([...entries, ...loadSavedProfiles()]);
        choose(entries[0]!);
        setNotice(entries.length + ' loaded. Save to keep the selected sound.');
      } else {
        // Keep the previous valid take on decode failure, permission denial or silence.
        const m = kind === 'mic' ? await recordMicSample(3000, controller.signal) : await measureAudioFile(file!);
        if (controller.signal.aborted) return;
        if (!m.durationSecs || m.peakDbfs <= -180) throw new Error('No audio detected. Play a note and try again.');
        setTake(m);
        setImported(undefined);
        setNotice('Measured ' + m.durationSecs.toFixed(2) + ' seconds locally.');
      }
    } catch (reason) {
      if (!controller.signal.aborted)
        setError(
          reason instanceof Error && reason.name === 'NotAllowedError'
            ? 'Microphone permission denied. Allow access or choose a file.'
            : reason instanceof Error
              ? reason.message
              : 'Could not read this sound.',
        );
    } finally {
      if (task.current === controller) {
        task.current = null;
        setBusy('');
      }
    }
  }

  // Apply the same validation to download, clipboard and storage before changing any external state.
  async function publish(action: 'save' | 'copy' | 'download'): Promise<void> {
    if (!profile) return;
    setNotice('');
    setError('');
    try {
      if (!profile.name) throw new Error('Give the sound a name.');
      if (sourceLabel && !url.trim()) throw new Error('Add a URL for the source label.');
      // Resolve attribution at the boundary so partially typed URLs are harmless.
      const result = url.trim()
        ? { ...profile, source: { label: sourceLabel.trim() || url.trim().slice(0, 160), url: url.trim() } }
        : profile;
      const json = serializeProfile(result);
      if (action === 'download') download(fileName(result.name, 'rhprofile.json'), json, 'application/json');
      else if (action === 'copy') {
        if (!navigator.clipboard) throw new Error('Clipboard unavailable. Download the profile instead.');
        await navigator.clipboard.writeText(json);
        setNotice('Derivation copied.');
      } else {
        // Merge against the latest persisted list to retain changes made in another drawer.
        const saved = [result, ...loadSavedProfiles().filter((p) => p.id !== result.id)];
        if (!saveProfiles(saved)) throw new Error('Could not save locally. Download the profile to keep it.');
        setLibrary((items) => [result, ...items.filter((p) => p.id !== result.id)]);
        if (imported) setImported(result);
        setNotice('Saved in this browser.');
        onSave?.(result);
        onEquip?.(result);
      }
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : 'Could not export this sound.');
    }
  }

  return (
    <section className="showroom-panel profile-studio" aria-label="Sound profiler">
      <div className="showroom-details scrolls" style={{ display: 'grid', alignContent: 'start', gap: 12 }}>
        <header>
          {onClose && (
            <Button
              onClick={() => {
                cancel();
                onClose();
              }}
            >
              Close
            </Button>
          )}
          <h1>Profile Studio</h1>
          <p>Play one note and let it ring. Only the measurements and sound settings are saved.</p>
        </header>
        <input
          hidden
          type="file"
          ref={audio}
          accept=".wav,.mp3,.flac,.m4a,.ogg"
          aria-label="Audio file"
          onChange={(e) => {
            void read('audio', e.target.files?.[0]);
            e.target.value = '';
          }}
        />
        <input
          hidden
          type="file"
          ref={upload}
          accept=".json"
          aria-label="Profile file"
          onChange={(e) => {
            void read('profile', e.target.files?.[0]);
            e.target.value = '';
          }}
        />
        <div className="profile-inputs">
          <Button variant="second" disabled={!!busy} onClick={() => audio.current?.click()}>
            Choose audio
          </Button>
          {busy ? (
            <Button onClick={cancel}>Cancel</Button>
          ) : (
            <Button onClick={() => void read('mic')}>Record mic · 3 s</Button>
          )}
          <Button disabled={!!busy} onClick={() => upload.current?.click()}>
            Upload Profile (.json)
          </Button>
        </div>
        {!!library.length && (
          <label className="field">
            Saved and uploaded sounds
            <select
              disabled={!!busy}
              value={imported ? library.indexOf(imported) : -1}
              onChange={(e) => choose(library[Number(e.target.value)]!)}
            >
              <option value={-1} disabled>
                Choose a sound
              </option>
              {library.map((p, i) => (
                <option key={i} value={i}>
                  {p.name}
                </option>
              ))}
            </select>
          </label>
        )}
        <Field label="Name" maxLength={80} value={name} onChange={(e) => setName(e.target.value)} />
        <Field label="Maker" maxLength={100} value={maker} onChange={(e) => setMaker(e.target.value)} />
        <Field label="Era" maxLength={80} value={era} onChange={(e) => setEra(e.target.value)} />
        <label className="field">
          Family
          <select value={family} onChange={(e) => setFamily(e.target.value as SoundProfile['family'])}>
            {PROFILE_FAMILIES.map((value) => (
              <option key={value} value={value}>
                {titleLabel(value)}
              </option>
            ))}
          </select>
        </label>
        <label className="field">
          3D Model
          <select value={model} onChange={(e) => setModel(e.target.value as SoundProfile['model'])}>
            {SHOWCASE_MODELS.map((value) => (
              <option key={value} value={value}>
                {titleLabel(value)}
              </option>
            ))}
          </select>
        </label>
        <details>
          <summary>Source (optional)</summary>
          <Field label="Source URL" type="url" maxLength={2048} value={url} onChange={(e) => setUrl(e.target.value)} />
          <Field
            label="Source label"
            maxLength={160}
            value={sourceLabel}
            onChange={(e) => setSourceLabel(e.target.value)}
          />
        </details>
        {take && (
          <Button variant="switch" on={matched} onClick={() => setMatched(!matched)}>
            Use matched rig
          </Button>
        )}
        {profile && <Readout profile={profile} />}
        <Button disabled={!profile || !!busy} onClick={() => void publish('download')}>
          Download .rhprofile.json
        </Button>
        <Button disabled={!profile || !!busy} onClick={() => void publish('copy')}>
          Copy Derivation JSON
        </Button>
      </div>
      <footer className="showroom-actions">
        <div role="status">{busy || notice}</div>
        {error && (
          <div role="alert">
            {error} <Button onClick={() => setError('')}>Dismiss</Button>
          </div>
        )}
        <Button
          variant="answer"
          style={{ gridColumn: '1 / -1' }}
          disabled={!profile || !!busy}
          onClick={() => void publish('save')}
        >
          Save &amp; Equip
        </Button>
      </footer>
    </section>
  );
}
