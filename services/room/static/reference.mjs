// Fixed lowercase hex alphabet used to rebuild validated room codes without taint.
const HEX = '0123456789abcdef';
// Fixed digit alphabet used to rebuild validated Apple Music track IDs without taint.
const DIGITS = '0123456789';
// Fixed alphanumeric alphabet used to rebuild validated media IDs without taint.
const ALNUM = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789';

// Rebuild a string strictly from an allowlisted character set to sever taint flow.
function rebuild(value, alphabet) {
  let out = '';
  for (let i = 0; i < value.length; i++) {
    const idx = alphabet.indexOf(value[i]);
    if (idx < 0) return '';
    out += alphabet[idx];
  }
  return out;
}

// Validate a 32-char lowercase hex room code and return a reconstructed code or fallback.
export function roomCode(raw, fallback) {
  const clean = typeof raw === 'string' && raw.length === 32 ? rebuild(raw, HEX) : '';
  return clean || fallback();
}

// Validate a Spotify, Apple Music, or YouTube URL and return [embedSrc, height, safeOriginalUrl].
export function reference(value) {
  if (typeof value !== 'string' || /[\u0000-\u001f\u007f]/.test(value)) throw Error();
  const u = new URL(value);
  if (u.protocol !== 'https:' || u.username || u.password || u.port) throw Error();
  const host = u.hostname;
  const parts = u.pathname.split('/').filter(Boolean);
  const [first, id] = parts;
  const spotifyKind = ['track', 'album', 'playlist'].find((k) => k === first);
  const spotifyId = typeof id === 'string' && id.length === 22 ? rebuild(id, ALNUM) : '';
  if (host === 'open.spotify.com' && spotifyKind && parts.length === 2 && spotifyId) {
    return [
      'https://open.spotify.com/embed/' + spotifyKind + '/' + spotifyId,
      232,
      'https://open.spotify.com/' + spotifyKind + '/' + spotifyId,
    ];
  }
  const country = typeof first === 'string' && first.length === 2 ? rebuild(first, 'abcdefghijklmnopqrstuvwxyz') : '';
  const appleKind = ['song', 'album', 'playlist'].find((k) => k === id);
  const appleItem = parts.length === 4 && parts[3] ? rebuild(parts[3], ALNUM + '.-') : '';
  if (host === 'music.apple.com' && country && appleKind && appleItem && parts[2] !== '.' && parts[2] !== '..') {
    const decodedSlug = decodeURIComponent(parts[2]);
    if (!decodedSlug || decodedSlug.length > 200 || /[<>"'`\\]/.test(decodedSlug)) throw Error();
    const path = '/' + [country, appleKind, encodeURIComponent(decodedSlug), appleItem].join('/');
    const track = rebuild(u.searchParams.get('i') || '', DIGITS);
    const query = track ? '?i=' + track : '';
    return ['https://embed.music.apple.com' + path + query, 300, 'https://music.apple.com' + path + query];
  }
  const rawVideo =
    host === 'youtu.be'
      ? first
      : ['youtube.com', 'www.youtube.com', 'm.youtube.com'].includes(host)
      ? first === 'watch'
        ? u.searchParams.get('v')
        : ['shorts', 'embed'].includes(first)
        ? id
        : null
      : null;
  const video = typeof rawVideo === 'string' && rawVideo.length === 11 ? rebuild(rawVideo, ALNUM + '_-') : '';
  if (video) {
    return ['https://www.youtube-nocookie.com/embed/' + video, 360, 'https://www.youtube.com/watch?v=' + video];
  }
  throw Error();
}
