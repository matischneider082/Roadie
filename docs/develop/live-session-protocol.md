# Live sessions: the protocol

People join the song that is open on the host's computer. Only notes and changes travel, never sound. The guide explains [what it is like to use](../guide/live-sessions.md).

![The host's computer holds the song and exchanges notes with two guests](../../site/pictures/session.svg)

## Parts

| Part | Where | What it does |
|---|---|---|
| `rh-jam` | [`crates/rh-jam`](../../crates/rh-jam) | Messages, people, rights, limits, clocks. No network, no clock, no randomness of its own |
| Host | `apps/native/src/host/jam` | A small web server: the page for guests, a WebSocket, and the tunnel |
| Guest | `apps/web/src/core/jam` | A studio whose session lives on another computer |

## One truth

The host's session is the only one that counts. A guest sends wishes, which are the same `Action`s an interface sends. The host checks each, carries it out, and tells everybody what changed, in the same order for all. A guest never changes its own copy first.

## Messages

JSON text over a WebSocket, one message each. The types are in [`crates/rh-jam/src/messages.rs`](../../crates/rh-jam/src/messages.rs).

| From the guest | What it is |
|---|---|
| `hello` | The secret from the link, a name, and a ticket when coming back. Always first |
| `wish` | An action, with a number. Answered by `answer` with the same number |
| `notes` | What the guest played, where in the song they heard it, and which run of the song that was |
| `ping` | For comparing clocks, with what was found out so far |
| `makesSound` | Whether this browser makes sound itself |
| `leave` | Going, on purpose |

| From the host | What it is |
|---|---|
| `waiting` | The link is right. Now a person has to say yes |
| `welcome` | In: the whole song, everybody who is there, the transport, and a ticket |
| `players` | The whole list again, after any change in it |
| `answer` | What became of a wish, with the reason in plain words if it was refused |
| `change` | A change of the song: commands for the engine and edits for the copy. Counted, so a gap is noticed |
| `transport` | The song started, stopped or jumped |
| `notes`, `silence` | Somebody else played, or is gone |
| `pong` | The answer to `ping` with the host's two times |
| `closed` | The last message, with the reason, and whether coming back is worth trying |

`PROTOCOL` counts up when a message changes in a way that an older page would misread. The host turns such a page away and says so.

## Time

Guests compare clocks by sending four timestamps back and forth, and trust the exchanges that took the shortest. From that, every computer knows where the song is at this moment, and plays it itself. The host announces where the song is being *heard*, with the delay of its own speakers taken off, so that a guest in the same room is in step with them.

Small differences are closed by playing up to 0.8 % faster or slower for a moment. A jump would throw away the notes that wait for the next round, so only gaps over 60 ms do that.

A note carries the place in the song where its player heard it. It is recorded there, whatever the connection did. Others hear it in one of two ways:

- **Right away**, when both are within about 30 ms of each other.
- **One loop later**, while the cycle runs. It then sounds at exactly the right place, one round on.

This is decided for each pair of players, unless the host has chosen one way for all. A note ends the way it began.

### Notes that come late

`run` in `notes` counts the starts, stops and jumps of the song. It says which run the player was hearing, and the host compares:

| The note is from | What happens |
|---|---|
| the run that goes on now | Recorded where it was played |
| the run that ended up to 5 seconds ago | Recorded where it was played. What was played after the stop is heard and not recorded |
| any other run, or a page that sends no `run` while the song has moved on | Heard, but never part of a take |

When the host's computer is too busy for a moment and its sound stumbles, the song is suddenly somewhere else by up to a quarter of a second. That is announced like a jump but does not begin a new run, so notes on their way are still recorded.

Without this, a note that was on its way when the host pressed Stop would land at the start of the take, because that is where the song has gone back to. The first beat has its own rule: a guest in the room who plays it before their page knows that the song has started is still recorded, for a quarter of a second.

## The way through the host

A guest's note goes from the network thread straight to the engine and to the other guests, without waiting for the interface to draw. `EngineCmd::Guest` plays it, and `EngineEvent::Guest` reports it back, so that the session can record it on that player's track.

Coming in is not a step to undo. The guest's new track is put into every earlier and later version of the song, so the host can undo what was done before they came. What a guest changed can be undone too, and the label says who it was.

## Safety

Read this before you change anything here. Everything that arrives is from a stranger until it has been checked: size, rate, shape, ranges and rights, in that order.

- Nothing listens before the host starts a session, or after it ends.
- The secret has 128 random bits and is new for each session. It is carried after the `#` of the link, which browsers do not send to web servers. It is compared in the same time whatever it is, and never written to a log.
- A wrong secret is answered slowly, and after a few tries not at all.
- Nobody comes in without the host's yes. A ticket opens the door again for ten minutes after a lost connection, but only from the network address it was given to. From another one the host is asked again. The page keeps the ticket until the tab is closed, and does not keep the secret at all.
- `grant` in [`rights.rs`](../../crates/rh-jam/src/rights.rs) is the only way for a wish to reach the session. It refuses everything it does not know. The guest's page also hides what is not allowed, but that is a kindness, not a protection. Muting somebody refuses their wishes as well as their notes. A new `Action` is the host's alone until `touches` in the same file says otherwise.
- A session has at most eight people, a message at most 256 KB, and a song a limited number of blocks and notes.
- The web server lists its files once, when the session starts. An address from outside never becomes a path.
- **Same Wi-Fi** is plain http in the home network, and the app says so. Somebody else in that network can read the secret and the tickets on their way, and with either of them only knock. What stays possible is what no ticket can prevent without encryption: whoever takes over a guest's address, or changes what travels, can do what that guest may.
- **Anywhere** uses a quick tunnel by Cloudflare. The app asks first. On Windows it then fetches the official `cloudflared`, runs it only if Cloudflare signed it, and renews its own copy when that is a month old. On macOS and Linux it uses the one the player has installed. The server listens on `127.0.0.1` alone. A new address is shown only when it works from outside, because whoever opens it too early is refused for up to a minute more: see [`reach.rs`](../../apps/native/src/host/jam/reach.rs).
- Every reply carries a policy that lets the page load its own files and connect to the session, and nothing else.

## What has not been tried

All of this has run on one computer: in a simulator with delay, jitter and hostile guests, over real WebSockets, and with real browsers. In each of these a host and seven guests play, are cut off and come back; [Tests](tests.md#eight-people-in-real-browsers) says how the browsers are run. They are Chromium, Firefox and WebKit as Playwright builds them, which is not Safari on an iPhone. A home network, the real tunnel, real phones, Safari and a real guitar in a guest's browser are still to come. To look at it without a second computer:

```
ROADIE_SERVE=300 cargo test -p roadie a_session_for_a_browser -- --ignored --nocapture
```

It prints a link on this computer and lets in everybody who opens it, for 300 seconds. Build the browser version first, because that is the page guests get.

Found a hole? Please follow the [security policy](https://github.com/matischneider082/Roadie/security/policy) rather than opening an issue.
