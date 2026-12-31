/** Drive the actual Studio, Rust session, worklet and browser persistence through the tab protocol. */
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import * as brains from '../src/core/ai/brain';
import { LivePlayer } from '../src/core/live';
import { Studio } from '../src/core/studio';
import { FakeContext, fakeBrowser, settle } from './support/browser';
import { coreModule } from './support/core';

// Keep the real Studio across calls within each isolated browser test.
let studio: Studio;
const project = 'web-' + 'a'.repeat(24);

class Socket {
  // Expose the newest connection so reconnect tests send to the right tab.
  static last: Socket;
  static OPEN = 1;
  readyState = Socket.OPEN;
  onmessage!: (message: { data: string }) => Promise<void>;
  onclose!: () => void;
  sent: string[] = [];

  // Check the listener address before the fake accepts commands.
  constructor(url: URL) {
    expect(url.href).toBe('wss://example.test/live');
    Socket.last = this;
  }
  // Record replies so tests can detect an unexpected acknowledgement.
  send(data: string) { this.sent.push(data); }
  // Notify the player immediately so tests see the closed state.
  close() { this.readyState = 3; this.onclose(); }
  // Serialise normal requests to exercise the real frame decoder.
  receive(message: object) { return this.onmessage({ data: JSON.stringify(message) }); }
}

// Match each reply to the socket that issued the command.
async function call(op: string, args: object = {}) {
  const socket = Socket.last;
  const index = socket.sent.length;
  const base = ['get', 'read'].includes(op) ? {} : { revision: studio.view.revision };
  await socket.receive({ id: 'request', op, expires: Date.now() + 10000, ...base, ...args });
  const reply = JSON.parse(socket.sent[index]!);
  expect(reply.id).toBe('request');
  return reply;
}

