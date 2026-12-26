import { reference, roomCode } from './reference.mjs';
const el = (id) => document.getElementById(id);
const status = (text) => (el('status').textContent = text);
const notice = (text) => (el('notice').textContent = text);
function line(area, name, text) {
  const p = document.createElement('p');
  p.textContent = name + ' · ' + text;
  el(area).append(p);
  while (el(area).childElementCount > 60) el(area).firstChild.remove();
  el(area).scrollTop = el(area).scrollHeight;
}
// Render an allowlisted reference embed and canonical platform link from user input.
el('reference').onsubmit = (e) => {
  e.preventDefault();
  el('player').replaceChildren();
  try {
    const [src, height, link] = reference(el('url').value);
    const frame = document.createElement('iframe');
    frame.src = src;
    frame.height = height;
    frame.title = 'Reference player';
    frame.referrerPolicy = 'strict-origin-when-cross-origin';
    frame.allow = 'encrypted-media; fullscreen; picture-in-picture';
    const a = document.createElement('a');
    a.href = link;
    a.target = '_blank';
    a.rel = 'noopener noreferrer';
    a.textContent = 'Open on original platform ↗';
    el('player').append(a, frame);
    el('problem').textContent = '';
  } catch {
    el('problem').textContent = 'Use a full track, album, playlist or YouTube video URL.';
  }
};
let options,
  ws,
  pc,
  rec,
  voiceUrl,
  answer = '',
  context = '',
  pending = [],
  generation = 0;
