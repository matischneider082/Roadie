import type { DesignerState, ProviderInfo } from '../../core/ai';
import { useStudio } from '../../core/react';
import { Icon, Row } from '../controls';
import { askPage } from './state';

/** Everyone who can be asked, with what it takes. */
export function ServicesPage({ designer }: { designer: DesignerState }) {
  const studio = useStudio();
  const choose = (provider: ProviderInfo) => {
    if (provider.id !== designer.provider.id) studio.ai.designer!.choose(provider.id);
    askPage.set('service');
  };
  return (
    <div className="ask-page scrolls">
      <p className="hint">
        A language model turns your words into settings for a sound. Use an account you have, or a program on this
        computer.
      </p>
      <ul className="services">
        <li>
          <Row
            current={Boolean(designer.subscription || designer.keychainApi)}
            aria-current={designer.subscription || designer.keychainApi ? true : undefined}
            detail="Antigravity, Claude, ChatGPT, or Keychain API vault"
            end={designer.subscription || designer.keychainApi ? 'In use' : <Icon name="right" size={18} />}
            onClick={() => askPage.set('signin')}
          >
            Sign in &amp; API Key Vault
          </Row>
        </li>
        {designer.providers.map((provider) => {
          const inUse =
            designer.ready && !designer.subscription && !designer.keychainApi && provider.id === designer.provider.id;
          return (
            <li key={provider.id}>
              <Row
                current={inUse}
                aria-current={inUse || undefined}
                detail={provider.note}
                end={inUse ? 'In use' : <Icon name="right" size={18} />}
                onClick={() => choose(provider)}
              >
                {provider.name}
              </Row>
            </li>
          );
        })}
        <li>
          <Row
            detail="Let Claude Desktop and others change your sounds. Only in the desktop version."
            end={<Icon name="right" size={18} />}
            onClick={() => askPage.set('apps')}
          >
            Connect an AI app
          </Row>
        </li>
      </ul>
    </div>
  );
}
