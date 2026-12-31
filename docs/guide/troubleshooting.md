# Troubleshooting

Find what matches what you see and work from the top step down.

## No sound

1. Check the **Main** volume at the top right (or under **Controls -> Volume** on a phone) and your system output volume.
2. Is the **Tuner** open? Live playing is muted while tuning.
3. Is the armed track set to **Your guitar**? That voice listens to [an audio interface input](real-guitar.md) in the desktop app and makes no sound from MIDI notes — pick another preset or instrument.
4. If the second row reports an audio output issue, tap **Try again**. In the desktop app, check **Sound output** inside the controller panel.
5. Confirm the expected output device is active in your operating system's sound settings.
6. In the browser app, tap the page once — browsers block audio playback until the first user gesture.

## The MIDI controller or guitar is not found

1. Unplug the USB cable and reconnect it directly to a port on your computer rather than an unpowered hub.
2. Try a known data-capable USB cable (some charging cables omit data lines).
3. Close other DAWs, standalone synths, vendor utilities (such as Jamstik Creator or LOON), or the other build of Roadie — on Windows especially, one app can lock a MIDI port exclusively.
4. In the browser app, use **Chrome** or **Edge**, click the site permissions icon beside the address bar, and set **MIDI devices** to **Allow**.

## Single notes are missing, or ghost notes appear

Open the controller panel (**MIDI controller** in the browser app, **Guitar and sound** in the desktop app) and select **Tuning & feel** (**Tuning and feel** on desktop):

- **Soft notes go missing**: set **Clean-up** to **Light** or **Off** (and check that the **Leveler** unit's **Gate** knob on the pedalboard is not turned up too high).
- **Unwanted ghost notes**: set **Clean-up** to **Medium** (or **Strong** for noisy pitch-to-MIDI guitar tracking).
- **Dynamics feel too quiet or too hot**: set **Feel** to **Automatic** in the desktop app — or **Velocity & pick feel** to **Auto** in the browser app — and play normally for half a minute while it calibrates.

## Bends sound out of tune

For an MPE controller or MIDI guitar, use mode **III** (MPE). If pitch bends cover the wrong interval, match **Bends** (under **Tuning and feel** in the desktop app) or **Bend range** (under **MIDI guitars** in the browser app) to the semitone bend range configured on your keyboard or MIDI guitar.

## Guitar strings light up in the wrong order, or on the wrong channels

Adjust **String order** and **First channel** — located under **Tuning and feel** in the desktop app, and under **MIDI guitars** in the browser app. **First channel** matters in modes **I** and **II** whenever a guitar's strings start above MIDI channel 1.

## A sound is not what I expected

- A loading line beneath the title means a recorded sample pack is still downloading; a modelled stand-in plays until it finishes.
- First-time sample pack loads in the browser app require an internet connection.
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
- **Anywhere on macOS and Linux**: requires `cloudflared` installed on the host machine, as shown in the session panel.
- **All eight places are taken**: disconnected guests keep their reserved slot for ten minutes unless you remove them under **People**.

## A guest hears nothing, or cannot use Web MIDI, or sees only stomp pedals

- On **Same Wi-Fi**, silent guest devices are intentional: all audio comes from the host's speakers, and browsers block Web MIDI over unencrypted local HTTP. Use the **Anywhere** (HTTPS) link whenever a guest wants headphone audio or a connected MIDI keyboard/guitar.
- If a device opened a `&mode=controller` link (or turned on **Connect as a controller**), it pairs as a silent companion controller rather than an instrument track. Leave the session and rejoin with **Connect as a controller** switched off if you meant to play on your own track.

## A song is missing

- **Desktop app**: open the song panel at the top left. Projects live as `.roadie.json` files inside `Documents/Roadie`, and your last open project reloads automatically even after an unexpected quit.
- **Desktop app, two versions**: look for a number behind the name, such as `Rainy day 2`. Your song gets a file of its own when the first one was changed on another computer.
- **Desktop app, a song on a USB stick or network drive**: while the drive is away, the song counts as not saved. Connect the drive and save again, or choose **Save as**.
- **Browser app**: browser storage belongs to one browser profile on one device. Another browser, a private window, or cleared site data starts empty.
- If a song ever caused the browser app to crash during startup, Roadie holds it closed on the next launch and offers **Start empty** or **Open it anyway** while keeping the saved project intact in your song list.

## None of this helps

[Open an issue](https://github.com/matischneider082/Roadie/issues) describing what you did, what you expected, what happened, and your OS, browser/app version and MIDI controller model. Never include API keys or live-session URLs. To report a security vulnerability privately, follow [the security policy](../../SECURITY.md).
