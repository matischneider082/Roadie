# Live sessions with friends

Invite friends or bandmates into the song open on your computer — or pair your own phone or tablet as a silent stage pedalboard. You start a session in the desktop app, under **Session**. Guests need only a browser and your link. Up to eight participants can be connected at once, host included.

![Your computer holds the song. A phone and a guest’s laptop exchange notes with it](../../site/pictures/session.svg)

> [!IMPORTANT]
> Live sessions have been tested with eight people and with companion controllers, but by programs and on one computer, not yet by a band over a real network. See [What has not been tried](#what-has-not-been-tried) and test with a friend before relying on it for a rehearsal.

## Invite people

Hosting requires the desktop app; the browser app joins sessions (and runs standalone controller mode).

1. Tap **Session** in the second row and enter your name so guests see who is hosting.
2. Choose **Same Wi-Fi** or **Anywhere**. This starts the session and opens the link.
3. To pair a phone or tablet as a stage stomp deck instead of adding a player track, switch on **Controller** (*Phone or tablet as a pedalboard*). The QR code and the copied link change with it, and the switch goes off again when you leave the tab or once a controller has come in.
4. Have guests scan the QR code, or tap **Copy the link** and send it.
5. When someone knocks, a prompt appears in the second row — `"Ana wants to join"` for a player, or `"Stage iPad wants to connect as a controller"` for a controller. Tap **Let in** or **Not now**. Knocks are silent so they never interrupt a take. On **Same Wi-Fi**, a device you turned away can ask again after ten minutes.

| Link | Best for | Audio & MIDI |
|---|---|---|
| **Same Wi-Fi** | Friends in the same room, or your own phone/tablet controller | Sound plays through the host's speakers; guest devices act as silent instruments or stage controllers. On this link the browser cannot keep the screen on, so set the device to stay on first, or use **Anywhere** |
| **Anywhere** | Remote friends, or anyone connecting a USB/Bluetooth MIDI keyboard or guitar to their browser | Each guest's browser renders audio locally for headphones (controllers stay silent) |

Connecting a Web MIDI keyboard or MIDI guitar in a guest browser requires the **Anywhere** link even in the same room, because browsers restrict Web MIDI to HTTPS pages. Both **Same Wi-Fi** and **Anywhere** can stay active simultaneously.

![The session panel in the desktop app: you, Ana, Ben and Zoë with their sounds and connection states, and End session at the bottom](../../site/pictures/session.webp)

While a session is live, **Session** lights up, and counts your guests from the first one on. Its four tabs cover **People**, **Same Wi-Fi**, **Anywhere** and **Settings**.

### The first time you choose Anywhere

Roadie asks confirmation first because **Anywhere** tunnels traffic through Cloudflare.

- **On Windows**, Roadie downloads `cloudflared` (around 60 MB), verifies Cloudflare's digital signature, and refreshes it roughly once a month.
- **On macOS and Linux**, the panel says when `cloudflared` is missing. Tap **Download the program**, open the file and follow its steps, then come back and tap **Try again**. The file for Linux is for Ubuntu, Debian and Mint; elsewhere, install `cloudflared` like your other programs. The **Same Wi-Fi** link works without it.

Opening a tunnel takes roughly 20 seconds while Cloudflare provisions a fresh HTTPS address and Roadie verifies external reachability.

## Join a session — or connect as a controller

1. Open the session link or scan the QR code, and type your name (or device label).
2. Choose **Join as a player** and tap **Join** to play as a musician, or choose **Connect as a controller** (chosen already when the link is for a controller) and tap **Connect** to pair as a stage pedalboard.
3. Wait for the host to let you in.
   - **As a player**: you receive your own track and sound, and a neck or piano keys on the screen. On a phone you have neck or keys, your sounds and where the song is. The [pedalboard](song-tones.md#the-pedalboard), the timeline and the mixer need a tablet or a computer. On **Anywhere** links you can plug in a MIDI guitar or keyboard.
   - **As a controller**: your phone or tablet makes no sound and creates no separate guest track. Once it is let in, it has the role **Control rig** and opens the three-tab stage controller (**Pedals**, **Shortcuts**, **XY pad**) tied directly to the host's armed track, pedalboard, tuner, **Capture** and transport (see [Companion controller mode](record-and-loop.md#companion-controller-mode)).

![The join screen a guest sees first: a small two-valve amp, a name field, the answers Join as a player and Connect as a controller, and Join](../../site/pictures/join.webp)

If a connection drops, the browser reconnects automatically and your slot is held for ten minutes; refreshing the page or knocking again with the same name restores your track. If you refresh the page before you are let in, open the invitation once more.

File operations (opening, saving and exporting songs), song previews, **Roadie → Sound design**, and hardware MIDI-pedal learning always belong exclusively to the host computer. The host's own pedalboard and tuner and **Capture** answer only to a guest with **Control rig**. Players start and stop the song only once **Everybody can start and stop** is on under **Settings**.

## Who may do what

New player guests default to **Play** (and controller knocks request **Control rig**). Tap any participant under **People** to change their role at any time:

| Role | What they can do |
|---|---|
| **Listen** | Hear and watch the song without playing or editing |
| **Play** | Play and shape the sound on their own track |
| **Play and change the song** | Edit blocks, notes and mix settings across all tracks |
| **Control rig** | Drive the host's armed track, pedalboard footswitches, sliders, sounds, **Capture**, tuner and transport without taking a track of their own |
| **Mute** | Silences their notes and blocks edits |
| **Remove** | Disconnects them (on **Same Wi-Fi** they may knock again after ten minutes) |

Under **Settings**, choose default permissions for new guests and whether all players can start and stop playback. **End session** closes both links immediately while keeping every recorded guest track in your project.

## Playing in time from far away

Only compact note and control messages travel (a few kilobytes per second), never audio streams. On **Anywhere** links each browser synthesises audio locally in lockstep with the project clock, using one of two latency modes:

- **Right away**: incoming notes play immediately as they arrive — ideal within the same house or city.
- **One loop later**: while **Cycle** is running, remote notes play on the next loop pass, locked cleanly to the beat regardless of distance.

Roadie picks automatically per player pair based on round-trip time, or you can force one mode for everyone under **Settings → You hear each other**. Recorded notes always land at the beat position where their player played them, including notes still in transit for up to five seconds after pressing Stop.

## Is it safe

- No network port listens before you start a session, or after you click **End session**.
- Every session generates a fresh cryptographic secret in its URL, and every visitor still requires your explicit **Let in**.
- Guests and controllers can only dispatch validated session actions — never file paths, API keys, system settings or audio inputs.

> [!WARNING]
> **Same Wi-Fi** traffic is plain HTTP on your local LAN. Someone else on the same Wi-Fi network could inspect or tamper with messages, or read the invite URL and knock under any name. Only admit people and devices you expect, and use **Same Wi-Fi** on trusted home or studio networks rather than public cafés.

**Anywhere** links use TLS encryption between each device and Cloudflare; Cloudflare terminates the tunnel and can observe session traffic metadata and participant IP addresses.

## Limits

- Up to eight connected participants, host included.
- The host computer must stay awake with the desktop app open.
- Free Cloudflare quick tunnels carry no uptime SLA; if a tunnel resets, Roadie provisions a new URL and alerts you to share the updated link.
- Because only MIDI/control events travel, [live real-guitar audio input](real-guitar.md) is heard only on the host computer, and voice chat is separate (use a voice call alongside headphones).

## What has not been tried

Tests on one computer run a host with seven guests at once, in Chromium, Firefox and WebKit, the engine of Safari. Some of them have the size and the touch screen of a phone. They knock, play together, are recorded, lose the connection, come back, reload the page and leave.

A program that has the size of a phone is not a phone, and WebKit on a test computer is not Safari on an iPhone. These have not been tried:

- the Same Wi-Fi link between two devices, with a home router and its firewall in between
- the Anywhere link through Cloudflare, and so any real distance
- a real phone or tablet, and scanning the session and `&mode=controller` codes with one
- Safari itself, on an iPhone, an iPad or a Mac
- a real MIDI guitar or keyboard in a guest's browser
- eight real people at once, and what it is like to play and listen

If you test any of these, [tell us how it went](https://github.com/matischneider082/Roadie/issues) — omitting your session link.
