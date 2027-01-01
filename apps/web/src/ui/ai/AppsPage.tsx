import { useOptionalStudio } from '../../core/react';
import { GET_APP } from '../jam/links';
import { Fold } from './Fold';
import { PageLink } from './PageLink';

const READ_HOW = new URL('../let-an-ai-app-do-it/', GET_APP).href;

/** What Roadie's local MCP server and its reproducible derivation format offer, for whoever builds on them. */
const MCP_CAPABILITIES: readonly { title: string; items: readonly string[]; summary: string }[] = [
  {
    title: 'Local retrieval tools',
    items: ['search_gear', 'get_sound_profile', 'import_sound_profile', 'match_tone'],
    summary: 'Search amps, pedals, and cabs locally, inspect or import profiles, and match reference tones.',
  },
  {
    title: 'MCP resources',
    items: ['roadie://encyclopedia/*', 'roadie://lock', 'roadie://profiles/schema'],
    summary: 'Read the gear encyclopedia, pinned studio lockfile, and profile schema directly.',
  },
  {
    title: 'Reproducible derivations',
    items: ['roadie-derivation/v1'],
    summary: 'Portable config-plus-metric profiles that lock exact rig settings and measured tone targets across sessions.',
  },
  {
    title: 'Interactive gear cards & AG-UI',
    items: ['show_gear_card', 'ui://roadie/amp-card', 'ui://roadie/pedal-card', 'ui://roadie/rig-card', 'POST /v1/ag-ui'],
    summary: 'Compatible MCP apps can show interactive amp, pedal and rig cards. The optional desktop bridge streams Sound design replies over AG-UI.',
  },
];

/** How an AI app gets in: here, when a server of one's own serves this page, and otherwise in Roadie for the desktop. */
export function AppsPage() {
  const live = useOptionalStudio()?.live ?? null;
  return (
    <div className="ask-page scrolls">
      <p>An AI app on your computer can change the sounds and notes of your song when you ask it to, in its own window.</p>
      {live ? (
        <section>
          <h3>With the song that is open here</h3>
          <ol className="ask-steps">
            <li>
              Connect your AI app to <code>{location.origin}/mcp</code> with the private token of this server.
            </li>
            <li>Tap the name of your song at the top left, then Enable live MCP.</li>
            <li>Tell your AI app the tab code that you see there.</li>
          </ol>
          <p className="hint">You can undo here whatever it changes, and disconnect it in the same place.</p>
        </section>
      ) : (
        <p>It cannot reach into a browser, so this needs Roadie for the desktop.</p>
      )}
      <section>
        <h3>In Roadie for the desktop</h3>
        <ol className="ask-steps">
          <li>Open Roadie, then Sound design. Choose Connect an AI app at the end of the service list.</li>
          <li>Switch on Let AI apps change my sounds and notes.</li>
          <li>Choose your app there and follow its steps. A Copy button gives you what it needs.</li>
        </ol>
        <p className="hint">
          Sounds you keep there can come here too: share them as a file from My sounds, and add the file in this version.
        </p>
      </section>
      <div className="ask-row">
        <PageLink className="button answer" href={GET_APP}>
          Get the desktop app
        </PageLink>
        <PageLink href={READ_HOW}>Read how</PageLink>
      </div>
      <Fold label="Details for developers">
        <p className="hint">
          The desktop app brings a local MCP server, <code>roadie-mcp</code>. This is what it offers.
        </p>
        <dl className="ask-mcp-list">
          {MCP_CAPABILITIES.map(({ title, items, summary }) => (
            <div key={title} className="ask-mcp-item">
              <dt>{title}</dt>
              <dd>
                <div className="ask-mcp-tokens">
                  {items.map((item) => (
                    <code key={item} className="ask-mcp-code">
                      {item}
                    </code>
                  ))}
                </div>
                <p className="hint">{summary}</p>
              </dd>
            </div>
          ))}
        </dl>
      </Fold>
    </div>
  );
}
