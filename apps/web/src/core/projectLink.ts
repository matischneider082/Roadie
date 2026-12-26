/** A one-use import can only fetch one revision of one project from this origin. */
type Page = {
  location: Pick<Location, 'hash' | 'pathname' | 'search'>;
  history: Pick<History, 'replaceState' | 'state'>;
};

export function takeProjectLink({ location, history }: Page = window): string | null {
  if (!location.hash.startsWith('#project=')) return null;
  const code = location.hash.slice('#project='.length);
  history.replaceState(history.state, '', location.pathname + location.search);
  return code;
}

export async function fetchProject(code: string): Promise<File> {
  if (!/^[A-Za-z0-9_-]{43}$/.test(code)) throw Error('Incomplete link');
  const response = await fetch('/project-import', {
    method: 'POST',
    mode: 'same-origin',
    credentials: 'omit',
    redirect: 'error',
    cache: 'no-store',
    signal: AbortSignal.timeout(15000),
    headers: { 'X-Roadie-Import': code },
  });
  if (!response.ok) throw Error('Unavailable project');
  return new File([await response.blob()], 'Arrangement.roadie.json', { type: 'application/json' });
}
