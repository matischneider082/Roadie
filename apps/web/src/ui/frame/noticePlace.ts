/**
 * Where a message stands. One that passes takes the place of a name for a moment: it moves nothing, and what plays,
 * stops, takes back or leads on stays free. Of the places there are, it takes the first that holds its words. Trouble
 * with the sound stays until it is over, so it takes nobody's place: it has a line of its own, the same in every view.
 */

/** It is read from the stool: two lines are better than smaller letters, and smaller letters than another place. */
const SIZES = [18, 17, 16, 15];
/** For words that no place holds. They go on below the last one. */
const LONG_SIZE = 16;
/** As high as everything that can be touched. */
const LINE = 48;
const GAP = 4;
const MARGIN = 16;
/** So much of the dimmed view is enough beside a sheet. */
const ENOUGH = 300;
/** Where there is room to spare, words are easier to read in lines that are not too long. */
const WIDE = 520;
/** What is pressed blindly or in a hurry. The state of the guitar is a word too, and gives way like a name; so does the tempo of a phone. */
const PRESSED = 'button:not(.guitar-state, .mobile-place > *), a[href], input, select, textarea, [role=slider]';

interface Place {
  /** What stands here otherwise. When its size changes, so does the place. */
  of: Element;
  left: number;
  right: number;
  top: number;
  bottom: number;
  /** Nothing stands here, so words need no body. */
  isFree?: boolean;
  /** Beside a sheet a message is only as wide as its words, and keeps to this side. */
  side?: 'left' | 'right';
}

const boxOf = (one: Element): DOMRect => one.getBoundingClientRect();

/** From the beginning of a name to whatever comes next in its line. */
function lineOf(name: Element, row: Element): Place {
  const { left, top, bottom } = boxOf(name);
  const middle = (top + bottom) / 2;
  const line: Place = { of: name, left, right: boxOf(row).right - GAP, top: middle - LINE / 2, bottom: middle + LINE / 2 };
  for (const one of row.querySelectorAll(PRESSED)) {
    const next = boxOf(one);
    const isInLine = next.width > 0 && next.left > left && next.top < line.bottom && next.bottom > line.top;
    if (isInLine && !name.contains(one)) line.right = Math.min(line.right, next.left - GAP);
  }
  return line;
}

/** What is dimmed beside it, or else its name. Close is always free. */
function ofSheet(sheet: Element): Place[] {
  const { left, right, top } = boxOf(sheet);
  const beside = { of: sheet, top: top + 8, bottom: top + 8 + LINE };
  if (left >= ENOUGH) return [{ ...beside, left: MARGIN, right: left - MARGIN, side: 'left' }];
  if (innerWidth - right >= ENOUGH) return [{ ...beside, left: right + MARGIN, right: innerWidth - MARGIN, side: 'right' }];
  const header = sheet.querySelector('.panel-header');
  return header ? [lineOf(header.querySelector('h2')!, header)] : [];
}

/** The name of the song, or on its side the names of the views. What does not fit stays left of the sound's arrows. */
function ofPhone(app: Element): Place[] {
  const song = app.querySelector('.mobile-song')!;
  const names = app.querySelector('.mobile-nav-bar')!;
  const { left, right, top, bottom } = boxOf(names);
  const first = boxOf(song);
  // On its side they stand beside the song, or below it where that is too narrow. There they can be scrolled away.
  const isAbove = Math.abs(top - first.top) < LINE / 2 || (top >= first.bottom - 1 && top < innerHeight / 2);
  const line = isAbove ? { of: names, left, right, top, bottom } : lineOf(song, song.closest('.top-bar')!);
  const arrows = app.querySelector('.sound-steps');
  return arrows ? [line, { ...line, right: Math.min(line.right, boxOf(arrows).left - GAP) }] : [line];
}

/** Below the names of the sections in Arrange, because the next tap often goes to one of them. */
function belowSections(app: Element): Place[] {
  const names = app.querySelector('.section-row');
  if (!names) return [];
  const { left, right, bottom } = boxOf(names);
  const top = bottom + 2 * GAP;
  return [{ of: names, left: left + GAP, right: Math.min(right - GAP, left + WIDE), top, bottom: top + LINE }];
}

