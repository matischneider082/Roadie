# The design system

The website and the instruments and amps in the browser app are made of the same parts: one theme, a small kit for gear, and [Astryx](https://github.com/meta/astryx), Meta's open-source library of React components, for what every app needs. [See all of it on one page](https://getroadie.cloud/design/), by day and on stage.

[The look](look.md) says what things should look like and why. This page says how to build with it.

## Where things are

| What | Where |
|---|---|
| The theme: colours, type, sizes and motion | `apps/web/src/design/theme/roadieTheme.ts` |
| What is made from it: do not edit | `roadie.css` beside it |
| The gear kit | `apps/web/src/design/gear` |
| The pages `gear/` and `design/`, and the part about gear on the front page | `apps/web/src/design/pages` |
| Pictures of the instruments | `site/pictures/guitars` and `site/pictures/gear` |
| Knobs, footswitches, valves and lamps | `apps/web/src/ui/controls` and `board`, as in the app |

## Use it

Everything stands in a `Room`. `on="stage"` is slate and `on="paper"` ivory. Without either it is as the reader prefers.

```tsx
import { Button } from '@astryxdesign/core/Button';
import { AmpCard, Room, ToneBars } from '../design/gear';

<Room on="stage">
  <AmpCard amp={ampHistoryOf('tweed')!} about="Small and warm. Breaks up early." />
  <ToneBars stats={[['Gain', 66], ['Warmth', 92]]} />
  <Button variant="primary" label="Play this amp" onClick={play} />
</Room>
```

Use `Room` and not the `Theme` of Astryx. A `Theme` also marks the whole page, and every bare heading and paragraph of the app would take its sizes.

| You need | Take |
|---|---|
| a button, link, table, heading or text | the component of Astryx |
| a link that looks like a button, on the website | the class `button` of the website |
| a link to another website, on the website | `Away`, which opens a new tab and says so |
| an amplifier with its cabinet | `AmpDrawing`, or `AmpCard` with all its facts |
| a guitar, on the website | `GuitarPicture` or `GuitarCard` |
| any other instrument, on the website | `InstrumentPicture` or `InstrumentCard` |
| an instrument, in the app | the model in the Showroom |
| numbers to compare | `ToneBars` |
| names and what they are | `SpecList`, and `CircuitMods` for the three ways to wire a head |
| finishes to choose from | `FinishPicker` in the app, `FinishChoice` on the website, where it works without a script |
| something to turn or to step on | `Knob` and `Footswitch` from `ui/controls` |

`npx @astryxdesign/cli component Button` in `apps/web` prints what a component of Astryx takes, and `npx @astryxdesign/cli component --list` which there are. The tool is not one of our packages, because it brings some with licences that are not on our list. So npm asks before it fetches it.

## Colours

Ask for a role such as `--color-text-secondary`, and never for a colour. Each role has a value for paper and one for the stage, and the browser picks. What Astryx has no name for begins with `--roadie-`: the lamp, the red of recording, the six strings, and the wood and metal of amplifiers.

The values for the stage come from `ui/controls/palette.ts`, which the canvases of the app use too. After a change there or in the theme:

```
cd apps/web
npm run theme
npm test
```

The tests stop when the theme was not built again, when it and the app mean different colours, when text on it cannot be read, or when a colour is written down anywhere else.

## The website

The website is plain HTML and forbids styles inside a page. So `npm run site` in `apps/web`, which is part of `npm run build`, draws the pages once, turns what is left of `style="..."` into classes, and gives each page a style sheet with only what is in it. `site/build.mjs` puts header and footer around them. Of these pages only `design/` has a script, for the amplifier on it that can be tried.

A part of a page for the front page goes into `apps/web/src/design/pages/render.tsx` and stands in `site/pages/front.html` as `<!-- design its-name -->`.

`site/assets/style.css` says in its first line which styles win: Astryx over the website, and the website over the plain text of the theme. Styles of the gear kit are in no layer and win over both.

## Instruments

The instruments are models in `apps/web/src/ui/showroom`: guitars, horns, keys and drums in `geometry.ts`, the violin family, flute and vibraphone in `orchestra.ts`. All are built with the tools in `mesh.ts`, and `finishes.ts` says which colours each wears. The website shows pictures of them, so after a change to a model or a colour:

```
node site/tools/gear.mjs                      all of them
node site/tools/gear.mjs archtop hearthCello  only these, by their id in encyclopedia.json
```

The outlines of the headstocks are ours, on purpose. Those of the well-known makers are their trademarks. Do not trace one, and do not add a logo or a name to it.

## When Astryx has a new version

`package.json` names one exact version of `@astryxdesign/core`. Change it, run `npx @astryxdesign/cli@<new version> upgrade --from <old version>`, then `npm run theme`, and look at the page `design/` before and after.
