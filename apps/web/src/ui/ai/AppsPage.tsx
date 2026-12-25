/** AI apps cannot reach a web page. The desktop version has the switch and the steps; these are its words for them. */
export function AppsPage() {
  return (
    <div className="ask-page scrolls">
      <p>
        AI apps such as Claude Desktop or Claude Code can make and change sounds for you while you talk to them. They can
        only reach the desktop version of Roadie, because other programs have no way into a web page.
      </p>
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
