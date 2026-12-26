/** Where the pages about the app live. The same addresses as in `site/build.mjs`. */
const HOME = 'https://getroadie.cloud/';

/** How to get the desktop app. */
export const GET_APP = `${HOME}guide/get-roadie/`;
/** The browser version, for a guest who wants to play on. */
export const PLAY_HERE = import.meta.env.VITE_STUDIO_SYNC === '1' && typeof location !== 'undefined' && location.protocol === 'https:'
  ? location.origin + '/'
  : 'https://getroadie.studio/';
