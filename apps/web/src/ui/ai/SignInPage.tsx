/**
 * Seamless zero-terminal subscription sign-in UI (Antigravity, Claude, ChatGPT) via the
 * origin-bound PKCE/SAS localhost bridge (`roadie-signin/v1` + AG-UI SSE), plus a
 * zero-install Copy Prompt / Paste Reply fallback for phones and tablets.
 */
import { useCallback, useEffect, useRef, useState } from 'react';
import {
  BridgeAway,
  clearConfirmedBridgeUrl,
  confirmBridgeUrl,
  DEFAULT_BRIDGE_URL,
  isLoopbackBridgeUrl,
  requestedBridgeUrl,
  resolveBridgeUrl,
  SignInBridge,
  validateApprovalUrl,
  validateExternalUrl,
  type KeyProviderId,
  type KeyVaultProvider,
  type PairStartResult,
  type SignInFlow,
  type SubscriptionAccount,
  type SubscriptionProviderId,
} from '../../core/ai/signin';
import { BrowserVault, MIN_PASSPHRASE_LENGTH } from '../../core/ai/vault';
import { useAi, useStudio, useView } from '../../core/react';
import { Button, Lamp, Switch } from '../controls';
import { askPage, ideaCount, wishDraft } from './state';

const PROVIDER_NAMES: Record<SubscriptionProviderId, string> = {
  antigravity: 'Antigravity',
  claude: 'Claude',
  chatgpt: 'ChatGPT',
};

const VAULT_PROVIDERS: { id: KeyProviderId; label: string; placeholder: string }[] = [
  { id: 'claude', label: 'Claude (Anthropic)', placeholder: 'sk-ant-…' },
  { id: 'openAi', label: 'OpenAI', placeholder: 'sk-…' },
];

/** Pure trust-boundary presentation & consent policy used by `SignInPage`. */
export interface BridgeUiPolicy {
  readonly bridgeUrl: string;
  readonly isLocal: boolean;
  readonly pendingBridge: string | null;
  readonly pendingIsLocal: boolean;
  readonly heading: string;
  readonly pairLabel: string;
  readonly canUploadKey: boolean;
  readonly showResetToLocal: boolean;
}

/** Derive consistent headings, labels, and remote key-upload gating from the active bridge URL. */
export function bridgeUiPolicy(
  bridgeUrl: string,
  pendingBridge: string | null,
  allowRemoteKeyUpload: boolean,
): BridgeUiPolicy {
  const isLocal = isLoopbackBridgeUrl(bridgeUrl);
  const pending = pendingBridge && pendingBridge !== bridgeUrl ? pendingBridge : null;
  return {
    bridgeUrl,
    isLocal,
    pendingBridge: pending,
    pendingIsLocal: pending ? isLoopbackBridgeUrl(pending) : false,
    heading: isLocal ? "This computer's sign-in bridge" : 'Remote sign-in bridge',
    pairLabel: isLocal ? 'Pair with this computer' : 'Pair with remote bridge',
    canUploadKey: isLocal || allowRemoteKeyUpload,
    showResetToLocal: bridgeUrl !== DEFAULT_BRIDGE_URL,
  };
}

