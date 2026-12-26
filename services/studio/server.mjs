import { DatabaseSync } from 'node:sqlite';
import { createServer } from 'node:http';
import { randomUUID } from 'node:crypto';

import { limit, readCopy } from '../../apps/web/src/core/studioCopy.ts';

// Private upstream only. Caddy replaces the identity header after authentication.
export function studio(path, issuer, origin) {
  const url = new URL(origin);
  if (url.protocol !== 'https:' || url.origin !== origin) throw Error('Set STUDIO_ORIGIN to an HTTPS origin without a trailing slash');
  if (!issuer) throw Error('Configure one fixed identity issuer');
  const db = new DatabaseSync(path);
  db.exec(`PRAGMA journal_mode=WAL;
    CREATE TABLE IF NOT EXISTS studios (
      issuer TEXT, subject TEXT, revision TEXT NOT NULL, snapshot TEXT,
      PRIMARY KEY (issuer,subject)
    ) STRICT;`);
  const ensure = db.prepare('INSERT OR IGNORE INTO studios VALUES(?,?,?,NULL)');
  const load = db.prepare('SELECT revision,snapshot FROM studios WHERE issuer=? AND subject=?');
  const save = db.prepare('UPDATE studios SET revision=?, snapshot=? WHERE issuer=? AND subject=? AND revision=?');
  const server = createServer({requestTimeout:15000}, async (req,res) => {
    const reply = (status, data) => {
      res.writeHead(status, {'Content-Type':'application/json','Cache-Control':'no-store','X-Content-Type-Options':'nosniff'});
      res.end(JSON.stringify(data));
    };
    try {
      if (req.url !== '/api/studio') return reply(404);
      const subject = req.headers['x-auth-request-user'];
      if (!subject || !/^[a-zA-Z0-9._:|@-]{1,255}$/.test(subject)) return reply(401);
      if (req.method === 'GET') {
        ensure.run(issuer,subject,randomUUID());
        const row = load.get(issuer,subject);
        return reply(200,{revision:row.revision,snapshot:JSON.parse(row.snapshot),
          profile:req.headers['x-auth-request-preferred-username'] || 'My studio'});
      }
      if (!['PUT','DELETE'].includes(req.method)) return reply(405);
      if (req.headers.origin !== origin || !req.headers['if-match']) return reply(403);
      let snapshot = null;
      if (req.method === 'PUT') {
        if (req.headers['content-type'] !== 'application/json') return reply(415);
        const chunks = [];
        let bytes = 0;
        for await (const chunk of req) {
          bytes += chunk.length;
          if (bytes > limit) return reply(413);
          chunks.push(chunk);
        }
        try {
          snapshot = JSON.stringify(readCopy(Buffer.concat(chunks).toString()));
        } catch { return reply(422); }
      }
      const revision = randomUUID();
      const result = save.run(revision,snapshot,issuer,subject,req.headers['if-match']);
      return result.changes ? reply(200,{revision}) : reply(409);
    } catch { if (!res.headersSent) reply(500); }
  });
  server.on('close', () => db.close());
  return server;
}

if (import.meta.main) studio('/data/studio.sqlite',process.env.ISSUER,process.env.STUDIO_ORIGIN).listen(8080,'0.0.0.0');
