import { useEffect, useId, useRef, useState, type ReactNode } from 'react';
import type { DesignerState } from '../../core/ai';
import { useStudio } from '../../core/react';
import { Button, Chooser, Icon, Row, Switch, useDraft } from '../controls';
import { capitalized } from './models';
import { askPage, ideaCount } from './state';
import { nameOf, whatIsSent } from './words';

type Test = 'none' | 'running' | { said: string };

/** One service: its key or address, whether it answers, and which model does. */
export function ServicePage({ designer }: { designer: DesignerState }) {
  const studio = useStudio();
  const { provider, problem } = designer;
  const ai = studio.ai.designer!;
  const [test, setTest] = useState<Test>('none');
  // The answer of a test that is no longer wanted must not show up later.
  const latest = useRef(0);
  useEffect(() => () => void (latest.current = -1), []);

  const run = async () => {
    const mine = ++latest.current;
    setTest('running');
    const said = await ai.test();
    if (latest.current !== mine) return;
    // Programs on this computer have no usual model, so take the first one there is.
    if (said && !ai.state.model) {
      const [first] = await ai.models();
      if (latest.current !== mine) return;
      if (first) ai.setModel(first.id);
    }
    setTest(said ? { said } : 'none');
  };
  const forgetTest = () => {
    latest.current++;
    setTest('none');
  };
  const canTry = designer.hasKey || !provider.needsKey;
  return (
    <>
      <div className="ask-page scrolls">
        <p className="hint">{provider.note}</p>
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
        {!provider.local && <KeySection designer={designer} onSet={() => void run()} onForget={forgetTest} />}
        {canTry && problem?.kind !== 'badKey' && (
          <div className="ask-row">
            <Button
              // The next step, while nothing has answered yet.
              variant={!designer.ready && test === 'none' ? 'answer' : 'second'}
              disabled={test === 'running'}
              onClick={() => void run()}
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
        {problem && (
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

function KeySection({ designer, onSet, onForget }: { designer: DesignerState; onSet: () => void; onForget: () => void }) {
  const ai = useStudio().ai.designer!;
  const { provider, hasKey, keyRemembered } = designer;
  const [editing, setEditing] = useState(false);
  const [notKept, setNotKept] = useState(false);

  if (hasKey && !editing && designer.problem?.kind !== 'badKey') {
    return (
      <section>
        <h3>Key</h3>
        <div className="ask-key">
          <p>
            {keyRemembered ? 'Remembered on this computer.' : 'Set until you close this page.'}
            {notKept && ' This browser does not allow remembering it.'}
          </p>
          <Button onClick={() => setEditing(true)}>Change</Button>
          <Button
            onClick={() => {
              ai.forgetKey();
              onForget();
            }}
          >
            Forget
          </Button>
        </div>
      </section>
    );
  }
  return (
    <KeyForm
      name={nameOf(provider)}
      canRemember={designer.canRemember}
      keyPage={provider.keyPage}
      optional={!provider.needsKey}
      onCancel={editing ? () => setEditing(false) : undefined}
      onSave={(key, remember) => {
        setNotKept(!ai.setKey(key, remember));
        setEditing(false);
        onSet();
      }}
    />
  );
}

interface KeyFormProps {
  name: string;
  canRemember: boolean;
  keyPage: string;
  optional: boolean;
  onSave: (key: string, remember: boolean) => void;
  onCancel?: () => void;
}

/** What is typed lives only in this field, and is gone with it. */
function KeyForm({ name, canRemember, keyPage, optional, onSave, onCancel }: KeyFormProps) {
  const id = useId();
  const [key, setKey] = useState('');
  const [remember, setRemember] = useState(false);
  const [pasting, setPasting] = useState<'idle' | 'empty' | 'refused'>('idle');
  const field = useRef<HTMLInputElement>(null);
  const isEmpty = !key.trim();
  const paste = async () => {
    try {
      const text = (await navigator.clipboard.readText()).trim();
      if (text) setKey(text);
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
        if (!isEmpty) onSave(key, remember);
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
          value={key}
          autoComplete="off"
          autoCapitalize="off"
          spellCheck={false}
          placeholder="Paste it here"
          onChange={(event) => setKey(event.currentTarget.value)}
        />
        {'clipboard' in navigator && <Button onClick={() => void paste()}>Paste</Button>}
      </div>
      {pasting !== 'idle' && (
        <p className="hint" role="status">
          {pasting === 'empty'
            ? 'There is nothing to paste yet. Copy the key first.'
            : 'The browser did not allow that. Tap the field and press Ctrl + V, or hold your finger on it.'}
        </p>
      )}
      {keyPage && <PageLink href={keyPage}>Create a key at {name}</PageLink>}
      {canRemember ? (
        <Switch
          label="Remember on this computer"
          detail="The key is forgotten when you close this page. If you switch this on, it stays in this browser, where others who use this computer could find it. A key with a spending limit is safest."
          on={remember}
          onChange={setRemember}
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
        {onCancel && (
          <Button onClick={onCancel}>
            Cancel
          </Button>
        )}
      </div>
    </form>
  );
}

/** Opens beside the app, which keeps playing. */
function PageLink({ href, children }: { href: string; children: ReactNode }) {
  return (
    <a className="ask-link" href={href} target="_blank" rel="noopener noreferrer">
      {children}
    </a>
  );
}
