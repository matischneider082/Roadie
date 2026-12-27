import {readCopy} from '../../apps/web/src/core/studioCopy.ts';
import test from 'node:test';
import assert from 'node:assert/strict';
import {studio} from './server.mjs';
import {mkdtempSync,rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {Readable} from 'node:stream';

test('private studios, cross-device conflict, restart, invalid writes and deletion',async t=>{
  const dir = mkdtempSync(tmpdir()+'/roadie-');
  let server;
  async function start(){
    server=studio(dir+'/test.sqlite','test','https://studio.example');

  }
  await start();
  t.after(()=>{server.emit('close');rmSync(dir,{recursive:true,force:true});});
  const data={version:1,input:{mode:'mpe',firstChannel:2,tuning:[64,59,55,50,45,40],
    stringOrder:'auto',cleanup:'light',feel:'auto',bendRange:48,transpose:0,
    envelope:true,sustainPedal:true,fretRemote:false},
    sounds:[{id:'pad',name:'Velvet',layers:[{}],macros:[0,0,0,0,0,0]}]};
  assert.throws(()=>studio(':memory:','test','http://studio.example'));
  assert.throws(()=>studio(':memory:','test','https://studio.example/path'));
  assert.deepEqual(readCopy(JSON.stringify({...data,profile:'excluded'})),data);
  assert.throws(()=>readCopy(JSON.stringify({...data,version:2})));
  assert.throws(()=>readCopy(JSON.stringify({...data,input:{...data.input,tuning:[1]}})));
  assert.throws(()=>readCopy(JSON.stringify({...data,input:{...data.input,secret:'excluded'}})));
  assert.throws(()=>readCopy(JSON.stringify({...data,sounds:[null]})));
  const request=(user,method='GET',revision='',body,origin='https://studio.example')=>
    new Promise((resolve,reject)=>{
      const req=Readable.from(body===undefined?[]:[Buffer.from(JSON.stringify(body))]);
      Object.assign(req,{method,url:'/api/studio',headers:{origin,'x-auth-request-user':user,
        'if-match':revision,'content-type':'application/json'}});
      const res={writeHead(status){this.status=status},end(text){
        resolve({status:this.status,json:()=>JSON.parse(text)});
      }};
      server.listeners('request')[0](req,res).catch(reject);
    });
  const read=async user=>(await request(user)).json();
  assert.equal((await request('')).status,401);
  const {revision:r}=await read('a');
  assert.equal((await request('b','PUT',r,data)).status,409);
  assert.equal((await request('a','PUT',r,data,'https://other.example')).status,403);
  assert.equal((await request('a','PUT',r,data,'https://getroadie.studio')).status,403);
  assert.equal((await request('a','PUT',r,{})).status,422);
  assert.equal((await request('a','PUT',r,'x'.repeat(2097152))).status,413);
  const pair=await Promise.all([1,2].map(()=>request('a','PUT',r,{...data,apiKey:'excluded'})));
  assert.deepEqual(pair.map(x=>x.status).sort(),[200,409]);
  assert.equal((await read('b')).snapshot,null);
  server.emit('close');await start();
  const saved=await read('a');
  assert.deepEqual(saved.snapshot,data);
  // Same subject, independent host. Only a deliberate copy moves between databases.
  const original = server;
  server = studio(':memory:', 'other-issuer', 'https://second.example');
  const empty = await read('a');
  assert.equal(empty.snapshot,null);
  const moved = readCopy(JSON.stringify(saved.snapshot));
  assert.equal((await request('a','PUT',saved.revision,moved,'https://second.example')).status,409);
  assert.equal((await request('a','PUT',empty.revision,moved,'https://second.example')).status,200);
  assert.deepEqual((await read('a')).snapshot,data);
  server.emit('close');
  server = original;
  assert.equal((await request('a','DELETE',r)).status,409);
  assert.equal((await request('a','DELETE',saved.revision)).status,200);
  assert.equal((await read('a')).snapshot,null);
});

import { slots } from './capacity.mjs';
import { readFileSync } from 'node:fs';
test('bounded offline work, no demand, stale measurements and handback',()=>{
  const host={cores:8,busy:1,availableMiB:12000,queued:10,active:0,cap:2,paused:true,ageSeconds:8};
  assert.equal(slots(host),2);
  assert.equal(slots({...host,queued:0}),0);
  assert.equal(slots({...host,paused:false}),1);
  assert.equal(slots({...host,ageSeconds:61}),0);
  assert.equal(slots({...host,availableMiB:4300}),0);
  assert.equal(slots({...host,cap:0}),0);
});
// Verify Caddyfile redirects bare /room to /room/ and excludes /room from studio COOP/COEP.
test('caddyfile routes bare /room to /room/ without studio isolation headers',()=>{
  const caddyfile = readFileSync(new URL('./Caddyfile', import.meta.url), 'utf8');
  assert.match(caddyfile, /@isolated\s+not\s+path\s+\/room\s+\/room\/\*/);
  assert.match(caddyfile, /handle\s+\/room\s*\{\s*redir\s+\*\s+\/room\/\s+308\s*\}/);
});
