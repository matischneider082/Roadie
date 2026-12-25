# Get Roadie

There are three ways to start. The browser is the fastest, the app has the shortest delay, and you can build both yourself.

## In the browser

1. Open [matischneider082.github.io/Roadie/play](https://matischneider082.github.io/Roadie/play/) in **Chrome** or **Edge**.
2. **Tap to start.** Browsers make no sound before you tap something.
3. Say yes when the browser asks about MIDI devices. Without that it cannot hear your guitar.

After the first visit it also opens without internet, except for recorded instruments you have not used yet: each is fetched when a sound first needs it. Songs stay in this browser, on this computer. Clearing the browser's data deletes them, so [save a copy](arrange-and-mix.md#save-and-share) of the ones you care about.

## The app

Download the file for your system from the [latest release](https://github.com/matischneider082/Roadie/releases/latest).

| System | File |
|---|---|
| Windows 11 | the `.zip` with `windows` in its name. It should also run on Windows 10, but nobody has tried |
| macOS 13 or newer | the `.zip` with `macos` in its name, for both kinds of Mac |
| Linux, about as new as Ubuntu 24.04 | the `.tar.gz` with `linux` in its name |

Unpack it and open Roadie. There is no installer. The file is large, about 240 MB, because the recorded instruments are in it. To remove Roadie, delete it. Your songs stay where they are.

> [!NOTE]
> The versions for macOS and Linux are built automatically. No person has tried them yet. If you do, [tell us how it went](https://github.com/matischneider082/Roadie/issues): whether it opens, makes sound, and finds your guitar.

> [!IMPORTANT]
> The app is not signed. A certificate that Windows and macOS trust costs money every year, and this is a free project. So your computer warns you the first time. Take the warning seriously: check that the file came from the release page above, then follow the steps below.

### Open it on Windows

1. Double-click `roadie.exe`. Keep it in its folder, together with the other files. A blue window says "Windows protected your PC".
2. Choose **More info**, then **Run anyway**.

If Smart App Control is on, Windows refuses without offering a choice. Leave it on, and use the browser version.

### Open it on macOS

1. Drag Roadie into your Applications folder and open it. macOS says it could not check it. Choose **Done**.
2. Open **System Settings**, then **Privacy & Security**, and scroll down to Security.
3. Next to the line about Roadie choose **Open Anyway**, and confirm.

You do this once for each version you download.

### Open it on Linux

Run `./roadie` in the folder you unpacked. To have Roadie in your menu of apps, run `./add-to-menu.sh` there once.

It needs what a desktop usually brings along: ALSA, OpenSSL 3 and OpenGL. If it does not open on an X11 desktop, install `libxkbcommon-x11-0`.

## Check that the file is the right one

This is worth doing if you got the file from anywhere but the release page. Each release has a file called `SHA256SUMS` with one line for every download. Make the same number from your file and compare the two.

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

If the numbers differ, delete the file. Capital and small letters do not matter.

With GitHub's own command-line tool you can also check that the file was built from the public code and by nobody else:

```
gh attestation verify the-file-you-downloaded.zip --repo matischneider082/Roadie
```

## Build it yourself

The steps for each system are under [Build from source](../develop/build-from-source.md).

## Next

[Connect a guitar](connect-a-guitar.md), or tap the neck on the screen and [play](play-and-change-sounds.md).