const local = new MediaStream();
el('local').srcObject = local;
// Reconstruct the 32-char hex room code from a static alphabet so tainted hash text never propagates.
const code = roomCode(location.hash.slice(1), () => crypto.randomUUID().replaceAll('-', ''));
function fill(id, items) {
  el(id).replaceChildren(...items.map((x) => new Option(x, x)));
}
async function init() {
  const response = await fetch('/room/options', { cache: 'no-store' });
  if (!response.ok) {
    el('login').hidden = false;
    return status('Sign in to join a room.');
  }
  options = await response.json();
  fill('role', options.roles);
  fill('provider', options.providers);
  el('submit').disabled = !options.providers.length;
  el('dictate').disabled = !options.voice || !window.MediaRecorder;
  if (!options.providers.length) notice('Coaching is off on this host.');
  el('join').disabled = false;
  status(
    options.ice.length ? 'Ready to join.' : 'No relay configured. Calls may work only on the same network.'
  );
}
init().catch(() => status('Room service unavailable.'));
const send = (msg) => {
  if (ws?.readyState === 1) ws.send(JSON.stringify(msg));
};
function leave() {
  generation++;
  if (ws) {
    ws.onclose = null;
    ws.close();
    ws = null;
  }
  pc?.close();
  pc = null;
  pending = [];
  for (const t of local.getTracks()) {
    t.stop();
    local.removeTrack(t);
  }
  el('remote').srcObject = null;
  for (const id of ['mic', 'cam', 'send', 'invite', 'leave']) el(id).disabled = true;
  el('join').disabled = !options;
  for (const id of ['mic', 'cam']) {
    el(id).textContent = id === 'mic' ? 'Start mic' : 'Start camera';
    el(id).ariaPressed = 'false';
  }
  status('Disconnected. Call microphone and camera off.');
}
el('leave').onclick = leave;
el('invite').onclick = async () => {
  try {
    await navigator.clipboard.writeText(location.origin + '/room/#' + code);
    status('Private invitation copied.');
  } catch {
    status('Copy the link from the address bar.');
  }
};
el('join').onclick = () => {
  if (rec) return notice('Finish dictating before joining.');
  history.replaceState(null, '', '#' + code);
  el('join').disabled = true;
  el('leave').disabled = false;
  const id = ++generation;
  const conn = (pc = new RTCPeerConnection({ iceServers: options.ice }));
  const stream = new MediaStream();
  el('remote').srcObject = stream;
  conn.ontrack = (e) => stream.addTrack(e.track);
  conn.onicecandidate = (e) => {
    if (e.candidate && id === generation) send({ type: 'ice', candidate: e.candidate });
  };
  conn.onconnectionstatechange = () => {
    if (id !== generation) return;
    if (conn.connectionState === 'connected')
      status('Connected. Start your microphone or camera when ready.');
    if (conn.connectionState === 'failed') status('Media failed. Check the relay. Text chat still works.');
  };
  // Anchor the signaling WebSocket URL to location.origin with wss: and a sanitized room code.
  const wsUrl = new URL('/room/connect/' + encodeURIComponent(code), location.origin);
  wsUrl.protocol = 'wss:';
  const socket = (ws = new WebSocket(wsUrl.href));
  socket.onopen = () => {
    if (id === generation) {
      el('invite').disabled = false;
      status('Waiting for your bandmate…');
    }
  };
  socket.onclose = () => {
    if (id === generation) leave();
  };
  socket.onmessage = async (event) => {
    if (id !== generation) return;
    try {
      const m = JSON.parse(event.data);
      if (m.type === 'chat') return line('messages', 'Bandmate', m.text);
      if (m.type === 'ice') {
        if (!conn.remoteDescription) pending.push(m.candidate);
        else await conn.addIceCandidate(m.candidate);
        return;
      }
      if (m.type === 'start') {
        for (const k of ['audio', 'video']) conn.addTransceiver(k, { direction: 'sendrecv' });
        await conn.setLocalDescription(await conn.createOffer());
      } else {
        await conn.setRemoteDescription({ type: m.type, sdp: m.sdp });
        for (const candidate of pending.splice(0)) await conn.addIceCandidate(candidate);
        if (m.type === 'offer') {
          for (const t of conn.getTransceivers()) t.direction = 'sendrecv';
          await conn.setLocalDescription(await conn.createAnswer());
        }
      }
      if (id !== generation) return;
      if (m.type !== 'answer') send(conn.localDescription.toJSON());
      el('send').disabled = false;
      if (m.type !== 'start') el('mic').disabled = el('cam').disabled = false;
    } catch {
      if (id === generation) status('Could not negotiate media. Leave and rejoin.');
    }
  };
};
el('chat').onsubmit = (e) => {
  e.preventDefault();
  if (el('send').disabled) return;
  const text = el('text').value.trim();
  if (!text) return;
  send({ type: 'chat', text });
  line('messages', 'You', text);
  el('text').value = '';
};
for (const [button, kind, label] of [
  ['mic', 'audio', 'mic'],
  ['cam', 'video', 'camera'],
]) {
  el(button).onclick = async () => {
    if (rec && kind === 'audio') return status('Stop dictation before opening your mic.');
    const id = generation,
      btn = el(button);
    btn.disabled = true;
    let fresh;
    try {
      const sender = pc.getTransceivers().find((t) => t.receiver.track.kind === kind).sender;
      const old = sender.track;
      if (old) {
        old.stop();
        local.removeTrack(old);
        await sender.replaceTrack(null);
      } else {
        const process = !el('music').checked;
        const constraints =
          kind === 'video'
            ? { video: { width: { ideal: 640 }, frameRate: { ideal: 24 } } }
            : { audio: { echoCancellation: process, noiseSuppression: process, autoGainControl: process } };
        fresh = (await navigator.mediaDevices.getUserMedia(constraints)).getTracks()[0];
        if (id !== generation) return fresh.stop();
        await sender.replaceTrack(fresh);
        if (id !== generation) return fresh.stop();
        local.addTrack(fresh);
      }
      btn.ariaPressed = String(!old);
      btn.textContent = (old ? 'Start ' : 'Stop ') + label;
    } catch {
      fresh?.stop();
      status('Check device access or reconnect.');
    } finally {
      if (id === generation) btn.disabled = false;
    }
  };
}
async function post(task, body, type) {
  const res = await fetch('/room/ai/' + task, {
    method: 'POST',
    headers: { 'Content-Type': type },
    body,
    redirect: 'error',
  });
  if (!res.ok)
    throw Error(
      res.status === 429
        ? 'Usage limit reached or coach busy.'
        : 'Request failed. Check your login and provider.'
    );
  return res;
}
function clear() {
  answer = context = '';
  el('history').replaceChildren();
  el('speak').disabled = true;
  el('voice').pause();
  el('voice').removeAttribute('src');
  el('voice').hidden = true;
  if (voiceUrl) URL.revokeObjectURL(voiceUrl);
  notice('');
}
for (const id of ['role', 'provider']) el(id).onchange = clear;
el('clear').onclick = () => {
  clear();
  el('question').value = '';
};
el('ask').onsubmit = async (e) => {
  e.preventDefault();
  if (el('submit').disabled) return;
  const text = el('question').value.trim();
  if (!text) return;
  const role = el('role').value,
    provider = el('provider').value;
  const controls = ['submit', 'clear', 'role', 'provider'];
  controls.forEach((i) => (el(i).disabled = true));
  notice('Listening to your question…');
  try {
    const a = await (
      await post('chat', JSON.stringify({ text, role, provider, context }), 'application/json')
    ).json();
    answer = [a.action, a.listen_for, a.check].join('\n');
    line('history', 'You', text);
    line('history', role, answer);
    context = (context + '\nQuestion: ' + text + '\nAdvice: ' + answer).slice(-2200);
    if (el('question').value.trim() === text) el('question').value = '';
    el('speak').disabled = !options.voice;
    notice('');
  } catch (err) {
    notice(err.message);
  } finally {
    controls.forEach((i) => (el(i).disabled = false));
  }
};
el('speak').onclick = async () => {
  if (local.getAudioTracks().length) return notice('Mute your mic before playing private advice.');
  el('speak').disabled = true;
  try {
    const blob = await (await post('speak', answer, 'text/plain')).blob();
    if (voiceUrl) URL.revokeObjectURL(voiceUrl);
    el('voice').src = voiceUrl = URL.createObjectURL(blob);
    el('voice').hidden = false;
    await el('voice').play();
  } catch (err) {
    notice(err.message);
  } finally {
    el('speak').disabled = !answer;
  }
};
el('dictate').onclick = async () => {
  if (rec) {
    rec.stop();
    return;
  }
  if (ws) return notice('Leave the call before dictating privately.');
  let stream;
  el('dictate').disabled = true;
  try {
    const mimeType = ['audio/webm', 'audio/mp4'].find((t) => MediaRecorder.isTypeSupported(t));
    if (!mimeType) throw Error('Use text on this device.');
    stream = await navigator.mediaDevices.getUserMedia({ audio: true });
    if (ws) throw Error('Leave the call before dictating.');
    const chunks = [];
    const recorder = (rec = new MediaRecorder(stream, { mimeType }));
    recorder.ondataavailable = (e) => chunks.push(e.data);
    const timer = setTimeout(() => {
      if (recorder.state === 'recording') recorder.stop();
    }, 25000);
    recorder.onstop = async () => {
      clearTimeout(timer);
      stream.getTracks().forEach((t) => t.stop());
      rec = null;
      el('dictate').textContent = 'Dictate';
      el('dictate').disabled = true;
      if (!recorder.ondataavailable) return;
      try {
        const result = await (await post('listen', new Blob(chunks, { type: mimeType }), mimeType)).json();
        el('question').value = result.text.slice(0, 2000);
        notice('Review the transcript before asking.');
      } catch (err) {
        notice(err.message);
      } finally {
        el('dictate').disabled = false;
      }
    };
    recorder.start();
    el('dictate').textContent = 'Stop and transcribe';
    notice('Recording for up to 25 seconds.');
  } catch (err) {
    rec = null;
    stream?.getTracks().forEach((t) => t.stop());
    notice(err.message);
  } finally {
    el('dictate').disabled = false;
  }
};
window.addEventListener('pagehide', () => {
  leave();
  if (rec) {
    rec.ondataavailable = null;
    rec.stream.getTracks().forEach((t) => t.stop());
  }
});
