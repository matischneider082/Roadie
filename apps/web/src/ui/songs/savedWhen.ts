const MINUTE = 60_000;
const DAY = 24 * 60 * MINUTE;

/** When a song was last saved, the way people say it. */
export function savedWhen(savedAt: number, now: number): string {
  const ago = now - savedAt;
  if (ago < 2 * MINUTE) return 'Just now';
  if (ago < 60 * MINUTE) return `${Math.floor(ago / MINUTE)} minutes ago`;
  const date = new Date(savedAt);
  const time = date.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
  if (date.toDateString() === new Date(now).toDateString()) return `Today, ${time}`;
  if (date.toDateString() === new Date(now - DAY).toDateString()) return `Yesterday, ${time}`;
  return date.toLocaleDateString([], { day: 'numeric', month: 'long', year: 'numeric' });
}
