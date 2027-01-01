# Troubleshooting

Find below what you see or hear, and work from the top step down.

## No sound

In the browser app, tap the page once: browsers keep quiet until you do. If that was not it:

1. Check the **Main** volume at the top right (in **Mix** on a small tablet held upright, under **Menu → Volume** on a phone) and the volume of your computer.
2. Is the **Tuner** open? Your instrument is silent while you tune.
3. Does the track play **Your guitar**? It listens to [a guitar on an audio input](real-guitar.md) in the desktop app, and not to MIDI notes. Choose another sound or instrument.
4. If the line under the sound's name in Play says that the track is muted, or that another one is on solo, tap **Unmute** or **End solo** there.
5. If a message says what is wrong with the sound, tap **Try again** beside it. In the desktop app, **Guitar and sound → Sound output** says more.
6. Look in the sound settings of your system whether the right speakers or headphones are chosen.

## The MIDI controller or guitar is not found

1. Unplug the USB cable and plug it straight into the computer, not into a hub without power of its own.
2. Try another USB cable. Some can only charge.
3. Close other music programs, programs from the maker of your instrument (such as Jamstik Creator or LOON), and a second Roadie. Often only one program at a time can use a MIDI device, above all on Windows.
4. In the browser app, use **Chrome** or **Edge**, click the icon for the settings of this page beside the address, and set **MIDI devices** to **Allow**. Roadie connects as soon as it may. On an iPhone or iPad no browser has MIDI, so another browser does not help there.

## Single notes are missing, or ghost notes appear

