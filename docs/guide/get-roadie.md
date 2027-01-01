# Get Roadie

Play in your browser, or download the desktop app for Windows, macOS or Linux. Both are free, and neither needs an account.

## In the browser

1. Open [the browser player](https://getroadie.studio/) in **Chrome** or **Edge**. Without a MIDI controller, any other browser will do as well.
2. **Tap to start**, or press `Enter`. Browsers keep quiet until then.
3. Choose **Allow** when the browser asks whether Roadie may use MIDI devices. Then Roadie hears your MIDI keyboard or MIDI guitar.

Recorded instruments are loaded the first time you use them. If a recording is not there, Roadie plays a modelled sound. Once the browser has loaded Roadie you can play offline too, for as long as it keeps that data. Live sessions and online services need a connection.

Your songs and sounds stay in this browser on this device. Clearing the data of the website deletes them, so [save a copy as a file](arrange-and-mix.md#save-and-share) of anything you want to keep. If a song is missing or does not open, [Troubleshooting](troubleshooting.md#a-song-is-missing) helps.

### On a phone

On a phone, every part of Roadie is one pedal: **Create**, **Sounds**, **Play**, **Sliders**, **Pedalboard**, **Arrange**, **Mix** and **Tuner**. Swipe left or right for the next one, or tap its name. On the neck and on a row that goes on beyond the edge, your finger plays or moves the row instead. **Capture**, Play and Record stay below the pedals. The phone's own way back closes what is open, one thing at a time, before it leaves Roadie.

The line at the top has the name of your song, the tempo, Undo and **Menu**. In **Menu** are **Songs and files**, **Roadie**, **Guitar and MIDI**, **Session**, the **Stage controller** with its large footswitches, **Showroom**, **Help**, how recording starts and the volume.

A phone can also be the [controller of the desktop app](record-and-loop.md#companion-controller-mode): switch on **Controller** in the **Session** panel there.

### Which devices

| Device | Browser | A MIDI controller | Tried by a person |
|---|---|---|---|
| Windows computer | Chrome or Edge | Works | On Windows 11 |
| Mac or Linux computer | Chrome or Edge | Should work | No |
| Any computer | Firefox or Safari | Do not count on it. Play on the screen or by typing | No |
| Android phone or tablet | Chrome or Edge | Should work | No |
| iPhone or iPad | Any | Does not work, because browsers there have no MIDI. Play on the screen | No |

Everything else in the browser app is meant to work on all of them. Programs test it in Chrome or Edge, in the sizes of a computer, a tablet and a phone, and test live sessions in the engines of Firefox and Safari as well. Keep your browser up to date: nobody has tried how old it may be.

## The desktop app

| System | Download |
|---|---|
| Windows 11 | [Roadie for Windows](https://github.com/matischneider082/Roadie/releases/download/v0.1.0/Roadie-0.1.0-windows-x64.zip), 213 MB |
| macOS 13 or newer, Apple silicon or Intel | [Roadie for macOS](https://github.com/matischneider082/Roadie/releases/download/v0.1.0/Roadie-0.1.0-macos-universal.zip), 222 MB |
| Linux, around Ubuntu 24.04 or newer | [Roadie for Linux](https://github.com/matischneider082/Roadie/releases/download/v0.1.0/Roadie-0.1.0-linux-x64.tar.gz), 211 MB |

[All files](https://github.com/matischneider082/Roadie/releases/latest) are on the release page, with their checksums. These are version 0.1.0, with the recordings of 18 instruments in them. On Windows 10 it should run too, but nobody has tried that.

Unpack the file and open Roadie in the folder that comes out of it. There is no installer. To remove Roadie, delete that folder; your songs stay in your Documents folder.

Your computer warns you the first time, because Roadie is not signed: the certificates for it cost money every year, and Roadie is free. Make sure that your file comes from the links above, then take the steps for your system.

> [!NOTE]
> A machine built the downloads for macOS and Linux. No person has tried them yet. If you do, [tell us](https://github.com/matischneider082/Roadie/issues) whether Roadie opens, makes sound and finds your MIDI controller. GitHub asks for an account.

### Open it on Windows

1. Double-click `roadie.exe`. Leave it in its folder, together with the files around it. Windows says “Windows protected your PC”.
2. Choose **More info**, then **Run anyway**.

If Smart App Control is on, Windows does not offer **Run anyway**. Leave it on and use the browser app instead.

### Open it on macOS

1. Drag Roadie into your Applications folder and open it. When macOS says it cannot verify the developer, choose **Done**.
2. Open **System Settings**, then **Privacy & Security**, and scroll down to Security.
3. Next to the notice about Roadie, choose **Open Anyway** and confirm.

You need to do this once for each version.

### Open it on Linux

Run `./roadie` in the folder. To add Roadie to the menu of your desktop, run `./add-to-menu.sh` once.

Roadie needs ALSA, OpenSSL 3 and OpenGL, which a desktop usually has. If it does not start under X11, install `libxkbcommon-x11-0`.

## Updates

In the browser you get the latest version whenever you open Roadie with a connection. The desktop app you update by hand:

1. Save a copy of every song and sound you want to keep.
2. Download the file of the next version and unpack it into a folder of its own.
3. Open a copy of a song there, and check that it plays and that you can save it.
4. Delete the folder of the version before.

## Check that the file is the right one

If your file comes from anywhere else than the release page, compare its checksum with the one in `SHA256SUMS` on [that page](https://github.com/matischneider082/Roadie/releases/latest). A checksum is a long number that changes when anything in the file does.

On Windows, in PowerShell:

```
Get-FileHash .\the-file-you-downloaded.zip
```

On macOS:

```
shasum -a 256 the-file-you-downloaded.zip
```

On Linux:

```
sha256sum the-file-you-downloaded.tar.gz
```

If they differ, delete the file. Capital and small letters count as the same.

With GitHub's command-line tool you can also check that the file was built on GitHub from the public source. Replace `OWNER` with the account shown before `/Roadie` on the release page.

```
gh attestation verify the-file-you-downloaded.zip --repo OWNER/Roadie
```

## Build it yourself

[Build from source](../develop/build-from-source.md) has the steps for every system.

## Next

[Connect a controller or guitar](connect-a-guitar.md), or tap the neck or the keys on the screen and [start playing](play-and-change-sounds.md).
