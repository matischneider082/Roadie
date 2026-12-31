# Get Roadie

Play in a browser, download the desktop app or build the latest code from source. This guide describes the current source. The published desktop app has a smaller sound library and fewer features.

## In the browser

1. Open [the browser player](https://getroadie.studio/) in **Chrome** or **Edge** (or any modern mobile browser to play by touch or use controller mode).
2. **Tap to start.** Browsers keep audio muted until your first tap.
3. Choose **Allow** when the browser asks to use MIDI devices, so it can receive notes from your MIDI keyboard or MIDI guitar.

Songs stay in the browser profile and at the address where you saved them. If you used an earlier address, reopen it from your bookmarks or history in the same profile. Export each song and sound as a file, then import a copy in the studio and check that it plays. Keep the originals. If the studio times out, leave its site data intact. You can [get the desktop app](#the-app) for new work.

The browser app adapts to laptops, tablets and phones. On a phone, every part of Roadie is one pedal: **Sounds**, **Play**, **Sliders**, **Pedalboard**, **Arrange**, **Mix** and **Tuner**. Swipe left or right for the next one, or tap its name. **Capture**, Play and Record stay below them. The three dots at the top right open **Controls**, with tempo, recording start, volume, MIDI settings, **Showroom**, the stage **Controller** and song files.

Once the browser has cached the app, you can play offline while it keeps that data. Recorded instruments download on first use. If a recording is unavailable, Roadie plays a modelled sound. Live sessions and online services need a connection.

Another song opens only when the open one is saved, including a song you just made in **Create**. If the browser has no room left, the open song stays and Roadie says so. Choose [**Save as a file**](arrange-and-mix.md#save-and-share), then open the other song again. When the disk is completely full, the browser may not be able to read your other songs either. They are still there: make some room and try again. If you edit the song while it is being saved, it stays open too. No other song opens while you record, during the count-in or while you practise.

You can have Roadie open in two tabs. If you change the same song in both, both versions are kept in **Your songs**. A song you deleted in one tab does not come back, but if you go on with it in the other, that version is kept as a new entry. My sounds from both tabs are kept as well: a sound you changed in both is kept twice, and each tab shows the other's sounds after you reload it. Close tabs that have been open since before an update: they can still overwrite changes.

If a song will not open, keep its site data. Use a version of Roadie that can read the song before editing it. Older players can save over an unreadable song when you change sounds. If you have a backup, keep the original and open a copy.

Songs and saved `.rhprofile.json` profiles live in this browser on this device. Clearing site data deletes them, so [export a file copy](arrange-and-mix.md#save-and-share) of anything you want to keep.

## The app

Download the archive for your operating system from the [latest release](https://github.com/matischneider082/Roadie/releases/latest).

| System | File |
|---|---|
| Windows 11 | the `.zip` with `windows` in its name. It should also run on Windows 10, though nobody has tested it there yet |
| macOS 13 or newer | the `.zip` with `macos` in its name, for Apple silicon and Intel Macs |
| Linux, around Ubuntu 24.04 or newer | the `.tar.gz` with `linux` in its name |

Unpack it and open Roadie. There is no installer. Version 0.1.0 bundles the original 18 recorded instrument packs in a download of about 210–225 MB, depending on your system. To remove the desktop app, delete its folder; your songs stay in your Documents folder.

> [!NOTE]
> The macOS and Linux desktop builds are produced automatically in CI. No person has tested them yet. If you do, [tell us how it went](https://github.com/matischneider082/Roadie/issues): whether it opens, makes sound, and detects your MIDI controller.

> [!IMPORTANT]
> The desktop app is not code-signed. Annual signing certificates for Windows and macOS cost money, and Roadie is free. Your operating system will warn you on first launch. Verify that you downloaded the archive from the official release page above, then follow the steps below.

### Open it on Windows

1. Double-click `roadie.exe`. Keep it inside its unpacked folder alongside its companion files. Windows SmartScreen shows "Windows protected your PC".
2. Choose **More info**, then **Run anyway**.

If Windows Smart App Control is enabled, Windows blocks unsigned binaries without offering **Run anyway**. Leave Smart App Control on and use the browser app instead.

### Open it on macOS

1. Drag Roadie into your Applications folder and open it. When macOS says it cannot verify the developer, choose **Done**.
2. Open **System Settings**, then **Privacy & Security**, and scroll down to Security.
3. Next to the notice about Roadie, choose **Open Anyway** and confirm.

You only need to do this once per downloaded release.

### Open it on Linux

Run `./roadie` inside the unpacked folder. To add Roadie to your desktop application launcher, run `./add-to-menu.sh` once.

It uses standard desktop libraries: ALSA, OpenSSL 3 and OpenGL. If it fails to launch under X11, install `libxkbcommon-x11-0`.

## Updates

Update the desktop app by hand. Export a copy of anything you want to keep, then download and check the new archive. Unpack it in a separate folder. Open a copy of a song and check playback and saving before removing the previous app.

## Check that the file is the right one

If you obtained the archive anywhere other than the release page, check it against the release's `SHA256SUMS` file. Compute the SHA-256 checksum of your download and check that it matches.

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

If the checksums differ, delete the file. Uppercase and lowercase hex letters are equivalent.

With the GitHub CLI, you can also verify that the archive was built directly from the public repository by GitHub Actions. Replace `OWNER` with the account shown before `/Roadie` on the release page.

```
gh attestation verify the-file-you-downloaded.zip --repo OWNER/Roadie
```

## Build it yourself

Full build instructions for every platform are in [Build from source](../develop/build-from-source.md).

## Next

[Connect a controller or guitar](connect-a-guitar.md), or tap the on-screen neck or piano keys and [start playing](play-and-change-sounds.md).
