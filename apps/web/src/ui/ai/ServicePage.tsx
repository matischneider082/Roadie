import { useEffect, useId, useRef, useState } from 'react';
import type { DesignerState, ProviderId } from '../../core/ai';
import { BrowserVault } from '../../core/ai/vault';
import { useStudio } from '../../core/react';
import { Button, Chooser, Icon, Row, Switch, useDraft } from '../controls';
import { isTouchDevice, startTyping } from './focus';
import { capitalized } from './models';
import { PageLink } from './PageLink';
import { askPage, ideaCount } from './state';
import { howToPaste, nameOf, whatIsSent } from './words';

type Test = 'none' | 'running' | { said: string };

/** Who has a subscription to one of these can sign in instead. */
const WITH_SUBSCRIPTION: readonly ProviderId[] = ['claude', 'openAi', 'gemini'];
/** Whose keys the vault of this browser takes, see `VAULT_PROVIDERS`. */
const IN_VAULT: readonly ProviderId[] = ['claude', 'openAi'];

/** One service: its key or address, whether it answers, and which model does. */
export function ServicePage({ designer }: { designer: DesignerState }) {
  const studio = useStudio();
  const { provider, problem } = designer;
  const ai = studio.ai.designer!;
  const [test, setTest] = useState<Test>('none');
  // The answer of a test that is no longer wanted must not show up later.
  const latest = useRef(0);
  useEffect(() => () => void (latest.current = -1), []);

  /** Says whether it answered. */
  const run = async (): Promise<boolean> => {
    const mine = ++latest.current;
    setTest('running');
    const said = await ai.test();
    if (latest.current !== mine) return false;
    // Programs on this computer have no usual model, so take the first one there is.
    if (said && !ai.state.model) {
      const [first] = await ai.models();
      if (latest.current !== mine) return false;
      if (first) ai.setModel(first.id);
    }
    setTest(said ? { said } : 'none');
    return said !== null;
  };
  const forgetTest = () => {
    latest.current++;
    setTest('none');
  };
  const canTry = designer.hasKey || !provider.needsKey;
  const [hasVault] = useState(() => IN_VAULT.includes(provider.id) && new BrowserVault().hasSaved);
  return (
    <>
      <div className="ask-page scrolls">
        <div>
          <p className="hint">{provider.note}</p>
          {!designer.ready && WITH_SUBSCRIPTION.includes(provider.id) && (
            <Button edge="start" onClick={() => askPage.set('signin')}>
              Sign in with your subscription instead
            </Button>
          )}
        </div>
        {!designer.hasKey && hasVault && (
          <div>
            <p>You have saved keys in the vault of this browser. Unlock it to use them.</p>
            <Button edge="start" onClick={() => askPage.set('signin')}>
              Unlock the vault
            </Button>
          </div>
        )}
        {provider.webNote && <p className="hint">{provider.webNote}</p>}
        {provider.editAddress && (
          <Address
            address={designer.address}
            onChange={(address) => {
              ai.setAddress(address);
              forgetTest();
            }}
          />
        )}
        {!provider.local && <KeySection designer={designer} onSet={run} onForget={forgetTest} />}
        {canTry && problem?.kind !== 'badKey' && (
          <div className="ask-row">
            <Button
              // The next step, while nothing has answered yet.
              variant={!designer.ready && test === 'none' ? 'answer' : 'second'}
              // Not disabled, which would take the keys from it.
              aria-disabled={test === 'running'}
              onClick={() => test !== 'running' && void run()}
            >
              {test === 'running' ? 'Testing' : 'Test'}
            </Button>
            {typeof test === 'object' && (
              <p className="ask-fine" role="status">
                <Icon name="check" />
                {test.said}
              </p>
            )}
          </div>
        )}
        {problem && problem.kind !== 'badKey' && (
          <div>
            <p className="ask-trouble" role="alert">
              {problem.say}
            </p>
            {problem.link && problem.link !== provider.keyPage && <PageLink href={problem.link}>Open the page that helps</PageLink>}
          </div>
        )}
        {canTry && (
          <>
            <ModelChoice designer={designer} />
            <IdeaCount isFree={provider.local} />
          </>
        )}
        <p className="hint">{whatIsSent(provider)}</p>
      </div>
      {designer.ready && !problem && (
        <div className="ask-footer">
          <Button
            size="large"
            variant="answer"
            onClick={() => {
              ai.dismissProblem();
              askPage.set('ask');
              startTyping();
            }}
          >
            Ask for a sound
          </Button>
        </div>
      )}
    </>
  );
}

function ModelChoice({ designer: { model, provider } }: { designer: DesignerState }) {
  const word = provider.models.find(([id]) => id === model)?.[1];
  return (
    <section>
      <h3>Model</h3>
      <Row detail={word && capitalized(word)} end={<Icon name="right" size={18} />} onClick={() => askPage.set('models')}>
        {model || 'Choose one'}
      </Row>
    </section>
  );
}

const COUNTS = [
  { value: '1', label: 'One' },
  { value: '2', label: 'Two' },
  { value: '3', label: 'Three' },
] as const;

function IdeaCount({ isFree }: { isFree: boolean }) {
  const count = ideaCount.use();
  return (
    <section>
      <h3>Sounds in one answer</h3>
      <Chooser label="Sounds in one answer" options={COUNTS} value={count} onChange={ideaCount.set} />
      <p className="hint">More to choose from takes longer{!isFree && ' and costs more'}.</p>
    </section>
  );
}

function Address({ address, onChange }: { address: string; onChange: (address: string) => void }) {
  const draft = useDraft(address, onChange);
  return (
    <label className="ask-field">
      Address
      <input {...draft} className="text-field" type="url" spellCheck={false} />
    </label>
  );
}

