/** Concise capability reference for Roadie's local MCP server and reproducible derivation format. */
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
    summary: 'Interactive Amp Head and Stompbox Pedal cards via MCP Apps inside Claude, ChatGPT, and Antigravity, plus live AG-UI SSE deltas.',
  },
];

/** AI apps cannot reach a web page. The desktop version exposes roadie-mcp and reproducible sound profiles. */
export function AppsPage() {
  return (
    <div className="ask-page scrolls">
      <p>
        AI apps such as Claude Desktop or Claude Code can make and change sounds for you while you talk to them. They can
        only reach the desktop version of Roadie, because other programs have no way into a web page.
      </p>
      <h3>In the desktop version</h3>
      <ol className="ask-steps">
        <li>Open Roadie, then Sound design. Choose Connect an AI app at the end of the service list.</li>
        <li>Switch on Let AI apps change my sounds and notes.</li>
        <li>Choose your app there and follow its steps. A Copy button gives you what it needs.</li>
      </ol>
      <section className="ask-mcp" aria-label="Local MCP capabilities">
        <h3>What roadie-mcp exposes</h3>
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
      </section>
      <p className="hint">
        Sounds you keep there can come here too: share them as a file from My sounds, and add the file in this version.
      </p>
    </div>
  );
}
