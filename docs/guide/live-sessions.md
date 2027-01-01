# Live sessions with friends

Play together in the song that is open on your computer. You start the session in the desktop app. Your friends need only a browser and your link, and up to eight people can take part, you included. Your own phone or tablet can come in too, as a [controller](record-and-loop.md#companion-controller-mode) for your sound.

![Your computer holds the song. A phone and a guest’s laptop exchange notes with it](../../site/pictures/session.svg)

> [!NOTE]
> Programs have played here with eight at once, on one computer. People on several computers have not done so yet. Try it with a friend before you count on it for a rehearsal. [What has not been tried](#what-has-not-been-tried) says more.

## Invite people

1. In the desktop app, tap **Session** in the second row. Enter your name, so that your guests see who invites them.
2. Choose **Same Wi-Fi** or **Anywhere**. This starts the session and opens the link.
3. Let your guests scan the code, or tap **Copy the link** and send it.
4. When somebody knocks, the second row says so, such as **Ana wants to join**. Tap **Let in** or **Not now**. A knock makes no sound, so it does not disturb a take.

| Link | For whom | What they hear |
|---|---|---|
| **Same Wi-Fi** | Friends in the same room, and your own phone as a controller | Everything comes from your speakers. Their devices stay silent |
| **Anywhere** | Friends far away, and everybody who connects a MIDI keyboard or a MIDI guitar to their browser | The song, from their own device, best with headphones. A controller stays silent |

Both links can be open at once.

- **A MIDI instrument needs Anywhere**, also in the same room. Browsers allow MIDI only on encrypted pages, and **Same Wi-Fi** is not encrypted.
- **On Same Wi-Fi, the screen of a device may switch itself off.** Roadie cannot prevent it there, so change it in the settings of the device first, or use **Anywhere**.
- **A device you turned away on Same Wi-Fi** can ask again after ten minutes.

To let a phone or a tablet in as a controller, switch on **Controller** before you show the code. The code and the link are then meant for that. The switch goes off by itself when you leave the tab, and when a controller has come in.

![The session panel in the desktop app: you, Ana, Ben and Zoë with their sounds and connection states, and End session at the bottom](../../site/pictures/session.webp)

While a session runs, **Session** lights up and counts your guests. Its tabs are **People**, **Same Wi-Fi**, **Anywhere** and **Settings**.

### The first time you choose Anywhere

A company called Cloudflare passes the connection on. Roadie needs its free program `cloudflared` for that, and asks you first.

- **On Windows**, Roadie downloads the program, about 60 MB, and checks that it is genuine. It gets a fresh one about once a month.
- **On macOS and Linux**, the panel tells you if the program is missing. Tap **Download the program**, open the file and follow its steps. Then come back and tap **Try again**. The file for Linux is for Ubuntu, Debian and Mint. Elsewhere, install `cloudflared` like your other programs.

The link takes about 20 seconds. Roadie shows it once it can be reached from outside.

## Join a session — or connect as a controller

1. Open the link or scan the code, and type your name.
2. Choose **Join as a player** to play along, or **Connect as a controller** to control the sound of the host. If the link is meant for a controller, that is chosen already. Then tap **Join** or **Connect**.
3. Wait until the host lets you in.

![The join screen a guest sees first: a small two-valve amp, a name field, the answers Join as a player and Connect as a controller, and Join](../../site/pictures/join.webp)

- **As a player** you get a track and a sound of your own, and a neck or keys on the screen. On a phone you have your neck or keys, your sounds, and where the song is. The [pedalboard](pedalboard.md), the timeline and the mixer need a tablet or a computer. There you can also look at the sound of somebody else. On an **Anywhere** link you can plug in a MIDI keyboard or a MIDI guitar.
- **As a controller** your device makes no sound and gets no track. It shows the [stage controller](record-and-loop.md#companion-controller-mode), which works on the track, the pedalboard, the tuner and the playback of the host.

If the connection breaks off, your browser comes back by itself, and your place is kept for ten minutes. You also get your track back if you load the page again or knock with the same name. If you load the page again before you were let in, open the invitation once more.

Some things stay with the host: opening, saving and exporting songs, listening to songs from the list, **Sound design**, and teaching pedals. The host's pedalboard, tuner and **Capture** answer only to a guest with the role **Control rig**. Players can start and stop the song once the host has switched on **Everybody can start and stop** under **Settings**.

## Who may do what

A new player gets the role **Play**, and a controller asks for **Control rig**. Tap somebody under **People** to change that at any time:

| Role | What they can do |
|---|---|
| **Listen** | Hear and see the song |
| **Play** | Play, and change the sound of their own track |
| **Play and change the song** | Change blocks, notes and the mix on every track, and undo what anybody did |
| **Control rig** | Control the sound, the pedalboard, **Capture**, the tuner and the playback of the host. They have no track of their own |
| **Mute** | Nothing: nobody hears their notes, and they can change nothing |
| **Remove** | They leave the session. On **Same Wi-Fi** they can knock again after ten minutes |

Under **Settings** you choose what new guests may do, and whether everybody can start and stop the song. **End session** closes both links at once. What your guests recorded stays in your song.

## Playing in time from far away

Only notes and changes travel, never sound. On **Anywhere**, the device of each guest makes the sound itself, in step with your song. Notes still need time on their way, so there are two ways to hear each other:

- **Right away**: you hear a note as soon as it arrives. This is good within a house or a city.
- **One loop later**: while **Cycle** is on, you hear a note the next time round, exactly on its beat. Then the distance does not matter.

Roadie chooses for every two players, by how long a note takes between them. To choose for everybody, open **Settings → You hear each other**. What you record is right in any case: each note stands on the beat where its player heard it. Notes that were still on their way when you pressed Stop are added for up to five seconds.

## Is it safe

- Nobody reaches your computer before you start a session and invite them, or after **End session**.
- Every session has a new link that nobody can guess, and you let in each person yourself.
- Guests and controllers can only play and change the song. They cannot reach your files, your keys, your settings or your audio inputs.

> [!WARNING]
> **Same Wi-Fi** is not encrypted. Somebody else on the same network could read what is sent, change it, or find the link and knock under any name. Use it at home or in your studio and not in a café, and let in only people and devices you expect.

**Anywhere** is encrypted. Nobody else can read what passes, but Cloudflare itself could. It also sees the internet addresses of everybody who takes part.

## Limits

- Up to eight people and devices can be connected, yours included.
- Your computer has to stay awake, with the desktop app open.
- The free link can break off. Roadie then makes another one and asks you to send it again.
- [Your real guitar](real-guitar.md) is heard only at your computer, because no sound travels. To talk to each other, make a call beside it, with headphones.

## What has not been tried

On one computer, seven guests and a host have played together in the browser engines Chromium, Firefox and WebKit, the one in Safari. Some of these guests had the size and the touch screen of a phone. They knock, play, are recorded, lose the connection, come back, load the page again and leave.

A program with the size of a phone is not a phone, and WebKit on a test computer is not Safari on an iPhone. Nobody has tried these yet:

- the **Same Wi-Fi** link between two devices, with a real router between them
- the **Anywhere** link through Cloudflare, and so any real distance
- a real phone or tablet, and scanning the codes with it
- Safari itself, on an iPhone, an iPad or a Mac
- a real MIDI guitar or keyboard in the browser of a guest
- eight real people at once, and what it is like to play and to listen

If you try one of them, [tell us how it went](https://github.com/matischneider082/Roadie/issues). GitHub asks for an account. Leave out the link of your session.
