# Troubleshooting

Find what you see, and try the steps from the top.

## No sound

1. Look at the master volume at the top right, and at the volume of the computer.
2. Is the tuner open? Playing is silent while it is.
3. Does the name of the sound say that it is your own guitar? Then it waits for [an audio input](real-guitar.md), and a MIDI guitar does not play it. Choose another sound.
4. If the second row says that there is no sound, tap **Try again** there. In the app the guitar panel has more about it, on the page **Sound output**.
5. Is the right device chosen? Roadie plays through the one your system uses.
6. In the browser: tap the page once. Browsers make no sound before that.

## The guitar is not found

1. Unplug the cable and plug it in again. Use a USB port on the computer itself rather than a hub.
2. Try another cable. Some only charge.
3. Close other music programs, and the other version of Roadie. If the guitar is busy, one of them has it.
4. In the browser: use Chrome or Edge. Tap the symbol to the left of the address, and allow MIDI devices.

## Single notes are missing, or there are too many

Tap the words with the small light above the neck. That opens the guitar panel. Then choose the page **Tuning and feel**.

- Soft notes are missing: set **Clean-up** to Light or Off.
- Notes you did not play: set it to Medium.
- Everything is too soft or too loud: set **Feel** (Pick feel in the browser) to Automatic, then play for half a minute.

## Bends sound wrong

Set the guitar's switch to III. If another guitar sounds out of tune when you bend, change **Bends** in the guitar panel to the number in its manual. In the browser it is **Bend range**, on the page Other guitars.

## The strings light up in the wrong order

Set **String order** in the guitar panel. In the app it is on the page Tuning and feel, in the browser on the page Other guitars.

## A sound is not the one I expected

- A thin line and "Loading" under its name mean that its recordings are not there yet. A similar sound plays until then.
- In the browser, recordings need internet the first time.
- A slider that says **Off** changes nothing: a footswitch has switched that part off. Tap **Off** to switch it on again.
- Sounds or footswitches that change by themselves: you may be plucking a [fret that works as a button](record-and-loop.md#frets-as-buttons). Switch them off in the guitar panel, on the page **Hands-free**.

## Your real guitar is silent, or howls

- **Silent**: the input is off each time Roadie starts. Tap the foot of the first unit on the pedalboard and switch it on.
- **Howling**: a microphone hears the loudspeakers. Turn the volume down, put on headphones, and choose the input of your audio interface instead of the microphone.

[Play your real guitar](real-guitar.md) has the rest.

## Asking for a sound does not work

The message in the panel says what is wrong and offers the button that helps. The most common reasons are a key without credit, and a local model whose program is not running.

## Somebody cannot join a session

- **Same Wi-Fi**: both devices have to be in the same network. Guest networks often keep devices apart. If Windows asks whether Roadie may be reached from your network, allow it. If the panel says that Windows is keeping other devices out, it has a button that opens the settings of the firewall.
- **Anywhere**: the link may be from an earlier session. Send the one that is shown now. If the browser says that the page cannot be found, wait a minute and load it again.
- **"Cloudflare has given out too many addresses"**: it limits how many one network gets. Wait a few minutes, or use the Same Wi-Fi link meanwhile.
- **Anywhere on macOS and Linux** needs Cloudflare's program, which you install yourself. The panel says how.
- **All eight places are taken**: somebody has to go first. The place of a guest whose connection broke is kept for ten minutes, unless you remove them.

## A guest hears nothing, or finds no guitar

On the **Same Wi-Fi** link that is how it works: the sound comes out of the host's speakers, and browsers do not let such a page talk to a MIDI guitar. Use the **Anywhere** link for that, also in the same room.

## A song is gone

- In the app: open the song panel. Songs are in the Roadie folder of your documents, and the last open song comes back by itself, also after a crash.
- In the browser: songs belong to one browser on one computer. Another browser, a private window or a cleaned-up browser has none.
- If the browser version stopped working while it opened a song, it keeps that song closed the next time and asks: **Start empty**, or **Open it anyway**. The song is safe in your list.

## None of this helps

[Open an issue](https://github.com/matischneider082/Roadie/issues). Say what you did, what you expected and what happened, and which system and version you use. Leave out keys, and links of live sessions. For a security problem, follow [the security policy](https://github.com/matischneider082/Roadie/security/policy) instead, so that it is not public before it is fixed.
