# Live sessions with friends

Invite people into the song that is open on your computer. They need a browser and the link, nothing else. Up to eight people can be in a session, you included.

![Your computer holds the song. A phone in the same room and a laptop in another city exchange notes with it](../../site/pictures/session.svg)

> [!IMPORTANT]
> This part is new. It has been tested with eight people, but by programs and on one computer, not yet by a band over a real network. [What has not been tried](#what-has-not-been-tried) says more. Try it with a patient friend before you count on it.

## Invite people

You need the Roadie app. The browser version can join, but not invite.

1. Tap **Session**, in the second row. Type your name, so that guests know who lets them in.
2. Choose **Same Wi-Fi** or **Anywhere**.
3. Let people scan the code, or tap **Copy the link** and send it to them.
4. When somebody knocks, you see "Ana wants to join" in the second row. Tap **Let in** or **Not now**. It makes no sound, so look now and then.

| Link | For | How they hear it |
|---|---|---|
| **Same Wi-Fi** | People in the room, with a phone, tablet or laptop | Through your speakers. Their device is a silent instrument |
| **Anywhere** | People elsewhere, and anybody who wants to plug in their own MIDI guitar | In their own headphones. Their browser makes the sound itself |

A guitar needs the Anywhere link even in the same room, because browsers let only encrypted pages talk to MIDI devices. Both links can be open at the same time.

![The session panel in the app: you, Ana, Ben and Zoë with their sounds and connections, and End session at the bottom](../../site/pictures/session.webp)

While a session is on, **Session** has a small light and shows how many people are there. The panel has four pages: People, the two links, and Settings. It can stay open while you play, or be closed.

### The first time you choose Anywhere

Roadie asks before it does anything, because this link goes through a company called Cloudflare.

- **On Windows** it then fetches Cloudflare's own program, about 60 MB, and checks that Cloudflare signed it. About once a month it fetches a newer one.
- **On macOS and Linux** you install that program yourself. It is called `cloudflared`, and the panel says how.

Each time, it takes about 20 seconds until the link appears. Cloudflare makes a new address, and Roadie waits until it works for people elsewhere.

## Join a session

1. Open the link and type a name.
2. Tap **Join**, and wait for the host to let you in. The page opens by itself.
3. You get a track of your own, a sound, and a neck or keys to play on. Change the sound as you like, also on the [pedalboard](song-tones.md#the-pedalboard).

![The page a guest sees first: a small amp with two valves, a field for a name, and Join](../../site/pictures/join.webp)

On an Anywhere link use headphones, and connect a MIDI guitar as [in the browser version](connect-a-guitar.md). On a phone the page shows just your instrument, its sound and the people.

If your connection breaks, the page connects again by itself. Your place is kept for ten minutes, and reloading the page is fine too. If you close the page or leave, open the link again and knock once more, with the same name. When the host has let you in, you have your old track back.

Some things belong to the host and are not there for guests: opening, saving and exporting songs, Capture, asking for a sound, and teaching pedals.

## Who may do what

New guests may play. Tap somebody in the list to change that at any time:

| | |
|---|---|
| **Listen** | They hear and see the song |
| **Play** | On a track of their own, and with its sound |
| **Play and change the song** | They can edit and mix every track |
| **Mute** | Nobody hears them, and they can change nothing |
| **Remove** | They go, and may ask to come back |

Under **Settings** you choose what people may do when they join, and whether everybody can start and stop the song. At first only you do. **End session** closes both links at once. What people played stays in your song, each on a track with their name.

## Playing in time from far away

Only notes travel, a few kilobytes a second, and never sound. On the Anywhere link each computer makes the sound itself, and the song runs in step everywhere. What can be late is what others play. There are two ways to deal with it:

- **Right away.** You hear the others as soon as their notes arrive. Meant for the same house or city.
- **One loop later.** While the cycle runs, you hear what the others played one round later, exactly in time. That does not depend on the distance.

Roadie chooses for each pair of players, by how long notes take between them. Under **Settings**, **You hear each other**, you can choose one way for all.

Whatever the connection does, a recorded note lands where its player heard it. What is still on its way when you press Stop is recorded too, for up to five seconds.

## Is it safe

- Nothing listens on the network until you start a session, and nothing after you end it.
- Each session has a new secret in its link. Nobody gets in without the link and your yes.
- Guests reach the song, and nothing else: not your files, settings, keys or microphone.
- Your computer checks everything a guest sends, and refuses what they may not do.

> [!WARNING]
> The **Same Wi-Fi** link is not encrypted. Somebody else in the same network could read or change what is sent. They could read the link, too, and then knock under any name, so let in only people you expect. Use it at home, not in a café.

The **Anywhere** link is encrypted between each computer and Cloudflare. Cloudflare could see the notes and names that pass through, and it sees the internet addresses of everybody in the session.

## Limits

- Eight people, the host included.
- The computer that hosts has to stay on, with Roadie open.
- The free connection through Cloudflare comes without a promise. If it breaks off, Roadie gets a new one and says that the link is new. Send it to your friends again.
- Only notes travel, so [a real guitar](real-guitar.md) is heard by the host alone, and there is no voice or video. Use a call beside it, and headphones.

## What has not been tried

Tests on one computer run a host with seven guests at once, in Chromium, Firefox and WebKit, the engine of Safari. Some of them have the size and the touch screen of a phone. They knock, play together, are recorded, lose the connection, come back, reload the page and leave.

A program that has the size of a phone is not a phone, and WebKit on a test computer is not Safari on an iPhone. These have not been tried:

- the Same Wi-Fi link between two devices, with a home router and its firewall in between
- the Anywhere link through Cloudflare, and so any real distance
- a real phone or tablet, and scanning the code with one
- Safari itself, on an iPhone, an iPad or a Mac
- a real MIDI guitar in a guest's browser
- eight real people at once, and what it is like to play and listen

If you try one, [tell us how it went](https://github.com/matischneider082/Roadie/issues), but leave the link of the session out.
