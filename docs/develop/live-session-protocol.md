# Live sessions: the protocol

Participants join the song open on the host's computer. Only MIDI performance events and song edits travel over the wire, a few kilobytes per second, never rendered audio. The user guide explains [what a session is like to use](../guide/live-sessions.md).

![The host's computer holds the song and exchanges notes with two guests](../../site/pictures/session.svg)

## Parts

| Part | Where | What it does |
|---|---|---|
| `rh-jam` | [`crates/rh-jam`](../../crates/rh-jam) | Wire messages, roster, rights (including `Rights::Control`), rate limits and clock maths — no network, OS clock or RNG of its own |
| Host | `apps/native/src/host/jam` | Local HTTP server for the guest/controller web bundle, WebSocket endpoint and optional `cloudflared` tunnel |
| Guest / Controller | `apps/web/src/core/jam` | Browser studio client whose authoritative session lives on the host computer |

## One truth

The host's session is authoritative. Guests and companion controllers send `wish` messages carrying standard `Action`s. The host validates each wish, applies it to the session, and broadcasts resulting `change` diffs in one total order to everyone connected. A client waits for that before it changes its own copy. One exception: sliders, mixer and sound of a guest's own track, or of a track that a controller drives, change at once, and go back if the host refuses or does not answer ([`wishes.ts`](../../apps/web/src/core/jam/wishes.ts)).

## Messages

JSON text frames over a WebSocket, one message per frame. Wire structs live in [`crates/rh-jam/src/messages.rs`](../../crates/rh-jam/src/messages.rs), and shared view state in [`crates/rh-jam/src/song.rs`](../../crates/rh-jam/src/song.rs).

| From guest / controller | What it is |
|---|---|
| `hello` | Always first: `protocol`, the link `secret` (taken from after `#`), `name`, preferred `sound`, `makesSound`, an optional reconnect `ticket`, and optional `controller: true` when connecting as a companion controller (`&mode=controller` or **Connect as a controller**) |
| `wish` | A numbered `Action` request (`{ id, action }`), answered with `answer` carrying the same `id` |
| `notes` | Played note/bend/expression events on the player's track, stamped with the song tick heard locally and the transport `run` counter |
| `ping` | Clock-sync probe with the client's steady timestamp and latest measured `LinkReport` |
| `makesSound` | Whether this browser renders local WebAudio output itself |
| `leave` | Explicit disconnect; frees the seat immediately while keeping a player's track for reconnects |

| From the host | What it is |
|---|---|
| `waiting` | Secret accepted; waiting for the host to approve the knock at the door |
| `welcome` | Admitted: full `project`, `GuestView` (`view`), `players` roster, `settings`, `transport`, `seq` and a 10-minute reconnect `ticket` |
| `players` | Complete roster and `JamSettings` whenever anyone joins, leaves, is muted or changes role |
| `answer` | Outcome of a `wish`, including a plain-English `Refusal` when denied |
| `change` | Monotonically numbered (`seq`) engine commands and structural JSON `edits` for `project` and `view` (`GuestView`) |
| `transport` | Transport started, stopped, jumped or periodic position heartbeat |
| `notes`, `silence` | Live notes from another player (`later: true` when scheduled one cycle ahead), or note-off cleanup when someone leaves |
| `pong` | Reply to `ping` carrying the host's arrival (`t1`) and send (`t2`) timestamps |
| `closed` | Final frame before closing the socket, with a plain-English explanation and `comeBack` reconnect hint |

`GuestView` (carried in `welcome.view` and updated incrementally via `change.edits`) exposes the non-project state guests and companion controllers need immediately: `canUndo`, `canRedo`, `undoLabel`, active `recording` preview, **`armed`** (the `TrackId` currently armed on the host's rig) and **`tuner`** (whether the host's tuner overlay is open). Host-private state — saved "My sounds", audio/MIDI hardware settings, learned pedals and notices — stays on the host.

`PROTOCOL` increments whenever a wire change would break older clients; the host rejects mismatched versions cleanly with `ClosedWhy::OtherVersion`.

## Roles and `Rights::Control`

[`Rights`](../../crates/rh-jam/src/rights.rs) defines four seat roles:

| Variant | UI label | Track & audio | Permitted wishes (`grant`) |
|---|---|---|---|
| `Rights::Listen` | `Listen` | No track | None (`Why::Listening`) |
| `Rights::Control` | `Control rig` | No track; silent on device | Companion controller actions (`grant_control`): transport (`PlayStop`, `ToggleRecord`, `RecordOnFirstNote`, `Rewind`, `Seek`, `Panic`), `Capture`, `SetCycle`, `SetMetronome`, `SetTempo`, `Undo`, `Redo`, `RunRemote` (footswitches and sound stepping), `SetTuner`, `SetSoundRow`, `ArmNeighbour`, `ArmTrack`, and rig edits (`SetPreset`, `StepPreset`, `SetMacro`, `SetSound`, `SetMix`) on existing tracks |
| `Rights::Play` | `Play` | Dedicated guest track | Edits on the guest's own track (`Touches::Track(own)`), plus transport when `everyoneTransport` is on |
| `Rights::Change` | `Play and change the song` | Dedicated guest track | Edits across tracks and song structure (`Touches::Song` and `Recording`), except deleting an occupied track or running `Touches::Host` actions |

When `hello.controller` is `true`, the host displays a controller knock prompt and defaults the seat to `Rights::Control` on admission without creating an extra instrument track. The host can also switch any participant to or from **`Control rig`** in the `People` menu.

## Time

Clients estimate clock offset and one-way delay via four-timestamp `ping`/`pong` exchanges, weighting the lowest-RTT samples. Every browser advances playback locally against that shared clock. The host subtracts its own output audio latency when announcing where the song is being *heard*, keeping a guest in the same room aligned with the host's speakers.

Sub-60 ms drift is closed smoothly by slewing playback rate within `±0.8%`; larger jumps seek cleanly so queued cycle notes are preserved whenever possible.

Each played note carries the song tick where its player heard it, so recordings always land on the beat played regardless of network jitter. Other participants hear live notes in one of two modes:

- **Right away**, when one-way delay between the pair is within roughly 30 ms.
- **One loop later**, while `Cycle` is active, scheduling the note on the exact beat one pass later.

`Timing::Auto` chooses per player pair unless the host pins `RightAway` or `OneLoopLater` for everyone. Every note-off follows the same mode as its note-on.

### Notes that arrive after a stop or seek

`notes.run` tracks `JamTransport::run` (incremented on every start, stop or seek) so late packets never land at the rewound playhead:

| Note's `run` | What happens |
|---|---|
| Current active `run` | Recorded at the tick where it was played |
| Previous `run` that ended up to 5 seconds ago | Pre-stop notes are recorded at their played tick; post-stop notes sound live without being recorded |
| Older `run`, or omitted `run` after transport moved on | Audible live, never written into a take |

When an overloaded host's sound stumbles by up to a quarter of a second, the new position is announced at once like a seek but keeps the same `run`, so notes on their way are still recorded.

A 250 ms grace window at beat 1 also captures downbeat notes played by a guest in the room slightly before the start packet reached their browser.

## Fast path through the host

Incoming guest notes move straight from the network task to the audio engine (`EngineCmd::Guest`) and out to other guests without waiting for an egui frame. `EngineEvent::Guest` reports them back so `rh-session` records them onto that guest's track.

Admitting a guest is not an Undo step: their track is spliced across the undo/redo history so the host can still undo earlier edits cleanly. Guest and controller edits record who made them in the undo label.

## Safety

Read this before changing anything in `rh-jam` or `host/jam`. Every incoming frame is untrusted until validated in strict order: byte length, rate limit, JSON schema, numeric bounds and `Rights`.

- No port listens before a session starts or after it ends.
- Each session generates a fresh 128-bit random secret placed in the URL fragment (`#join=...`), which browsers omit from HTTP requests. Secret comparison runs in constant time, and `Hidden` redacts secrets and tickets in `Debug` output.
- Failed secret attempts are rate-limited and eventually dropped.
- Every newcomer requires explicit host approval. Reconnect tickets last 10 minutes and bind to the client's network address; changing address triggers a fresh knock. Guests store the ticket in `sessionStorage` only and clear the URL fragment immediately. The secret stays in the memory of the page. When Roadie itself loads the page anew, it puts the link back into the address for that moment (`apps/web/src/core/reload.ts`).
- `grant` in [`crates/rh-jam/src/rights.rs`](../../crates/rh-jam/src/rights.rs) is the sole gateway from a `wish` into `rh-session`, rejecting unknown or out-of-scope actions by default (`Touches::Host`). Muting a participant blocks both their `notes` and their `wish` messages.
- Hard caps bound every session: at most 8 participants (host included), 256 KB per WebSocket frame, 60,000 notes, 2,000 regions, 10,000 automation points per note and 200,000 points across a song.
- Static web assets are indexed in memory when the session starts; request paths never touch the filesystem dynamically.
- **Same Wi-Fi** serves plain HTTP on the local network (and warns the player): anyone on that Wi-Fi network could observe the link or ticket and knock, or spoof an unencrypted connection on the same LAN. Note that browsers disable Web MIDI on plain HTTP origins except `localhost`, while Companion Controller mode works in full over Same Wi-Fi.
- **Anywhere** runs an HTTPS/WSS quick tunnel via `cloudflared` after explicit user consent (verifying Cloudflare's Authenticode signature on Windows when auto-downloaded, or using the system `cloudflared` on macOS and Linux) while binding the local server strictly to `127.0.0.1`. The invite link appears only once [`reach.rs`](../../apps/native/src/host/jam/reach.rs) confirms external DNS/TLS readiness, which takes about 20 seconds. TLS ends at Cloudflare, which therefore could read the messages and sees the IP addresses of the participants. Free quick tunnels come without an uptime guarantee (SLA): if one resets, Roadie opens another and asks the player to send the new link.
- Every HTTP response sets a strict `Content-Security-Policy` allowing only same-origin assets and the session WebSocket.

All of this has run on one computer only: in a simulator with delay, jitter and hostile guests, over real WebSockets, and with real browsers. In each of these a host and seven guests play, are cut off and come back; [Tests](tests.md#eight-people-in-real-browsers) says how the browsers are run. They are Chromium, Firefox and WebKit as Playwright builds them, which is not Safari on an iPhone.

## Local multi-client harness

```
ROADIE_SERVE=300 cargo test -p roadie a_session_for_a_browser -- --ignored --nocapture
```

Starts a local host on `127.0.0.1` for 300 seconds, prints join URLs, and auto-admits local browsers (build `apps/web` with `npm run build` first so the guest bundle is present).

Found a security issue? Please report it privately via [SECURITY.md](../../SECURITY.md) rather than opening a public issue.