beforeEach(async () => {
  fakeBrowser();
  vi.stubGlobal('WebSocket', Socket);
  vi.stubGlobal('location', new URL('https://example.test/app/'));
  vi.spyOn(brains, 'workerBrain').mockImplementation(brains.localBrain);
  studio = await Studio.create();
  expect(studio.live?.state.status).toBe('off');
  studio.live!.connect();
  await Socket.last.receive({ project, now: Date.now() });
  expect(studio.live!.state).toEqual({ status: 'live', project });
});
afterEach(async () => {
  await studio.dispose();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

test('tab notes, macro and mix change the open song, with one history step and no stolen instrument', async () => {
  const old = studio.view.armed;
  const created = await call('add', {
    name: 'Picked', sound: 'soft-electric', notes: [{ bar: 1, beat: 1, note: 'E4', length: 1, velocity: 75 }], strings: [1],
  });
  expect(created.error).toBeUndefined();
  const track = created.data.tracks.at(-1).track;
  expect(studio.view.armed).toBe(old);
  expect(studio.view.project.tracks.at(-1)?.regions[0]?.notes[0]?.string).toBe(1);
  const before = studio.view.project;
  const changed = await call('edit', { track, change: { macros: { tone: 14 } }, pan: 30, name: 'Left hand' });
  expect(changed.error).toBeUndefined();
  expect(changed.data.revision).toBe(created.data.revision + 1);
  expect(changed.data.tracks.at(-1).pan).toBe(30);
  expect(studio.view.undoLabel).toContain('MCP');
  const read = await call('read', { track, start: 1, bars: 1 });
  expect(read.data.settings.macros.tone).toBe(14);
  expect((await call('undo')).data.can_undo).toBe(false);
  expect(studio.view.project).toEqual(before);
  expect((await call('undo')).error).toContain('No uninterrupted');
  const id = read.data.bars[0].notes[0][0];
  expect((await call('notes', { track, changes: [{ id, velocity: 98 }] })).error).toBeUndefined();
  expect(studio.view.project.tracks.at(-1)?.regions[0]?.notes[0]?.vel).toBe(98);
  await studio.dispose();
  studio = await Studio.create();
  expect(studio.view.project.tracks.at(-1)?.name).toBe('Picked');
  expect(studio.live!.state.status).toBe('off');
});

test('sees local changes, refuses stale edits, expired commands and access across songs', async () => {
  const { data } = await call('tempo', { bpm: 92 });
  studio.dispatch({ type: 'setTempo', bpm: 118 });
  expect((await call('get')).data).toMatchObject({ bpm: 118, can_undo: false });
  expect((await call('tempo', { bpm: 75, revision: data.revision })).error).toContain('changed');
  expect((await call('undo')).error).toContain('No uninterrupted');
  expect((await call('tempo', { bpm: 75, expires: 0 })).error).toContain('expired');
  expect((await call('new', { name: 'Replacement', bpm: 90 })).error).toBeTruthy();
  expect(studio.view.project.tempo).toBe(118);
  await studio.replaceSong({ type: 'newProject', template: 'empty' });
  expect(Socket.last.readyState).toBe(3);
  expect(studio.live!.state.status).toBe('off');
});

test('an intervening manual edit wins even while the sound is being measured', async () => {
  const track = studio.view.armed;
  const pending = call('edit', { track, change: { macros: { drive: 74 } }, volume: 11 });
  studio.dispatch({ type: 'setTempo', bpm: 111 });
  expect((await pending).error).toContain('changed');
  expect((await call('get')).data.tracks[0].volume).not.toBe(11);
  window.dispatchEvent(new Event('pagehide'));
  expect(Socket.last.readyState).toBe(3);
});

test('controls the worklet, keeps play/stop idempotent and blocks writes during a take', async () => {
  expect((await call('transport', { action: 'play' })).error).toContain('Start sound');
  await studio.start();
  await settle();
  const added = await call('add', {
    name: 'Arp', sound: 'soft-electric', notes: [{ bar: 1, beat: 1, note: 'A4', length: 2, velocity: 90 }],
  });
  const track = added.data.tracks.at(-1).track;
  expect((await call('transport', { action: 'arm', track })).data.live.armed).toBe(track);
  expect((await call('transport', { action: 'demo' })).data.live.demo).toBe(true);
  expect((await call('transport', { action: 'stop' })).data.live.demo).toBe(false);
  for (const action of ['play', 'play']) expect((await call('transport', { action })).data.live.transport).toBe('playing');
  expect(await FakeContext.last.render(0.2)).toBeGreaterThan(0.001);
  expect((await call('get')).data.live.tick).toBeGreaterThan(0);
  for (const action of ['stop', 'stop']) expect((await call('transport', { action })).data.live.transport).toBe('stopped');
  studio.dispatch({ type: 'toggleRecord' });
  expect((await call('tempo', { bpm: 81 })).error).toContain('recording');
  expect((await call('transport', { action: 'stop' })).error).toContain('recording');
});

test('disconnect revokes an edit still awaiting sound measurement, and does not reconnect', async () => {
  const before = studio.view.project;
  const pending = Socket.last.receive({
    id: 'late', op: 'edit', expires: Date.now() + 10000, revision: studio.view.revision,
    track: studio.view.armed, change: { macros: { tone: 11 } },
  });
  studio.live!.disconnect();
  await pending;
  expect(studio.view.project).toBe(before);
  expect(Socket.last.sent).toHaveLength(0);
  expect(studio.live!.state.status).toBe('off');
});

// Check both connection phases so invalid input can neither enable a tab nor change its song.
test.each(['{', 'null', '[]', '{"id":"test","op":"get"}', '{"id":"test","expires":1}'])('malformed frame %s ends live access', async (data) => {
  const before = studio.view.project;
  await Socket.last.onmessage({ data });
  expect(studio.live!.state.status).toBe('lost');
  expect(Socket.last.readyState).toBe(3);
  expect(Socket.last.sent).toEqual([]);
  expect(studio.view.project).toBe(before);

  studio.live!.connect();
  await Socket.last.onmessage({ data });
  expect(studio.live!.state.status).toBe('lost');
  expect(Socket.last.readyState).toBe(3);
});

// Count UTF-8 bytes so a shorter string cannot exceed the relay’s frame limit.
test('an oversized live edit is rejected before dispatch', async () => {
  const before = studio.view.project;
  await Socket.last.receive({
    id: 'é'.repeat(256 * 1024), op: 'tempo', bpm: 72, revision: studio.view.revision, expires: Date.now() + 10000,
  });
  expect(studio.view.project).toBe(before);
  expect(studio.live!.state.status).toBe('lost');
  expect(Socket.last.sent).toEqual([]);
});

// Even a well-formed edit needs a call id so the server can correlate its result.
test('an edit without a request id is never applied', async () => {
  const before = studio.view.project;
  await Socket.last.receive({ op: 'tempo', bpm: 72, revision: studio.view.revision, expires: Date.now() + 10000 });
  expect(studio.view.project).toBe(before);
  expect(studio.live!.state.status).toBe('lost');
  expect(Socket.last.sent).toEqual([]);
});

// Reconnecting must not carry over undo permissions from a previous server session.
test('server loss is visible and a new connection cannot undo a prior session', async () => {
  const added = await call('add', { name: 'New part', sound: 'soft-electric' });
  expect(added.data.tracks.at(-1).name).toBe('New part');
  expect(added.data.can_undo).toBe(true);
  Socket.last.close();
  expect(studio.live!.state.status).toBe('lost');
  studio.live!.connect();
  await Socket.last.receive({ project: 'web-' + 'b'.repeat(24), now: Date.now() });
  expect((await call('get')).data.can_undo).toBe(false);
  expect((await call('undo')).error).toContain('No uninterrupted');
});

test('live MCP and practice are mutually exclusive and never mutate or audition during a run', async () => {
  await studio.start();
  await settle();
  expect(() => studio.practice!.begin(undefined, null, () => {})).toThrow(/live session/i);

  studio.live!.disconnect();
  const leave = studio.practice!.begin(undefined, null, () => {});
  const beforeSocket = Socket.last;
  studio.live!.connect();
  expect(Socket.last).toBe(beforeSocket);
  expect(studio.live!.state.status).toBe('off');

  studio.playDemo();
  expect(studio.demoIsPlaying).toBe(false);

  // Even a pre-existing connected LivePlayer socket refuses mutating or transport calls while practising.
  let practising = false;
  const apply = vi.fn();
  const guarded = new LivePlayer(studio, coreModule, () => {
    throw new Error('session should not be read during practice check');
  }, apply, () => {}, () => practising);
  guarded.connect();
  const guardedSocket = Socket.last;
  await guardedSocket.receive({ project: 'web-' + 'c'.repeat(24), now: Date.now() });
  expect(guarded.state.status).toBe('live');

  practising = true;
  const beforeProject = studio.view.project;
  for (const [op, args] of [['tempo', { bpm: 95 }], ['transport', { action: 'demo' }]] as const) {
    const index = guardedSocket.sent.length;
    await guardedSocket.receive({ id: op, op, expires: Date.now() + 10000, revision: studio.view.revision, ...args });
    expect(JSON.parse(guardedSocket.sent[index]!).error).toContain('practising');
  }
  expect(apply).not.toHaveBeenCalled();
  expect(studio.demoIsPlaying).toBe(false);
  expect(studio.view.project).toBe(beforeProject);
  practising = false;
  guarded.disconnect();

  leave();
  studio.live!.connect();
  expect(studio.live!.state.status).toBe('connecting');
});