interface KeySectionProps {
  designer: DesignerState;
  /** Tries the new key, and says whether the service accepted it. */
  onSet: () => Promise<boolean>;
  onForget: () => void;
}

function KeySection({ designer, onSet, onForget }: KeySectionProps) {
  const ai = useStudio().ai.designer!;
  const { provider, hasKey, keyRemembered, problem } = designer;
  /** What is typed. A key that was refused stays there, hidden, so that it can be looked at. */
  const [key, setKey] = useState('');
  const [remember, setRemember] = useState(false);
  const [doing, setDoing] = useState<'nothing' | 'changing' | 'forgetting'>('nothing');
  const [notKept, setNotKept] = useState(false);
  const refused = problem?.kind === 'badKey' ? problem : null;

  if (hasKey && doing !== 'changing' && !refused) {
    return (
      <section>
        <h3>Key</h3>
        {doing === 'forgetting' ? (
          <>
            <p>Forget this key? You need it again to ask for a sound, and many services show a key only once.</p>
            <div className="ask-row">
              <Button variant="second" autoFocus onClick={() => setDoing('nothing')}>
                Keep it
              </Button>
              <Button
                variant="second"
                onClick={() => {
                  setDoing('nothing');
                  ai.forgetKey();
                  onForget();
                }}
              >
                Forget the key
              </Button>
            </div>
          </>
        ) : (
          <div className="ask-key">
            <p>
              {keyRemembered ? 'Remembered on this device.' : 'Set until you close this page.'}
              {notKept && ' This browser does not allow remembering it.'}
            </p>
            <Button
              onClick={() => {
                setKey('');
                setDoing('changing');
              }}
            >
              Change
            </Button>
            <Button onClick={() => setDoing('forgetting')}>Forget</Button>
          </div>
        )}
      </section>
    );
  }
  return (
    <div>
      {refused && (
        <p className="ask-trouble" role="alert">
          {refused.say}
        </p>
      )}
      <KeyForm
        value={key}
        onChange={setKey}
        remember={remember}
        onRemember={setRemember}
        isWrong={refused !== null}
        name={nameOf(provider)}
        canRemember={designer.canRemember}
        keyPage={provider.keyPage}
        optional={!provider.needsKey}
        onCancel={doing === 'changing' ? () => setDoing('nothing') : undefined}
        onSave={async () => {
          setNotKept(!ai.setKey(key, remember));
          setDoing('nothing');
          if (await onSet()) setKey('');
        }}
      />
    </div>
  );
}

interface KeyFormProps {
  value: string;
  onChange: (key: string) => void;
  remember: boolean;
  onRemember: (remember: boolean) => void;
  /** The service did not accept what is in the field. */
  isWrong: boolean;
  name: string;
  canRemember: boolean;
  keyPage: string;
  optional: boolean;
  onSave: () => void;
  onCancel?: () => void;
}

function KeyForm(props: KeyFormProps) {
  const { value, onChange, remember, onRemember, isWrong, name, canRemember, keyPage, optional, onSave, onCancel } = props;
  const id = useId();
  const isTouch = isTouchDevice();
  const [shown, setShown] = useState(false);
  const [pasting, setPasting] = useState<'idle' | 'empty' | 'refused'>('idle');
  const field = useRef<HTMLInputElement>(null);
  const isEmpty = !value.trim();
  const paste = async () => {
    try {
      const text = (await navigator.clipboard.readText()).trim();
      if (text) onChange(text);
      setPasting(text ? 'idle' : 'empty');
    } catch {
      setPasting('refused');
      field.current?.focus();
    }
  };
  return (
    <form
      onSubmit={(event) => {
        event.preventDefault();
        if (!isEmpty) onSave();
      }}
    >
      <label className="ask-field" htmlFor={id}>
        {optional ? 'Key, if it needs one' : 'Key'}
      </label>
      <div className="ask-paste">
        {/* Not a password field: the browser would offer to save the key, whatever the switch below says. */}
        <input
          ref={field}
          id={id}
          type="text"
          className="text-field ask-secret"
          data-shown={shown || undefined}
          value={value}
          autoFocus={isWrong && !isTouch}
          autoComplete="off"
          autoCapitalize="off"
          spellCheck={false}
          placeholder="Paste it here"
          onChange={(event) => onChange(event.currentTarget.value)}
        />
        {'clipboard' in navigator && <Button onClick={() => void paste()}>Paste</Button>}
      </div>
      {pasting !== 'idle' && (
        <p className="hint" role="status">
          {pasting === 'empty'
            ? 'There is nothing to paste yet. Copy the key first.'
            : `The browser did not allow that. ${howToPaste(isTouch, /Mac/.test(navigator.platform))}`}
        </p>
      )}
      <div className="ask-row">
        {keyPage && <PageLink href={keyPage}>Create a key at {name}</PageLink>}
        {!isEmpty && (
          <Button edge="start" onClick={() => setShown(!shown)}>
            {shown ? 'Hide the key' : 'Show the key'}
          </Button>
        )}
      </div>
      {canRemember ? (
        <Switch
          label="Remember on this device"
          detail="The key is forgotten when you close this page. If you switch this on, it stays in this browser, where others who use this device could find it. A key with a spending limit is safest."
          on={remember}
          onChange={onRemember}
        />
      ) : (
        <p className="hint">
          Your key is forgotten when you close this page, because other pages at this web address could read it if it
          stayed.
        </p>
      )}
      <div className="ask-row">
        <Button type="submit" variant="answer" disabled={isEmpty}>
          Use this key
        </Button>
        {onCancel && <Button onClick={onCancel}>Cancel</Button>}
      </div>
    </form>
  );
}
