import { useStudio } from '../../core/react';

export function AppsPage() {
  const { live } = useStudio();
  return (
    <div className="ask-page scrolls">
      <h3>Control a web song with MCP</h3>
      {live ? (
        <>
          <p>Connect your AI app to <code>{location.origin}/mcp</code> with the server’s private token.</p>
          <p>Open Song and choose Enable live MCP. Tell your AI app the tab code to work on this song.
            You can undo an edit here or disconnect in Song at any time.</p>
        </>
      ) : (
        <p>Open the web player on your Roadie MCP server and choose Song → Enable live MCP.</p>
      )}
      <h3>In the desktop version</h3>
      <ol className="ask-steps">
        <li>Open Ask for a sound, and choose Connect an AI app at the end of the list of services.</li>
        <li>Switch on Let AI apps change my sounds and notes.</li>
        <li>Choose your app there and follow its steps. A Copy button gives you what it needs.</li>
      </ol>
      <p className="hint">
        Sounds you keep there can come here too: share them as a file from My sounds, and add the file in this version.
      </p>
    </div>
  );
}