Open the [controller panel](connect-a-guitar.md#the-controller-panel) and choose **Tuning and feel**.

- **Soft notes go missing**: set **Clean-up** to **Light** or **Off**. Check also that **Gate**, a knob of the **Leveller** on the [pedalboard](pedalboard.md), is not turned up too far.
- **Notes sound that you did not play**: set **Clean-up** to **Medium**, or to **Strong** for a guitar whose notes are hard to make out.
- **Everything is too quiet or too loud**: set **Feel** to **Automatic** and play as usual for half a minute, until Roadie knows your touch.

## Bends sound out of tune

Put your MIDI guitar or MPE controller into mode III, which Roadie calls **One channel per note (MPE)**. If a bend goes too far or not far enough, give **Bend range** the number of semitones that is set on your instrument. It stands in [the controller panel](connect-a-guitar.md#the-controller-panel).

## Guitar strings light up in the wrong order, or on the wrong channels

Change **String order**. If your guitar is in mode I or II and its first string does not start on MIDI channel 1, set **First channel** too. Both stand in [the controller panel](connect-a-guitar.md#the-controller-panel).

## A sound is not what I expected

- A thin bar under the name means that a recording is still loading. A modelled sound plays until it is there.
- The browser app needs a connection to load a recording for the first time.
- If the desktop app says that a recording could not be loaded, unpack the download again and open Roadie inside its own folder.
- If a slider says **Off**, its unit on the pedalboard is switched off. Tap **Off** or press its footswitch to bring it back.
- If sounds or pedals change by themselves while you play a MIDI guitar, you may be plucking frets 15 to 20 twice while [frets as buttons](record-and-loop.md#frets-as-buttons) is on. Turn it off under **Hands-free**.

## Your real guitar is silent, or howls

- **Silent**: Roadie always starts with the input off. Open the **Pedalboard**, tap **Input is off** at the foot of the **Instrument** unit, and switch on **Listen to your guitar**.
- **Howling**: a microphone hears your speakers. Turn **Main** down at once, put on wired headphones, and choose your audio interface instead of the microphone of your laptop.

[Play your real guitar](real-guitar.md) has all the steps.

## Asking for a sound does not work

The message in **Roadie → Sound design** says what is wrong and offers a way to put it right. Most often it is an API key without credit, Ollama or LM Studio not running on your computer, or **Enable CORS** switched off in the server settings of LM Studio, which the browser app needs.

## Somebody cannot join a live session

- **Same Wi-Fi**: all devices have to be in the same Wi-Fi network. Networks for guests often keep their devices apart. On Windows, allow Roadie when the firewall asks, or use **Open firewall settings** in the session panel.
- **Anywhere**: check that you sent the link of this session and not an earlier one. If it is brand new, wait up to a minute and load the page again.
- **“Cloudflare has given out too many addresses”**: wait a few minutes, or use **Same Wi-Fi**.
- **Anywhere on macOS and Linux** needs a small program on the host's computer. If it is missing, the session panel says so: tap **Download the program**, open the file and follow its steps, then tap **Try again**.
- **All eight places are taken**: Roadie keeps the place of a guest who left for ten minutes, unless you remove them under **People**.

## A guest hears nothing, or cannot use Web MIDI, or sees only stomp pedals

- On **Same Wi-Fi** the devices of guests are silent on purpose: the sound comes from the host's speakers. Browsers allow no MIDI controller there either. Use the **Anywhere** link when a guest wants to hear Roadie in headphones, or to plug in a keyboard or guitar.
- A device that came in with **Connect as a controller** is a pedalboard, without a track and a sound of its own. To play, ask the host to switch you to **Play** under **People**, or leave, open the link again and choose **Join as a player**.

## A song is missing

- **Desktop app**: open the song panel at the top left. Your songs are files in the folder `Roadie` inside your Documents. The last one opens by itself, also after Roadie broke off.
- **Browser app**: songs belong to one browser on one device, and to the address where you made them. Another browser, a private window, or a browser whose data was cleared starts with an empty list.
- If your browser keeps nothing for Roadie, as in some private windows, Roadie says so. You can play, but [save your song as a file](arrange-and-mix.md#save-and-share) before you close the page.
- Close older tabs before you edit. If another tab has changed or deleted your song, Roadie keeps your next change as a copy of its own in **Your songs**. A tab that still has an older Roadie can overwrite what you changed.

### Songs from an earlier address

If you used Roadie at another address before, your songs are still there. Open it again from the bookmarks or the history of the same browser. Save every song and sound as a file, then open the files at [getroadie.studio](https://getroadie.studio/) and check that they play. Keep the originals. If getroadie.studio does not finish loading, leave its data as it is. You can [get the desktop app](get-roadie.md#the-desktop-app) for new songs.

## A song will not open

- Before another song opens, Roadie puts away the one you have open. If that fails, keep the tab open and [save a copy as a file](arrange-and-mix.md#save-and-share) before you try again. If you were recording or editing meanwhile, finish that and choose the other song again.
- If Roadie broke off while it opened a song, it leaves that song closed the next time and offers **Start empty** or **Open it anyway**. The song stays in your list. In the desktop app, a song you had never saved is then in the list as **…, left behind**.
- A song can hold sounds that an older Roadie does not know. Open it with the latest version, and change nothing until then: an older Roadie can overwrite a song it could not read. Do not clear the data of the browser. If you have a copy of the song, open the copy and keep the original.
- If Roadie or a part of it could not be loaded, check your connection and tap **Try again**. Your songs are safe.

## Something is too small to read

In the browser app, spread two fingers on a touchscreen or touchpad, or hold `Ctrl` (`Command` on a Mac) and press plus. Two fingers do not enlarge the page where they play or move something, such as on the neck and the timeline. While it is larger, one finger moves the page, and two bring it back from anywhere.

If your system uses high-contrast colours, the browser app takes them too.

## None of this helps

[Tell us on GitHub](https://github.com/matischneider082/Roadie/issues), which asks for an account. Say what you did, what you expected and what happened, and name your system, your browser or the version of the app, and your controller. Everybody can read it, so leave out keys and links to your session. For a security problem, follow [the security policy](../../SECURITY.md) instead.
