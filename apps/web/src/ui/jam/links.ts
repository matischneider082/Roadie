/** Where the pages about the app live. The same addresses as in `site/build.mjs`. */
const HOME = 'https://getroadie.cloud/';

/** For whoever has just arrived. */
export const WHAT_IT_IS = `${HOME}guide/what-roadie-is/`;
/** How to get the desktop app. */
export const GET_APP = `${HOME}guide/get-roadie/`;
/** The browser version, for a guest who wants to play on. */
export const PLAY_HERE = import.meta.env.VITE_STUDIO_SYNC === '1' && typeof location !== 'undefined' && location.protocol === 'https:'
  ? location.origin + '/'
  : HOME + 'play/';
/** What guests want to know about a live session. */
export const ABOUT_SESSIONS = `${HOME}guide/live-sessions/`;
/** One page of the guide, by its name in `docs/guide`, or a part of it, by its heading. */
export const guidePage = (page: string, part = ''): string => `${HOME}guide/${page}/${part && `#${part}`}`;
