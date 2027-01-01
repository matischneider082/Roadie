# Workspace layout and clips

Try the change with the on-screen keys. Choose **Layout**, move the instrument to the top, then swap Tone with Sustain. Changing the leftmost slider should now change Sustain. **Reset layout** should restore Tone without changing either value or creating an undo step. Until the panel is closed, the same button takes the reset back (**Put my layout back**).

## Add a snap position

1. Pick a stable setting and a default that keeps the current arrangement. In the browser add a row to `docks` in [workspace.ts](../../apps/web/src/ui/frame/workspace.ts) and its key to a group in `dockGroups`. The first destination is the default. The editor supplies tap and keyboard controls. In the desktop app add the setting to `Workspace` in [files.rs](../../apps/native/src/files.rs), its name to `SIDED` and its value to `Editor::places` in [layout.rs](../../apps/native/src/ui/layout.rs). The panel keeps the place where it opened, in the part of the window that no arrangement of the bars covers.
2. Position the region in each host. On the web expose a data attribute in [App.tsx](../../apps/web/src/ui/App.tsx) and place the existing element in [layout.css](../../apps/web/src/ui/frame/layout.css). On desktop move the rectangle used for painting and input together. [Play](../../apps/native/src/ui/play/mod.rs) does this in `Layout::place`.
3. Keep preferences on the device. The browser uses `roadie.workspace.v1` and `roadie.folded`. Desktop settings omit the workspace when it is at its defaults. A missing, repeated or out-of-range slot resets the affected order. Keep control identifiers stable when the order changes. A slot is only a display position.
4. Exercise the default and moved positions at 1180 × 720 and 1536 × 864, with Roadie beside the view and with each panel folded. Check that a held note ends when you hide the instrument. Save, reopen and reset the layout. Include the window size and steps in a bug report.

The six sliders and the Hands-free learning list have separate orders. In the desktop app both are arranged in **Layout**. In the browser app the learning list is arranged where its commands are taught (**Teach a pedal or knob** in the panel leads there), with **Change the order**, and **Reset layout** leaves it alone. Each slider reads and writes its original macro index. Each learning button still sends the original remote command. Rearranging either list never writes to the song or forgets a controller.

## Record a clip

In the [browser recorder](../../apps/web/src/core/clip.ts), only the neck or keys canvas reaches the encoder. Video takes audio from a second output of the worklet. GIF uses a shared colour palette. The recorder stops at 15 seconds and releases media tracks when finished.

The [desktop recorder](../../apps/native/src/studio/clip.rs) crops the window to the instrument and skips covered frames. A bounded ring carries mono output samples from the audio callback. A worker invokes FFmpeg with a fixed argument list, writes into a temporary directory and copies the finished result to the chosen file. FFmpeg is a separate installation. No FFmpeg binary ships with the app.

## Run focused tests

From the repository root, run the desktop checks. The last test needs FFmpeg with libx264 and AAC, plus ffprobe.

```sh
cargo test -p roadie --lib workspace_moves
cargo test -p roadie --lib clip_
cargo test -p roadie --lib clip_formats -- --ignored
```

From `apps/web`, build the shared core and run the browser tests. Set `BROWSER_PATH` to Chrome or Edge if discovery needs help.

```sh
npm run wasm
npm test
npm run test:look -- -t 'snaps controls|looping GIF'
```
