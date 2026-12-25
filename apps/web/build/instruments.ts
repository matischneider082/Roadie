import { createReadStream, statSync } from 'node:fs';
import type { IncomingMessage, ServerResponse } from 'node:http';
import { join } from 'node:path';
import type { Plugin } from 'vite';

/**
 * Serves the instrument packs at `/instruments/` while developing and previewing. They are far too
 * large to be copied into every build; `scripts/start-web.mjs` serves them the same way for people.
 */
export function instruments(folder: string): Plugin {
  const serve = (request: IncomingMessage, response: ServerResponse): void => {
    // The address starts after `/instruments` here.
    const name = /^\/([a-z0-9-]{1,64}\.rhpack)(\?|$)/.exec(request.url ?? '')?.[1];
    const file = name ? join(folder, name) : '';
    const about = file ? statSync(file, { throwIfNoEntry: false }) : undefined;
    if (!about?.isFile()) {
      // Not the start page, which is what Vite answers with otherwise.
      response.writeHead(404, { 'Content-Type': 'text/plain' }).end('There is no such instrument.');
      return;
    }
    response.writeHead(200, {
      'Content-Type': 'application/octet-stream',
      'Content-Length': about.size,
      'Last-Modified': about.mtime.toUTCString(),
      'Cache-Control': 'no-cache',
    });
    if (request.method === 'HEAD') response.end();
    else createReadStream(file).on('error', () => response.destroy()).pipe(response);
  };
  return {
    name: 'roadie-instruments',
    configureServer: (server) => void server.middlewares.use('/instruments', serve),
    configurePreviewServer: (server) => void server.middlewares.use('/instruments', serve),
  };
}