function ofFrame(app: Element): Place[] {
  const view = app.querySelector('.view-main')!;
  const from = boxOf(view);
  const places: Place[] = [];
  const free = app.querySelector('.notice-place');
  if (free) {
    const line = lineOf(free, free.closest('.second-row')!);
    // For a guest the people stand here. What comes next may be touched a little beyond its word.
    const place = { ...line, right: Math.min(boxOf(free).right, line.right), isFree: !free.firstElementChild };
    places.push(place);
    if (line.right > place.right + MARGIN) places.push(line);
  }
  const name = app.querySelector('.sound-title h1, .create-main .create-head h1');
  const line = name && lineOf(name, name.closest('.sound-title, .create-head')!);
  // It may have been scrolled away.
  if (line && line.top >= from.top - LINE / 2 && line.top < from.bottom - LINE) places.push(line);
  const below = belowSections(app);
  if (places.length + below.length > 0) return [...places, ...below];
  return [{ of: view, left: from.left + MARGIN, right: Math.min(from.right - MARGIN, from.left + WIDE), top: from.top + 8, bottom: from.top + 8 + LINE }];
}

/** The best place first. The last one also takes what fits nowhere. */
function placesFor(message: Element): Place[] {
  const sheet = [...document.querySelectorAll('.sheet')].at(-1);
  if (sheet) return ofSheet(sheet);
  const app = message.closest('.app');
  if (!app) return [];
  return app.matches('[data-phone]') ? [...ofPhone(app), ...belowSections(app)] : ofFrame(app);
}

function put(message: HTMLElement, { left, right, top, isFree, side }: Place, size: number, whiteSpace: string): void {
  Object.assign(message.style, {
    left: `${left}px`,
    top: `${top}px`,
    width: side ? 'max-content' : `${right - left}px`,
    maxWidth: `${right - left}px`,
    fontSize: `${size}px`,
    whiteSpace,
  });
  message.toggleAttribute('data-placed', true);
  message.toggleAttribute('data-bare', !!isFree);
}

/** Puts it there and returns what it has taken the place of. */
function settle(message: HTMLElement, words: HTMLElement, isTrouble: boolean): Element | null {
  message.removeAttribute('style');
  for (const one of ['placed', 'bare', 'own-line']) message.removeAttribute(`data-${one}`);

  const places = placesFor(message);
  if (isTrouble && places[0] && !places[0].of.closest('.sheet')) {
    message.toggleAttribute('data-own-line', true);
    return places[0].of;
  }
  // Its words do not shrink beside a button, but stand out of the message.
  const fits = ({ top, bottom }: Place) => [words, message].every((one) => one.scrollWidth <= one.clientWidth) && message.offsetHeight <= bottom - top;
  for (const place of places) {
    for (const size of SIZES) {
      for (const whiteSpace of ['nowrap', 'normal']) {
        put(message, place, size, whiteSpace);
        if (!fits(place)) continue;
        if (place.side === 'right') message.style.left = `${place.right - message.offsetWidth}px`;
        return place.of;
      }
    }
  }
  const last = places.at(-1);
  if (!last) return null;
  put(message, { ...last, isFree: false }, LONG_SIZE, 'normal');
  const { offsetHeight: height, offsetWidth: width } = message;
  // Away from the edge of the window that it stands at.
  const top = last.top < innerHeight / 2 ? last.top : last.bottom - height;
  message.style.top = `${Math.max(GAP, Math.min(top, innerHeight - height - GAP))}px`;
  if (last.side === 'right') message.style.left = `${last.right - width}px`;
  return last.of;
}

/** Where the news of a footswitch stands meanwhile: below it and the names of the sections, or above it at the foot of the window. */
function leaveRoom(message: HTMLElement): void {
  const { top, bottom } = boxOf(message);
  const isAtFoot = bottom + 2 * GAP + LINE > innerHeight;
  const names = document.querySelector('.section-row');
  const below = Math.max(bottom, names ? boxOf(names).bottom : 0) + 2 * GAP;
  document.documentElement.style.setProperty('--beside-message', `${isAtFoot ? top - 2 * GAP - LINE : below}px`);
}

/** Keeps a message in its place, whatever opens, closes or changes its size around it. */
export function keepInPlace(message: HTMLElement, words: HTMLElement, isTrouble: boolean): () => void {
  let taken: Element | null = null;
  const place = () => {
    const now = settle(message, words, isTrouble);
    leaveRoom(message);
    if (now === taken) return;
    if (taken) resized.unobserve(taken);
    if (now) resized.observe(now);
    taken = now;
  };
  const resized = new ResizeObserver(place);
  resized.observe(document.documentElement);
  // Sheets are put at the end of the page.
  const opened = new MutationObserver(place);
  opened.observe(document.body, { childList: true });
  place();
  return () => {
    resized.disconnect();
    opened.disconnect();
    document.documentElement.style.removeProperty('--beside-message');
  };
}
