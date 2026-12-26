import { DatabaseSync } from 'node:sqlite';
import { createServer } from 'node:http';
import { randomUUID } from 'node:crypto';

const origin = 'https://getroadie.studio';
const limit = 2 * 1024 * 1024;
const oneOf = (value, list) => list.includes(value);
const integer = (n, min, max) => Number.isInteger(n) && n >= min && n <= max;

function valid({ input: i, sounds, version }) {
  return version === 1 && i && oneOf(i.mode, ['auto','mpe','single','multi']) &&
    oneOf(i.stringOrder, ['auto','lowFirst','highFirst']) &&
    oneOf(i.cleanup, ['off','light','medium','strong']) &&
    oneOf(i.feel, ['auto','soft','natural','firm','even']) &&
    integer(i.firstChannel,1,16) && (i.bendRange === null || integer(i.bendRange,0,127)) &&
    integer(i.transpose,-127,127) && Array.isArray(i.tuning) && i.tuning.length === 6 &&
    i.tuning.every(n => integer(n,0,127)) &&
    [i.sustainPedal,i.envelope,i.fretRemote].every(b => typeof b === 'boolean') &&
    Object.keys(i).length === 11 && Array.isArray(sounds) && sounds.length <= 512 &&
    sounds.every(p => p && typeof p.name === 'string' && typeof p.id === 'string' &&
      Array.isArray(p.layers) && integer(p.layers.length,1,2) &&
      Array.isArray(p.macros) && p.macros.length === 6 && p.macros.every(Number.isFinite));
}

// Private upstream only. Caddy replaces the identity header after authentication.
export function studio(path, issuer) {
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
        let body;
        try { body = JSON.parse(Buffer.concat(chunks).toString()); } catch { return reply(400); }
        if (!body || !valid(body)) return reply(422);
        snapshot = JSON.stringify({version:1,input:body.input,sounds:body.sounds});
      }
      const revision = randomUUID();
      const result = save.run(revision,snapshot,issuer,subject,req.headers['if-match']);
      return result.changes ? reply(200,{revision}) : reply(409);
    } catch { if (!res.headersSent) reply(500); }
  });
  server.on('close', () => db.close());
  return server;
}

if (import.meta.main) studio('/data/studio.sqlite',process.env.ISSUER).listen(8080,'0.0.0.0');
