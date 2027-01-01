import type { DesignerState, ProviderId, ProviderInfo } from '../../core/ai';
import { useStudio } from '../../core/react';
import { Icon, Row } from '../controls';
import { isTouchDevice } from './focus';
import { Fold } from './Fold';
import { askPage, keepWish, wishDraft } from './state';
import { whatItTakes } from './words';

/** The one that costs nothing at first comes before the others. */
const WITH_KEY: readonly ProviderId[] = ['gemini', 'claude', 'openAi', 'openRouter'];
const ARROW = <Icon name="right" size={18} />;

/** Everyone who can be asked, with what it takes: first what people have anyway, and last what is for few of them. */
export function ServicesPage({ designer }: { designer: DesignerState }) {
  const studio = useStudio();
  const waiting = wishDraft.use().trim();
  const isTouch = isTouchDevice();
  const isPaired = Boolean(designer.subscription || designer.keychainApi);
  const inUse = designer.ready && !isPaired ? designer.provider.id : null;
  const withKey = WITH_KEY.map((id) => designer.providers.find((one) => one.id === id)!);
  // Programs on this computer are not to be had on a phone.
  const others = designer.providers.filter(({ id, local }) => !WITH_KEY.includes(id) && (!local || !isTouch || id === inUse));

  const choose = ({ id }: ProviderInfo) => {
    // Another service cannot finish what this one was asked.
    if (designer.phase !== 'idle') keepWish(designer);
    if (id !== designer.provider.id) studio.ai.designer!.choose(id);
    askPage.set('service');
  };
  const row = (provider: ProviderInfo) => {
    const isInUse = provider.id === inUse;
    return (
      <li key={provider.id}>
        <Row
          current={isInUse}
          aria-current={isInUse || undefined}
          detail={whatItTakes(provider)}
          end={isInUse ? 'In use' : ARROW}
          onClick={() => choose(provider)}
        >
          {provider.name}
        </Row>
      </li>
    );
  };
  return (
    <div className="ask-page scrolls">
      {waiting && <p className="ask-wish">Your wish waits here: “{waiting}”</p>}
      <p className="hint">A language model turns your words into settings for a sound. Which one can you use?</p>
      <ul className="services">
        <li>
          <Row
            current={isPaired}
            aria-current={isPaired || undefined}
            detail={isTouch ? 'With your app for Claude, ChatGPT or Antigravity' : 'Claude, ChatGPT or Antigravity'}
            end={isPaired ? 'In use' : ARROW}
            onClick={() => askPage.set('signin')}
          >
            Sign in with your subscription
          </Row>
        </li>
      </ul>
      <section>
        <h3>With an API key</h3>
        <p className="hint">
          A key is a long password that a service gives you for other apps. It is paid for apart from a subscription.
        </p>
        <ul className="services">{(others.length > 1 ? withKey : [...withKey, ...others]).map(row)}</ul>
      </section>
      {others.length > 1 && (
        <Fold label="More ways" startsOpen={others.some(({ id }) => id === inUse)}>
          <ul className="services">{others.map(row)}</ul>
        </Fold>
      )}
      {/* On a phone there is no such app, unless this page can be reached from outside. */}
      {(!isTouch || studio.live) && (
        <section>
          <h3>The other way round</h3>
          <ul className="services">
            <li>
              <Row detail="It changes your sounds and notes for you" end={ARROW} onClick={() => askPage.set('apps')}>
                Connect an AI app
              </Row>
            </li>
          </ul>
        </section>
      )}
    </div>
  );
}
