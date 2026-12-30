/** An opted-in tab answers individual MCP calls. Its Studio remains the only owner of the song. */
import { workerBrain, type Brain } from './ai/brain';
import type { Action } from './model';
import type { SessionCore } from './session';
import type { Studio } from './studio';

// Match the relay’s UTF-8 limit before parsing incoming WebSocket text.
const MAX_FRAME_BYTES = 512 * 1024;

type State = { status: 'off' | 'connecting' | 'lost' } | { status: 'live'; project: string };
interface Call {
  id: string;
  expires: number;
  op: string;
  revision?: number;
  action?: string;
  track?: number;
}

export class LivePlayer {
  state: State = { status: 'off' };
  #socket?: WebSocket;
  #brain?: Brain;
  #undoRevision?: number;
  #offset = 0;

  constructor(
    private studio: Studio,
    private module: WebAssembly.Module,
    private session: () => SessionCore,
    private apply: (actions: Action[]) => void,
    private changed: () => void,
    private practising: () => boolean = () => false,
  ) {}

  /** Open the opt-in `/live` WebSocket unless already connected or a practice run owns the engine. */
  connect(): void {
    if (this.#socket || this.practising()) return;
    // Keep the opt-in connection on the player's own origin.
    const url = new URL('/live', location.href);
    url.protocol = location.protocol === 'https:' ? 'wss:' : 'ws:';
    const socket = new WebSocket(url);
    this.#socket = socket;
    this.state = { status: 'connecting' };
    this.changed();
    // Ignore late events from a tab connection that has since been replaced.
    socket.onclose = () => {
      if (socket === this.#socket) this.#end('lost');
    };
    // Refuse malformed frames so every edit can be matched to a reply.
    socket.onmessage = async ({ data }) => {
      if (this.#socket !== socket) return;
      if (typeof data !== 'string' || data.length > MAX_FRAME_BYTES || new Blob([data]).size > MAX_FRAME_BYTES) {
        return this.#end('lost');
      }
      // A broken frame ends this connection without applying a partial request.
      let message;
      try {
        message = JSON.parse(data);
      } catch {
        return this.#end('lost');
      }
      if (this.state.status === 'connecting') {
        if (typeof message?.project !== 'string' || !/^web-[a-f0-9]{24}$/.test(message.project) ||
            !Number.isFinite(message.now)) {
          return this.#end('lost');
        }
        this.#offset = message.now - Date.now();
        this.state = { status: 'live', project: message.project };
        this.changed();
        return;
      }
      if (typeof message?.id !== 'string' || !message.id || typeof message.op !== 'string' ||
          !message.op || !Number.isFinite(message.expires)) {
        return this.#end('lost');
      }
      // Only the socket that issued this request may receive the result.
      const send = (reply: object) => {
        if (this.#socket === socket && socket.readyState === WebSocket.OPEN) {
          socket.send(JSON.stringify({ id: message.id, ...reply }));
        }
      };
      try {
        send({ data: await this.#answer(socket, message) });
      } catch (error) {
        send({ error: error instanceof Error ? error.message : 'Web player could not complete this request.' });
      }
    };
  }

  disconnect = (): void => this.#end('off');

  #end(status: 'off' | 'lost'): void {
    if (!this.#socket && this.state.status === status) return;
    const socket = this.#socket;
    this.#socket = undefined;
    socket?.close();
    this.#brain?.dispose();
    this.#brain = undefined;
    this.#undoRevision = undefined;
    this.state = { status };
    this.changed();
  }

  /** Re-verify socket identity, expiry, revision, practice, and recording state around async edits. */
  #check(socket: WebSocket, call: Call): void {
    if (this.#socket !== socket || socket.readyState !== WebSocket.OPEN ||
        Date.now() + this.#offset >= call.expires) {
      throw new Error('The live request expired. Read get_project again.');
    }
    if (call.op === 'read' || call.op === 'get') return;
    if (call.revision !== this.studio.view.revision) throw new Error('Song changed. Read get_project again.');
    if (this.practising()) throw new Error('Finish practising in the web player first.');
    if (this.session().transport().recording) throw new Error('Finish recording in the web player first.');
  }

  // Answer in the current session so the browser keeps control of each change.
  async #answer(socket: WebSocket, call: Call) {
    this.#check(socket, call);
    // Strip the relay fields before Rust validates the musical operation.
    const { id: _id, expires: _expires, revision, ...operation } = call;
    const studio = this.studio;
    if (operation.op === 'get') return this.#summary();
    if (operation.op === 'transport') {
      this.#transport(operation);
      return this.#summary();
    }
    if (operation.op === 'undo') {
      if (!this.#canUndo()) throw new Error('No uninterrupted MCP edit to undo in this tab.');
      studio.dispatch({ type: 'undo' });
      this.#undoRevision = undefined;
    } else {
      // The network never supplies Actions. Rust validates the tool fields and builds them here.
      const plan = this.session().livePlan(operation);
      if ('data' in plan) return { ...plan.data, revision: studio.view.revision };
      if (plan.level) {
        for (const edit of plan.actions) {
          if (edit.type !== 'setSound') continue;
          const brain = this.#brain ??= workerBrain(this.module);
          edit.patch = await brain.withRecordings(await brain.level(edit.patch));
        }
      }
      // The player may have moved a fader, switched songs or revoked permission while measuring.
      this.#check(socket, call);
      this.apply(plan.actions);
      if (studio.view.revision !== revision) this.#undoRevision = studio.view.revision;
    }
    if (studio.view.revision === revision) throw new Error(studio.view.notice || 'No change to this song.');
    return this.#summary(studio.view.notice);
  }

  #transport({ action, track }: Pick<Call, 'action' | 'track'>): void {
    const studio = this.studio;
    if (action === 'arm') {
      if (!track || !studio.view.project.tracks.some((t) => t.id === track)) throw new Error('Unknown track.');
      studio.dispatch({ type: 'armTrack', track });
      return;
    }
    if (studio.audio.state !== 'running') throw new Error('Start sound in the web player first.');
    const playing = this.session().transport().state === 'playing';
    switch (action) {
      case 'play':
      case 'stop':
        studio.stopDemo();
        if (playing !== (action === 'play')) studio.dispatch({ type: 'playStop' });
        break;
      case 'rewind':
        studio.dispatch({ type: 'rewind' });
        break;
      case 'demo':
        if (!studio.view.armed) throw new Error('Arm a track first.');
        studio.playDemo();
        break;
      default:
        throw new Error('Unknown transport action.');
    }
  }

  #canUndo(): boolean {
    const { revision, canUndo } = this.studio.view;
    return canUndo && revision === this.#undoRevision;
  }

  #summary(warning?: string | null) {
    const { project, armed, revision } = this.studio.view;
    const { tick, state, recording } = this.session().transport();
    const { num, den } = project.timeSig;
    return {
      name: project.name, bpm: project.tempo, revision, can_undo: !recording && this.#canUndo(), warnings: warning ? [warning] : [],
      live: {
        armed, transport: state, tick, audio: this.studio.audio.state, meter: num + '/' + den,
        demo: this.studio.demoIsPlaying,
      },
      tracks: project.tracks.map(({ id, name, patch, regions, mix }) => ({
        track: id, name, sound: patch.name, notes: regions.reduce((n, r) => n + r.notes.length, 0),
        volume: Math.round(mix.volume * 100), pan: Math.round(mix.pan * 100), mute: mix.mute, solo: mix.solo,
      })),
    };
  }
}
