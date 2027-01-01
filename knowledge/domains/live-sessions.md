---
type: Contract
title: "Live Sessions and Companion Controllers"
description: "Host/guest live-session protocol, role permissions, timing sync, the host's panel and Companion Controller mode."
tags: [live-sessions, protocol, security, timing, controller]
generated: { by: "claude-code/claude-opus-5-6", at: "2026-12-31T20:45:17Z" }
sources:
  - { id: "jam-lib", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-jam/src/lib.rs", title: "rh-jam Overview" }
  - { id: "messages", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-jam/src/messages.rs", title: "Live Session Wire Messages" }
  - { id: "rights", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-jam/src/rights.rs", title: "Live Session Rights" }
  - { id: "door", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-jam/src/host/door.rs", title: "Connections, Knocks and Budgets" }
  - { id: "jam-host", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-jam/src/host/mod.rs", title: "Live Session Host" }
  - { id: "secret", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-jam/src/secret.rs", title: "Session Secrets and Tickets" }
  - { id: "song", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-jam/src/song.rs", title: "GuestView and Shared Song" }
  - { id: "transport", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-jam/src/transport.rs", title: "Live Session Transport" }
  - { id: "clock", resource: "https://github.com/matischneider082/Roadie/blob/main/crates/rh-jam/src/clock.rs", title: "Shared Clock and Pace" }
  - { id: "web-follower", resource: "https://github.com/matischneider082/Roadie/blob/main/apps/web/src/core/jam/follower.ts", title: "Browser Playhead Follower" }
  - { id: "web-wishes", resource: "https://github.com/matischneider082/Roadie/blob/main/apps/web/src/core/jam/wishes.ts", title: "Browser Guest Wishes" }
  - { id: "web-address", resource: "../../apps/web/src/core/jam/address.ts", title: "The Way In and Back for a Guest" }
  - { id: "dark-screen", resource: "../../apps/web/src/ui/controller/DarkScreen.tsx", title: "A Screen That May Go Dark" }
  - { id: "native-jam", resource: "https://github.com/matischneider082/Roadie/blob/main/apps/native/src/host/jam/mod.rs", title: "Desktop Live Session Network" }
  - { id: "native-panel", resource: "../../apps/native/src/ui/jam/mod.rs", title: "Desktop Session Panel" }
  - { id: "protocol-doc", resource: "https://github.com/matischneider082/Roadie/blob/main/docs/develop/live-session-protocol.md", title: "Live Sessions Protocol Guide" }
---

# Live Sessions and Companion Controllers

Guests join the song that is open on the host's computer. Notes and edits travel; rendered audio never does[^protocol-doc]. `rh-jam` holds the rules without network, clock or randomness[^jam-lib], `apps/native/src/host/jam` is the server[^native-jam], and `apps/web/src/core/jam` is the guest, written separately in TypeScript.

## The host decides

- A guest sends a `wish` with an ordinary `Action`. The host checks it, applies it, answers with the same `id`, and sends the resulting `change` to everybody in the same order[^messages].
- `Change::seq` counts up by one. After a gap, the guest reconnects with its ticket[^messages].
- **One exception to waiting:** the browser shows and sounds `setMacro`, `setMix` and `setSound` at once, on a guest's own track or on a track a controller may drive. It goes back if the host refuses or stays silent[^web-wishes]. Everything else waits for the host.

## Messages

JSON text, one message per WebSocket frame. `PROTOCOL` is 1; raise it when an older page would misread a message[^messages].

- **Guest to host:** `hello` (first, once), `wish`, `notes`, `ping`, `makesSound`, `leave`.
- **Host to guest:** `waiting`, `welcome`, `players`, `answer`, `change`, `transport`, `notes`, `silence`, `pong`, `closed`.

`GuestView` is all a guest sees of the host besides the song: undo state, the take in progress, the `armed` track and whether the `tuner` is open. Own sounds, input settings, learned pedals and notices stay with the host[^song].

## Rights

`grant` in `rights.rs` is the only way from a wish into the host's session[^rights].

| `Rights` | May do |
|---|---|
| `Listen` | Nothing but listen |
| `Control` | Transport, recording, Capture, tempo, cycle, click, undo and redo, tuner, arming, and rig edits on existing tracks; owns no track and makes no sound |
| `Play` (default) | Edit its own track; start and stop only if the host allows it for everyone |
| `Change` | Edit any track and the song, but not delete a track somebody plays on |

- An `Action` nobody has classified is `Touches::Host` and refused. That includes `TidyTrack`, `EditNotes`, `AddPart` and `SetTrack`, which only the host's own AI app may use[^rights].
- Copying, pasting, group edits and everything about sections are the host's too. There is one clipboard, and most of these touch every track. Guests edit region by region and do not see sections, although `project.sections` reaches their page[^rights].
- `Control` has its own list, `control_target`. A new pedalboard or transport action has to be added there, or controllers cannot use it.
- `Control` sits between `Listen` and `Play` in the enum's order, but is not a step up from `Listen` to `Play`. Ask `plays_notes` or `can_change_song` instead of comparing.
- `Play` cannot solo a track, because that silences everybody else[^rights].
- Muting stops both notes and wishes[^protocol-doc].

## Hostile until checked

`Host::receive` checks size, rate, shape, ranges and rights, in that order[^jam-lib]. Keep the order.

| Limit | Value |
|---|---|
| People, host included | 8[^messages] |
| Message, and the first `hello` | 256 KiB[^jam-host], 4096 bytes[^door] |
| Messages, wishes and note starts per second, sustained | 400, 40 and 100; bursts of twice that[^door] |
| Notes and regions in a song | 60,000 and 2,000[^rights] |
| Bend and expression points per note, per song | 10,000 and 200,000[^rights] |
| Seat kept after a lost connection | 10 minutes[^jam-host] |

- The secret is 128 fresh random bits after the `#` of the link and is compared in constant time[^secret]. Wrong ones are answered slowly, and soon not at all[^door]. The guest's page takes it out of the address at once and keeps it in memory only, never in any storage. When Roadie itself loads the page anew, the link stands in the address again for that moment. Once the guest is let in, there is only the ticket, in `sessionStorage`[^web-address].
- Everybody new needs the host's yes. A reconnect ticket opens the door only from the address it was given to; from elsewhere it is one more knock[^door].
- `Hidden` and `Secret` print as dots, so a debug line cannot leak them[^messages]. Never log a raw `hello` or `welcome`.
- Nothing listens until a link is open. **Same Wi-Fi** uses the home-network address over plain HTTP; **Anywhere** listens on this computer only, behind `cloudflared`[^native-jam].

## Time

- Four-timestamp pings estimate offset and delay[^protocol-doc]. The browser closes gaps under 60 ms by playing at most 0.8% faster or slower and jumps larger ones. Jumping loses notes that wait for the next loop[^web-follower].
- Every note carries the tick its player heard, so the network cannot shift a recording[^messages].
- Notes from others sound right away up to 30 ms of delay, otherwise one loop later while Cycle runs. The switch back and forth is deliberately sluggish[^clock].
- `JamTransport::run` tells late notes from new ones. Notes of an earlier run count for up to 5 seconds, and a downbeat may be 250 ms early. A stumble of up to 250 ms keeps the same run[^transport].

## The host's panel (desktop app)

- The host's name comes first, then the two ways to invite. `missing.rs` leads to Cloudflare's program in three steps, where Roadie does not fetch it by itself.
- A link is a code to scan and a button to copy it, and the address is not shown. The switch `Controller` stands above the code, and below the code whom it is for.
- `people.rs` says what a slow connection means for the music, and `news.rs` keeps the last ten things that guests did to the song.
- The pages look at `Seen` and hand back a `Deed`, which is carried out once everything is drawn[^native-panel].

## Companion Controller

`hello.controller` marks a phone or tablet as a pedalboard. The knock carries no sound, the seat gets `Rights::Control`, no track is made and the device stays silent. Coming back never raises a seat to controller[^door]. `ControllerView` has three decks, **Pedals**, **Shortcuts** and **XY pad**, and also works alone in the browser app (see [Interface Rules and Workspace Layout](./interface-and-layout.md)). Over **Same Wi-Fi** no browser keeps the screen on, because the address is plain HTTP. The controller says so until `Got it`[^dark-screen].

## Change it safely

1. Edit `messages.rs`, then the hand-written checks in `apps/web/src/core/jam/messages.ts`. Export the types as [Crate Graph and Core Architecture](../architecture/crate-graph.md) describes.
2. If an older page would misread the result, raise `PROTOCOL` in both files; the browser has its own copy.
3. Run `cargo test -p rh-jam`, which simulates delay, jitter and hostile guests, then `npm run test:guests` in `apps/web` (see [Verification and CI Playbook](../workflows/verification-and-ci.md)).

[^jam-lib]: rh-jam Overview
[^messages]: Live Session Wire Messages
[^rights]: Live Session Rights
[^door]: Connections, Knocks and Budgets
[^jam-host]: Live Session Host
[^secret]: Session Secrets and Tickets
[^song]: GuestView and Shared Song
[^transport]: Live Session Transport
[^clock]: Shared Clock and Pace
[^web-follower]: Browser Playhead Follower
[^web-wishes]: Browser Guest Wishes
[^web-address]: The Way In and Back for a Guest
[^dark-screen]: A Screen That May Go Dark
[^native-jam]: Desktop Live Session Network
[^native-panel]: Desktop Session Panel
[^protocol-doc]: Live Sessions Protocol Guide
