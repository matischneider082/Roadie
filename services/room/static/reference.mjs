export function reference(value) {
  const u = new URL(value);
  if (u.protocol !== 'https:' || u.username || u.password || u.port) throw Error();
  const host = u.hostname;
  const parts = u.pathname.split('/').filter(Boolean);
  const [first, id] = parts;
  if (
    host === 'open.spotify.com' &&
    ['track', 'album', 'playlist'].includes(first) &&
    parts.length === 2 &&
    /^[A-Za-z0-9]{22}$/.test(id)
  ) {
    return ['https://open.spotify.com/embed/' + first + '/' + id, 232];
  }
  if (
    host === 'music.apple.com' &&
    /^[a-z]{2}$/.test(first) &&
    ['song', 'album', 'playlist'].includes(id) &&
    parts.length === 4 &&
    /^[a-zA-Z0-9.\-]+$/.test(parts[3])
  ) {
    const track = u.searchParams.get('i') || '';
    return ['https://embed.music.apple.com' + u.pathname + (/^\d+$/.test(track) ? '?i=' + track : ''), 300];
  }
  const video =
    host === 'youtu.be'
      ? first
      : ['youtube.com', 'www.youtube.com', 'm.youtube.com'].includes(host)
      ? first === 'watch'
        ? u.searchParams.get('v')
        : ['shorts', 'embed'].includes(first)
        ? id
        : null
      : null;
  if (video && /^[\w-]{11}$/.test(video)) return ['https://www.youtube-nocookie.com/embed/' + video, 360];
  throw Error();
}
