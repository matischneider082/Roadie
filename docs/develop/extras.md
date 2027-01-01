# Extras

An extra is a part of the app that can be switched on and off as a whole, such as another look. Try it: open **Layout** beside Mix and turn on **The band**, then **Graphite look**. Go to Arrange and play a song. Turn both off again, and everything is as it was. On a phone the switches are under **Menu**.

An extra is off until somebody turns it on. The app is complete without it. The choice stays on the device: it does not go into a song, a session or an undo step. So far there are extras in the browser app only.

| Extra | What it is | Where it lives |
|---|---|---|
| Graphite look | The same tokens with other values, for styles and canvas alike | `:root[data-graphite]` in [tokens.css](../../apps/web/src/ui/tokens.css) and `PALETTES` in [palette.ts](../../apps/web/src/ui/controls/palette.ts) |
| The band | A roadie for each track, at the foot of Arrange and Mix (on phones of Arrange only), and the sheet that changes how yours looks | [apps/web/src/ui/band](../../apps/web/src/ui/band) |

## Add one

1. Add it to `EXTRAS` in [extras.ts](../../apps/web/src/ui/extras/extras.ts). Both places with switches show it.
2. Put what it is into a folder of its own, and mount it with one line that asks `useExtra`. Load it with `lazy` and put a `Boundary` around it, as [BandPlace.tsx](../../apps/web/src/ui/band/BandPlace.tsx) does: whoever does not use it downloads nothing for it while opening the app, and if it fails the view goes on.
3. If something has to happen when it is switched, use `changed`. It is also called when the app opens with it on.
4. Test that nothing is left when it is off. `extras` in [app.look.ts](../../apps/web/test/look/app.look.ts) compares the view before and after.

## Take one out

Delete its entry in `EXTRAS`, its folder and the lines that mount it. For the band those are two `<BandPlace />`, in Arrange and Mix, and its `--band-` and `--dye-` tokens. For the graphite look it is its block in `tokens.css` and its entry in `PALETTES`.

## The band

- **Who plays what.** `instrumentFor` in [instruments.ts](../../apps/web/src/ui/band/instruments.ts) goes by what makes the sound, never by its name. A drum machine gets pads, and a bass that is a synthesizer gets keys. What has no picture of its own, such as a flute or a harmonica, is played on keys.
- **You** are at the track you play. A tap on somebody else arms their track, as its name in Mix does.
- **Movement** follows the tempo and is as large as the track is loud, so whoever is silent stands still. Muted ones sleep. With reduced motion nobody moves.
- **A new instrument** needs a picture of 1014 x 357 lying down, with nothing around it, and an entry in `INSTRUMENTS`. The instrument comes first: place it so that it fills the field, then seat its player behind it so that the window with the eyes stays free.
- **A new shape or hair** is a line of measurements in [shapes.ts](../../apps/web/src/ui/band/shapes.ts). Hair follows the edge of whatever body it is on.

The pictures were drawn by code made for Roadie and come under its licence. That code is not in the repository yet, so for now a picture can be replaced but not changed from here.

A build for offline use lists every file, so the installed app keeps the pictures (about 370 KB) even while the band is off.