/** Subscription sign-in, bridge pairing, and zero-install chat-app fallback page. */
export function SignInPage() {
  const studio = useStudio();
  const { designer } = useAi();
  const currentPatch = useView((v) => v.project.tracks.find((t) => t.id === v.armed)?.patch ?? null);
  const bridgeRef = useRef<SignInBridge | null>(null);
  const pollRef = useRef<ReturnType<typeof setInterval> | null>(null);
  const refreshSeqRef = useRef(0);

  const [bridgeUrl, setBridgeUrl] = useState<string>(() => resolveBridgeUrl());
  const [pendingBridge, setPendingBridge] = useState<string | null>(() => {
    const requested = requestedBridgeUrl();
    const active = resolveBridgeUrl();
    return requested && requested !== active ? requested : null;
  });
  const [allowRemoteKeyUpload, setAllowRemoteKeyUpload] = useState(false);
  const [bridgeUp, setBridgeUp] = useState<'checking' | 'online' | 'offline'>('checking');
  const [paired, setPaired] = useState(false);
  const [pairing, setPairing] = useState<{ pair: PairStartResult; verifier: string } | null>(null);
  const [accounts, setAccounts] = useState<SubscriptionAccount[]>([]);
  const [flows, setFlows] = useState<SignInFlow[]>([]);
  const [keyStore, setKeyStore] = useState('OS Keychain');
  const [keyStatus, setKeyStatus] = useState<KeyVaultProvider[]>([]);
  const [keyDrafts, setKeyDrafts] = useState<Partial<Record<KeyProviderId, string>>>({});
  const [keyBusy, setKeyBusy] = useState<KeyProviderId | null>(null);
  const vaultRef = useRef<BrowserVault | null>(null);
  if (!vaultRef.current) vaultRef.current = new BrowserVault();
  const [vaultSaved, setVaultSaved] = useState(() => vaultRef.current?.hasSaved ?? false);
  const [vaultUnlocked, setVaultUnlocked] = useState(() => vaultRef.current?.unlocked ?? false);
  const [vaultKeys, setVaultKeys] = useState<KeyProviderId[]>(() => vaultRef.current?.storedProviders() ?? []);
  const [vaultPassphrase, setVaultPassphrase] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const [promptCopied, setPromptCopied] = useState(false);
  const [pasted, setPasted] = useState('');

  const policy = bridgeUiPolicy(bridgeUrl, pendingBridge, allowRemoteKeyUpload);
  const isLocalBridge = policy.isLocal;

  const clearPoll = () => {
    if (pollRef.current) {
      clearInterval(pollRef.current);
      pollRef.current = null;
    }
  };

  const refresh = useCallback(async () => {
    const bridge = bridgeRef.current;
    if (!bridge) return;
    const seq = ++refreshSeqRef.current;
    const wasPaired = bridge.paired;
    let isUp = false;
    try {
      await bridge.hello();
      if (refreshSeqRef.current !== seq) return;
      isUp = true;
      setBridgeUp('online');
      setPaired(bridge.paired);
      if (bridge.paired) {
        const [res, keys] = await Promise.all([bridge.accounts(), bridge.keys().catch(() => null)]);
        if (refreshSeqRef.current !== seq) return;
        setAccounts(res.providers);
        setFlows(res.flows);
        if (keys) {
          setKeyStore(keys.store);
          setKeyStatus(keys.providers);
        }
        setPaired(true);
      }
    } catch (err) {
      if (refreshSeqRef.current !== seq) return;
      setPaired(false);
      // What to do about it stands under "Not running".
      const isAway = err instanceof BridgeAway;
      if (!isUp || isAway) setBridgeUp('offline');
      if (wasPaired && !isAway) setError(err instanceof Error ? err.message : 'Bridge check failed.');
    }
  }, []);

  const connectBridge = useCallback(
    (targetUrl?: string) => {
      clearPoll();
      setPairing(null);
      setPaired(false);
      setAccounts([]);
      setFlows([]);
      setKeyStatus([]);
      setAllowRemoteKeyUpload(false);
      setError(null);
      setNote(null);
      setBridgeUp('checking');
      try {
        const bridge = new SignInBridge(targetUrl ? { baseUrl: targetUrl } : {});
        bridgeRef.current = bridge;
        setBridgeUrl(bridge.baseUrl);
        void refresh();
      } catch (err) {
        setBridgeUp('offline');
        setError(err instanceof Error ? err.message : 'Invalid bridge address.');
      }
    },
    [refresh],
  );

  useEffect(() => {
    connectBridge();
    return () => clearPoll();
  }, [connectBridge]);

  /** Activate a `?bridge=` address only after the player explicitly reviews and confirms it. */
  const approveRequestedBridge = () => {
    if (!pendingBridge) return;
    const confirmed = confirmBridgeUrl(pendingBridge);
    setPendingBridge(null);
    if (!confirmed) {
      setError('Invalid bridge address.');
      return;
    }
    connectBridge(confirmed);
  };

  /** Return to the default loopback bridge on this computer. */
  const useLocalDefaultBridge = () => {
    clearConfirmedBridgeUrl();
    setPendingBridge(null);
    connectBridge(DEFAULT_BRIDGE_URL);
  };

  const startPairing = async () => {
    const bridge = bridgeRef.current;
    if (!bridge) return;
    setError(null);
    clearPoll();
    try {
      const started = await bridge.startPair('Roadie Web');
      const safeApprovalUrl = validateApprovalUrl(started.pair.approvalUrl, bridge.baseUrl);
      if (!safeApprovalUrl) throw new Error('Bridge returned an unexpected approval URL.');
      const validated = { ...started, pair: { ...started.pair, approvalUrl: safeApprovalUrl } };
      setPairing(validated);
      window.open(safeApprovalUrl, '_blank', 'noopener,noreferrer');
      pollRef.current = setInterval(async () => {
        try {
          const outcome = await bridge.pollPairFinish(validated.pair.pairId, validated.verifier);
          if (outcome.status === 'approved') {
            clearPoll();
            setPairing(null);
            setPaired(true);
            void refresh();
          } else if (outcome.status === 'denied') {
            clearPoll();
            setPairing(null);
            setError(outcome.error);
          }
        } catch (err) {
          clearPoll();
          setPairing(null);
          setError(err instanceof Error ? err.message : 'Pairing expired.');
        }
      }, 1500);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Could not start pairing.');
    }
  };

  const disconnect = async () => {
    clearPoll();
    await bridgeRef.current?.revoke();
    setPaired(false);
    setAccounts([]);
    setFlows([]);
    setKeyStatus([]);
    setAllowRemoteKeyUpload(false);
    studio.ai.designer?.clearSubscription();
    studio.ai.designer?.clearKeychainApi();
  };

  /** Send a pasted key to the paired bridge (requiring explicit consent for remote bridges) and wipe input state. */
  const saveKeychainKey = async (provider: KeyProviderId) => {
    const raw = keyDrafts[provider]?.trim() ?? '';
    const bridge = bridgeRef.current;
    if (!raw || !bridge) return;
    if (!bridge.isLoopback && !allowRemoteKeyUpload) {
      setError(`Confirm that you want to send API keys to remote bridge ${bridge.baseUrl} first.`);
      return;
    }
    setError(null);
    setNote(null);
    setKeyBusy(provider);
    setKeyDrafts((prev) => ({ ...prev, [provider]: '' }));
    try {
      const result = await bridge.saveKey(provider, raw, true, { allowRemoteKeyUpload });
      if (result.error) setError(result.error);
      else if (result.say) setNote(result.say);
      await refresh();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Could not save key to Keychain.');
    } finally {
      setKeyBusy(null);
    }
  };

  /** Verify an existing OS Keychain key without revealing it. */
  const testKeychainKey = async (provider: KeyProviderId) => {
    if (!bridgeRef.current) return;
    setError(null);
    setNote(null);
    setKeyBusy(provider);
    try {
      const result = await bridgeRef.current.testKey(provider);
      if (result.ok) setNote(result.say ?? 'Key verified.');
      else setError(result.say ?? result.error ?? 'Key check failed.');
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Could not test key.');
    } finally {
      setKeyBusy(null);
    }
  };

  /** Delete a stored key from the OS Keychain. */
  const forgetKeychainKey = async (provider: KeyProviderId) => {
    if (!bridgeRef.current) return;
    setError(null);
    setNote(null);
    setKeyBusy(provider);
    try {
      await bridgeRef.current.forgetKey(provider);
      if (designer?.keychainApi?.provider === provider) studio.ai.designer?.clearKeychainApi();
      setNote(`Removed ${provider === 'openAi' ? 'OpenAI' : 'Claude'} key from ${keyStore}.`);
      await refresh();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Could not remove key.');
    } finally {
      setKeyBusy(null);
    }
  };

  /** Route Sound design requests through the paired bridge using the OS Keychain key. */
  const useKeychainProvider = (provider: KeyProviderId) => {
    studio.ai.designer?.useKeychainApi(provider);
    askPage.set('ask');
  };

  /** Encrypt drafted keys into the browser vault and clear all plaintext input fields. */
  const saveBrowserVault = async () => {
    const vault = vaultRef.current;
    if (!vault) return;
    setError(null);
    setNote(null);
    const updates: Partial<Record<KeyProviderId, string>> = {};
    if (keyDrafts.claude?.trim()) updates.claude = keyDrafts.claude.trim();
    if (keyDrafts.openAi?.trim()) updates.openAi = keyDrafts.openAi.trim();
    setKeyDrafts({});
    try {
      const providers = await vault.save(updates, vaultPassphrase);
      setVaultPassphrase('');
      setVaultSaved(true);
      setVaultUnlocked(true);
      setVaultKeys(providers);
      setNote('Encrypted API keys saved in this browser.');
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Could not encrypt browser vault.');
    }
  };

  /** Decrypt the saved browser vault into memory for the current tab only. */
  const unlockBrowserVault = async () => {
    const vault = vaultRef.current;
    if (!vault) return;
    setError(null);
    setNote(null);
    try {
      const providers = await vault.unlock(vaultPassphrase);
      setVaultPassphrase('');
      setVaultUnlocked(true);
      setVaultKeys(providers);
      setNote('Vault unlocked for this tab.');
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Could not unlock vault.');
    }
  };

  /** Load an unlocked vault key into Designer memory only (never written as plaintext). */
  const useVaultProvider = (provider: KeyProviderId) => {
    const key = vaultRef.current?.get(provider);
    if (!key || !studio.ai.designer) return;
    studio.ai.designer.choose(provider);
    studio.ai.designer.setKey(key, false);
    askPage.set('ask');
  };

  /** Clear decrypted keys from memory while keeping the encrypted vault intact. */
  const lockBrowserVault = () => {
    vaultRef.current?.lock();
    setVaultUnlocked(false);
    setVaultKeys([]);
    setNote('Vault locked.');
  };

  /** Delete the encrypted browser vault envelope and forget in-memory keys. */
  const forgetBrowserVault = () => {
    vaultRef.current?.forget();
    setVaultSaved(false);
    setVaultUnlocked(false);
    setVaultKeys([]);
    setVaultPassphrase('');
    setNote('Encrypted browser vault deleted.');
  };

  const startSignIn = async (provider: SubscriptionProviderId) => {
    setError(null);
    setNote(null);
    try {
      const flow = await bridgeRef.current?.startSignIn(provider, false);
      if (flow) setFlows((prev) => [...prev.filter((f) => f.provider !== provider), flow]);
      clearPoll();
      pollRef.current = setInterval(() => {
        void refresh();
      }, 1500);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Could not start sign-in.');
    }
  };

  const cancelSignIn = async (provider: SubscriptionProviderId) => {
    clearPoll();
    const flow = await bridgeRef.current?.cancelSignIn(provider);
    if (flow) setFlows((prev) => [...prev.filter((f) => f.provider !== provider), flow]);
  };

  const signOut = async (provider: SubscriptionProviderId) => {
    const res = await bridgeRef.current?.signOut(provider);
    if (res) setNote(res.message);
    void refresh();
  };

  const useProvider = (account: SubscriptionAccount) => {
    studio.ai.designer?.useSubscription(account.provider, account.defaultModel);
    askPage.set('ask');
  };

  const copyPrompt = async () => {
    if (!currentPatch || !studio.ai.designer) return;
    const wish = wishDraft.get().trim() || 'A warm expressive studio tone';
    const text = await studio.ai.designer.buildCopyPrompt(wish, currentPatch, Number(ideaCount.get()));
    await navigator.clipboard.writeText(text);
    setPromptCopied(true);
    setTimeout(() => setPromptCopied(false), 2500);
  };

  const importReply = async () => {
    if (!pasted.trim() || !studio.ai.designer) return;
    setError(null);
    const wish = wishDraft.get().trim() || 'Imported from chat app';
    const reply = await studio.ai.designer.importReply(wish, pasted);
    if (reply) {
      setPasted('');
      const idx = studio.ai.designer.state.turns.length - 1;
      studio.ai.preview(idx, 0);
      askPage.set('ask');
    } else {
      setError(studio.ai.designer.state.problem?.say ?? 'Could not read that reply as a sound.');
    }
  };

  return (
    <div className="ask-page scrolls signin-page">
      <p className="hint">
        Use your Antigravity, Claude, or ChatGPT subscription without an API key or terminal.
      </p>

      {error && (
        <p className="ask-trouble" role="alert">
          {error}
        </p>
      )}
      {note && <p className="hint">{note}</p>}

      <section className="signin-section" aria-label={isLocalBridge ? 'Local subscription bridge' : 'Remote subscription bridge'}>
        <div className="signin-row-head">
          <h3>{policy.heading}</h3>
          <span className="signin-badge">
            <Lamp on={bridgeUp === 'online' && paired} />
            {bridgeUp === 'checking'
              ? 'Checking'
              : bridgeUp === 'offline'
                ? 'Not running'
                : paired
                  ? 'Paired'
                  : 'Ready'}
          </span>
        </div>

        <p className="hint">
          {isLocalBridge ? (
            <>
              Bridge address: <code>{bridgeUrl}</code> (this computer).
            </>
          ) : (
            <>
              Remote bridge address: <code>{bridgeUrl}</code> — <strong>not this computer</strong>. Prompts and
              sign-in requests go to this server.
            </>
          )}
        </p>

        {policy.pendingBridge && (
          <div className="signin-sas-card" role="region" aria-label="Confirm bridge address from link">
            <span className="signin-kicker">
              {policy.pendingIsLocal
                ? 'Local bridge port requested by link'
                : 'Remote bridge requested by link'}
            </span>
            <p className="hint">
              This link asked to use <code>{policy.pendingBridge}</code>.
              {policy.pendingIsLocal
                ? ' Confirm to switch to that local port on this computer.'
                : ' That server is not this computer. Only continue if you control and trust it.'}
            </p>
            <div className="ask-row">
              <Button variant="answer" onClick={approveRequestedBridge}>
                Use {policy.pendingBridge}
              </Button>
              <Button onClick={() => setPendingBridge(null)}>Ignore</Button>
            </div>
          </div>
        )}

        {bridgeUp === 'offline' && (
          <p className="hint">
            {isLocalBridge ? (
              <>
                Turn on <strong>Allow browser sign-in bridge</strong> in Roadie Desktop (Sign in), or run{' '}
                <code>roadie --signin-bridge</code>, then tap Check again.
              </>
            ) : (
              <>
                Could not reach <code>{bridgeUrl}</code>. Check that the server is running or switch back to the local
                default (<code>{DEFAULT_BRIDGE_URL}</code>).
              </>
            )}
          </p>
        )}

        {pairing && (
          <div className="signin-sas-card" role="status">
            <span className="signin-kicker">Confirm matching code in approval tab</span>
            <strong className="signin-sas">{pairing.pair.sasCode}</strong>
            <div className="ask-row">
              <Button
                variant="answer"
                onClick={() => {
                  const safeUrl = validateApprovalUrl(pairing.pair.approvalUrl, bridgeUrl);
                  if (safeUrl) window.open(safeUrl, '_blank', 'noopener,noreferrer');
                }}
              >
                Open approval card
              </Button>
              <Button
                onClick={() => {
                  clearPoll();
                  setPairing(null);
                }}
              >
                Cancel
              </Button>
            </div>
          </div>
        )}

        <div className="ask-row">
          {bridgeUp === 'online' && !paired && !pairing && (
            <Button variant="answer" onClick={() => void startPairing()}>
              {policy.pairLabel}
            </Button>
          )}
          {paired && (
            <>
              <Button onClick={() => void refresh()}>Refresh accounts</Button>
              <Button onClick={() => void disconnect()}>Disconnect</Button>
            </>
          )}
          {bridgeUp !== 'online' && (
            <Button onClick={() => void refresh()}>Check again</Button>
          )}
          {policy.showResetToLocal && (
            <Button onClick={useLocalDefaultBridge}>Use local default</Button>
          )}
        </div>
      </section>

      {paired && (
        <section className="signin-section" aria-label="Subscription accounts">
          <h3>Your subscriptions</h3>
          <div className="signin-cards">
            {accounts.map((acct) => {
              const flow = flows.find((f) => f.provider === acct.provider)?.state;
              const active = designer?.subscription?.provider === acct.provider;
              const safeFlowUrl =
                flow?.kind === 'waiting' && flow.url
                  ? validateExternalUrl(flow.url, { allowLoopbackHttp: true })
                  : null;
              const safeInstallUrl = acct.installUrl ? validateExternalUrl(acct.installUrl) : null;
              return (
                <article key={acct.provider} className="signin-card">
                  <div className="signin-row-head">
                    <span className="signin-provider">
                      <Lamp on={acct.signedIn} />
                      <strong>{PROVIDER_NAMES[acct.provider]}</strong>
                    </span>
                    <span className="hint">{active ? 'In use' : acct.signedIn ? 'Signed in' : acct.installed ? 'Ready' : 'Not installed'}</span>
                  </div>
                  <p className="hint">{acct.detail ?? acct.loginHint}</p>

                  {flow?.kind === 'waiting' && (
                    <div className="signin-waiting">
                      <p className="hint">{flow.note}</p>
                      {flow.deviceCode && (
                        <div className="signin-code-row">
                          <code className="signin-code">{flow.deviceCode}</code>
                          <Button onClick={() => void navigator.clipboard.writeText(flow.deviceCode!)}>
                            Copy code
                          </Button>
                        </div>
                      )}
                      <div className="ask-row">
                        {safeFlowUrl && (
                          <Button
                            variant="answer"
                            onClick={() => window.open(safeFlowUrl, '_blank', 'noopener,noreferrer')}
                          >
                            Open sign-in link
                          </Button>
                        )}
                        <Button onClick={() => void cancelSignIn(acct.provider)}>Cancel</Button>
                      </div>
                    </div>
                  )}

                  {flow?.kind !== 'waiting' && (
                    <div className="ask-row">
                      {!acct.installed && safeInstallUrl && (
                        <Button onClick={() => window.open(safeInstallUrl, '_blank', 'noopener,noreferrer')}>
                          Install
                        </Button>
                      )}
                      {acct.installed && !acct.signedIn && (
                        <Button variant="answer" onClick={() => void startSignIn(acct.provider)}>
                          Sign in
                        </Button>
                      )}
                      {acct.signedIn && (
                        <>
                          {!active && (
                            <Button variant="answer" onClick={() => useProvider(acct)}>
                              Use for Sound design
                            </Button>
                          )}
                          {active && (
                            <Button variant="answer" onClick={() => askPage.set('ask')}>
                              Open Sound design
                            </Button>
                          )}
                          <Button onClick={() => void signOut(acct.provider)}>Sign out</Button>
                        </>
                      )}
                    </div>
                  )}
                </article>
              );
            })}
          </div>
        </section>
      )}

      <section className="signin-section" aria-label="API Key Vault">
        <div className="signin-row-head">
          <h3>API Key Vault (Claude &amp; OpenAI)</h3>
          <span className="signin-badge">
            <Lamp on={paired ? keyStatus.some((k) => k.stored) : vaultUnlocked} />
            {paired
              ? isLocalBridge
                ? keyStore
                : 'Remote bridge'
              : vaultUnlocked
                ? 'Unlocked'
                : vaultSaved
                  ? 'Encrypted'
                  : 'Standalone'}
          </span>
        </div>

        {paired ? (
          <>
            {isLocalBridge ? (
              <p className="hint">
                Keys go straight into <strong>{keyStore}</strong> on this computer (<code>{bridgeUrl}</code>). Raw
                keys are never sent back to this page.
              </p>
            ) : (
              <>
                <p className="ask-trouble" role="alert">
                  Paired with remote bridge <code>{bridgeUrl}</code>, not this computer (bridge reports store:{' '}
                  <strong>{keyStore}</strong>). Any key saved here is sent to that remote server.
                </p>
                <Switch
                  label={`Allow sending API keys to ${bridgeUrl}`}
                  detail="Off by default. Leave off unless you control this remote bridge; otherwise use your local desktop bridge or the standalone encrypted browser vault."
                  on={allowRemoteKeyUpload}
                  onChange={setAllowRemoteKeyUpload}
                />
              </>
            )}
            <div className="signin-cards">
              {VAULT_PROVIDERS.map(({ id, label, placeholder }) => {
                const stored = keyStatus.find((k) => k.id === id)?.stored ?? false;
                const active = designer?.keychainApi?.provider === id;
                const draft = keyDrafts[id] ?? '';
                const busy = keyBusy === id;
                const canUploadKey = policy.canUploadKey;
                return (
                  <article key={id} className="signin-card">
                    <div className="signin-row-head">
                      <span className="signin-provider">
                        <Lamp on={stored} />
                        <strong>{label}</strong>
                      </span>
                      <span className="hint">{active ? 'In use' : stored ? 'Saved' : 'Not saved'}</span>
                    </div>
                    <input
                      className="text-field"
                      type="password"
                      autoComplete="off"
                      aria-label={`${label} API key`}
                      placeholder={stored ? 'Paste to replace saved key' : placeholder}
                      value={draft}
                      onChange={(e) => setKeyDrafts((prev) => ({ ...prev, [id]: e.target.value }))}
                    />
                    <div className="ask-row">
                      <Button
                        variant="answer"
                        disabled={!draft.trim() || busy || !canUploadKey}
                        onClick={() => void saveKeychainKey(id)}
                      >
                        Save &amp; test
                      </Button>
                      {stored && (
                        <>
                          <Button disabled={busy} onClick={() => void testKeychainKey(id)}>
                            Test
                          </Button>
                          {!active ? (
                            <Button variant="answer" disabled={busy} onClick={() => useKeychainProvider(id)}>
                              {isLocalBridge ? 'Use via Keychain' : 'Use via remote bridge'}
                            </Button>
                          ) : (
                            <Button variant="answer" onClick={() => askPage.set('ask')}>
                              Open Sound design
                            </Button>
                          )}
                          <Button disabled={busy} onClick={() => void forgetKeychainKey(id)}>
                            Forget
                          </Button>
                        </>
                      )}
                    </div>
                  </article>
                );
              })}
            </div>
          </>
        ) : (
          <>
            <p className="hint">
              Without the desktop bridge, store keys encrypted in this browser using PBKDF2-SHA256 and AES-256-GCM.
              Keys are never saved in plain text and load into memory only while this tab stays open.
            </p>
            <input
              className="text-field"
              type="password"
              autoComplete={vaultSaved ? 'current-password' : 'new-password'}
              aria-label="Vault passphrase"
              placeholder={`Vault passphrase (min ${MIN_PASSPHRASE_LENGTH} chars)`}
              value={vaultPassphrase}
              onChange={(e) => setVaultPassphrase(e.target.value)}
            />
            {(!vaultSaved || vaultUnlocked) && (
              <div className="signin-vault-inputs">
                {VAULT_PROVIDERS.map(({ id, label, placeholder }) => (
                  <label key={id} className="signin-vault-field">
                    <span>
                      {label}
                      {vaultKeys.includes(id) ? ' (stored)' : ''}
                    </span>
                    <input
                      className="text-field"
                      type="password"
                      autoComplete="off"
                      aria-label={`${label} API key`}
                      placeholder={placeholder}
                      value={keyDrafts[id] ?? ''}
                      onChange={(e) => setKeyDrafts((prev) => ({ ...prev, [id]: e.target.value }))}
                    />
                  </label>
                ))}
              </div>
            )}
            <div className="ask-row">
              {vaultSaved && !vaultUnlocked && (
                <Button variant="answer" disabled={!vaultPassphrase} onClick={() => void unlockBrowserVault()}>
                  Unlock vault
                </Button>
              )}
              {(!vaultSaved || vaultUnlocked) && (
                <Button
                  variant="answer"
                  disabled={
                    vaultPassphrase.length < MIN_PASSPHRASE_LENGTH ||
                    (!keyDrafts.claude?.trim() && !keyDrafts.openAi?.trim())
                  }
                  onClick={() => void saveBrowserVault()}
                >
                  Save encrypted vault
                </Button>
              )}
              {vaultUnlocked &&
                vaultKeys.map((id) => (
                  <Button key={id} disabled={!designer} onClick={() => useVaultProvider(id)}>
                    Use {id === 'openAi' ? 'OpenAI' : id === 'claude' ? 'Claude' : id}
                  </Button>
                ))}
              {vaultUnlocked && <Button onClick={lockBrowserVault}>Lock</Button>}
              {vaultSaved && <Button onClick={forgetBrowserVault}>Delete vault</Button>}
            </div>
          </>
        )}
      </section>

      <section className="signin-section" aria-label="Use with your chat app">
        <h3>On a phone or without Desktop?</h3>
        <p className="hint">
          Copy a ready-made prompt into Antigravity, Claude, or ChatGPT, then paste the JSON reply back here. You get up to
          three sounds to choose from.
        </p>
        <div className="ask-row">
          <Button disabled={!currentPatch || !designer} onClick={() => void copyPrompt()}>
            {promptCopied ? 'Prompt copied' : 'Copy sound-design prompt'}
          </Button>
        </div>
        <textarea
          className="text-field signin-paste"
          rows={4}
          aria-label="Paste JSON reply from your chat app"
          placeholder="Paste the JSON reply from Claude, ChatGPT, or Antigravity…"
          value={pasted}
          onChange={(e) => setPasted(e.target.value)}
        />
        <div className="ask-row">
          <Button variant="answer" disabled={!pasted.trim() || !designer} onClick={() => void importReply()}>
            Build the sounds
          </Button>
        </div>
      </section>
    </div>
  );
}
