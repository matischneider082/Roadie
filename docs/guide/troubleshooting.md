# Troubleshooting

Find what matches what you see and work from the top step down.

## No sound

1. Check the **Main** volume at the top right (in **Mix** on a small tablet held upright, under **Menu → Volume** on a phone) and your system output volume.
2. Is the **Tuner** open? Live playing is muted while tuning.
3. Is the armed track set to **Your guitar**? That voice listens to [an audio interface input](real-guitar.md) in the desktop app and makes no sound from MIDI notes — pick another preset or instrument.
4. If the line under the sound's name in Play says that the track is muted, or that another one is on solo, tap **Unmute** or **End solo** there.
5. If a message says what is wrong with the sound, tap **Try again** beside it. In the desktop app, **Guitar and sound → Sound output** says more.
6. Confirm the expected output device is active in your operating system's sound settings.
7. In the browser app, tap the page once — browsers block audio playback until the first user gesture.

## The MIDI controller or guitar is not found

1. Unplug the USB cable and reconnect it directly to a port on your computer rather than an unpowered hub.
2. Try a known data-capable USB cable (some charging cables omit data lines).
3. Close other DAWs, standalone synths, vendor utilities (such as Jamstik Creator or LOON), or the other build of Roadie — on Windows especially, one app can lock a MIDI port exclusively.
4. In the browser app, use **Chrome** or **Edge**, click the site permissions icon beside the address bar, and set **MIDI devices** to **Allow**. Roadie connects as soon as it is allowed, without a reload. On an iPhone or iPad no browser has MIDI, so changing the browser does not help there.

## Single notes are missing, or ghost notes appear

Open the controller panel (**MIDI controller** in the browser app, **Guitar and sound** in the desktop app) and select **Tuning & feel** (**Tuning and feel** on desktop):

- **Soft notes go missing**: set **Clean-up** to **Light** or **Off** (and check that the **Leveller** unit's **Gate** knob on the pedalboard is not turned up too high).
- **Unwanted ghost notes**: set **Clean-up** to **Medium** (or **Strong** for noisy pitch-to-MIDI guitar tracking).
- **Dynamics feel too quiet or too hot**: set **Feel** to **Automatic** (**Auto** in the browser app) and play normally for half a minute while it calibrates.

## Bends sound out of tune

For an MPE controller or MIDI guitar, use mode **III**, **One channel per note (MPE)**. If pitch bends cover the wrong interval, match **Bend range** to the semitone bend range configured on your keyboard or MIDI guitar. It is under **Tuning & feel** in the browser app, and under **Tuning and feel → If something sounds wrong** in the desktop app.

## Guitar strings light up in the wrong order, or on the wrong channels

Adjust **String order** and **First channel** — located under **Strings** in the browser app, and under **Tuning and feel → If something sounds wrong** in the desktop app. **First channel** matters in modes **I** and **II** whenever a guitar's strings start above MIDI channel 1.

## A sound is not what I expected

- A loading line beneath the title means a recorded sample pack is still downloading; a modelled stand-in plays until it finishes.
- First-time sample pack loads in the browser app require an internet connection.
- If the desktop app says that a recording could not be loaded, unpack the download again and open Roadie inside its own folder.
- A slider reading **Off** means its pedalboard unit is bypassed; tap **Off** (or press its footswitch) to re-enable it.
- Sounds or pedals switching unexpectedly on a MIDI guitar: you may be double-plucking frets 15–20 while [frets as buttons](record-and-loop.md#frets-as-buttons) is enabled. Turn it off under **Hands-free**.

## Your real guitar is silent, or howls

- **Silent**: live audio input always starts **off** on launch. Switch to **Pedalboard**, tap **Input is off** at the foot of the **Instrument** unit, and enable **Listen to your guitar**.
- **Howling**: a microphone is picking up your speakers. Lower **Main** volume immediately, put on wired headphones, and select your audio interface input rather than a built-in laptop microphone.

See [Play your real guitar](real-guitar.md) for full setup details.

## Asking for a sound does not work

The error banner inside **Roadie → Sound design** explains the cause and offers a direct fix. The most frequent causes are an API key without billing credit, a local Ollama or LM Studio server that is not running, or **Enable CORS** left off in LM Studio's server settings when calling it from the browser app.

## Somebody cannot join a live session

- **Same Wi-Fi**: both devices must be on the same Wi-Fi network. Guest Wi-Fi networks often isolate client devices from one another. On Windows, allow Roadie through Windows Defender Firewall when prompted (or use **Open firewall settings** in the session panel).
- **Anywhere**: make sure you shared the current session link rather than one from an earlier run. If Cloudflare's new hostname has not propagated yet, wait 30–60 seconds and reload.
- **"Cloudflare has given out too many addresses"**: Cloudflare rate-limits quick tunnels per IP; wait a few minutes or use **Same Wi-Fi** locally.
- **Anywhere on macOS and Linux**: requires `cloudflared` on the host's computer. When it is missing, the session panel says so: tap **Download the program**, open the file and follow its steps, then tap **Try again**.
- **All eight places are taken**: disconnected guests keep their reserved slot for ten minutes unless you remove them under **People**.

## A guest hears nothing, or cannot use Web MIDI, or sees only stomp pedals

- On **Same Wi-Fi**, silent guest devices are intentional: all audio comes from the host's speakers, and browsers block Web MIDI over unencrypted local HTTP. Use the **Anywhere** (HTTPS) link whenever a guest wants headphone audio or a connected MIDI keyboard/guitar.
- A device that came in with **Connect as a controller** is a silent companion controller rather than an instrument track. To play on a track of your own, ask the host to switch you to **Play** under **People**, or leave the session, rejoin and choose **Join as a player**.

## A song is missing

- **Desktop app**: open the song panel at the top left. Projects live as `.roadie.json` files inside `Documents/Roadie`, and your last open project reloads automatically even after an unexpected quit.
- **Browser app**: browser storage belongs to one browser profile on one device. Another browser, a private window, or cleared site data starts empty.
- If Roadie ever crashed while it opened a song, it holds that song closed on the next launch and offers **Start empty** or **Open it anyway**. The song stays intact in your song list. In the desktop app, a song you had never saved is then in the list as **…, left behind**.

## Something is too small to read

In the browser app, spread two fingers on a touchscreen or touchpad, or hold Ctrl (Command on a Mac) and press plus. Two fingers do not enlarge the page where they play or move something, such as on the neck and the timeline. While it is larger, one finger moves the page, and two bring it back from anywhere.

## None of this helps

[Open an issue](https://github.com/matischneider082/Roadie/issues) describing what you did, what you expected, what happened, and your OS, browser/app version and MIDI controller model. Never include API keys or live-session URLs. To report a security vulnerability privately, follow [the security policy](../../SECURITY.md).
