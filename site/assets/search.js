// Search over all pages, with an index made when the site was built. It is fetched when the field is first used.
const box = document.getElementById('search');
const field = document.getElementById('wanted');
const found = document.getElementById('found');
const root = box.dataset.root;
let index;

const words = (text) => text.toLowerCase().replaceAll('wi-fi', 'wifi').match(/[\p{L}\p{N}]+/gu) ?? [];
const load = () => (index ??= fetch(`${root}search.json`).then((file) => file.json()));

/** Every word must be found; titles count more than headings, headings more than text. */
function score([title, heading, , text], wanted) {
  let sum = 0;
  for (const word of wanted) {
    const hit = [title, heading, text].map((part) => words(part).filter((w) => w.startsWith(word)).length);
    if (!hit.some(Boolean)) return 0;
    sum += (hit[0] ? 6 : 0) + (hit[1] ? 9 : 0) + Math.min(hit[2], 4);
  }
  return sum;
}

function excerpt(text, wanted) {
  const at = wanted.map((word) => text.toLowerCase().search(new RegExp(`(?<![\\p{L}\\p{N}])${word}`, 'u'))).find((i) => i >= 0) ?? 0;
  const from = at < 40 ? 0 : text.indexOf(' ', at - 40) + 1;
  const part = text.slice(from, from + 110);
  const cut = text.length > from + 110;
  return `${from ? '... ' : ''}${cut ? part.slice(0, part.lastIndexOf(' ')) : part}${cut ? ' ...' : ''}`;
}

field.addEventListener('focus', load, { once: true });
field.addEventListener('input', async () => {
  const wanted = words(field.value);
  if (wanted.length === 0) return found.replaceChildren();
  const best = (await load())
    .map((entry) => ({ entry, score: score(entry, wanted) }))
    .filter((hit) => hit.score > 0)
    .sort((a, b) => b.score - a.score)
    .slice(0, 8);
  const list = document.createElement(best.length ? 'ol' : 'p');
  if (best.length === 0) list.textContent = 'Nothing found. Try another word, or fewer.';
  for (const { entry: [title, heading, url, text] } of best) {
    const link = document.createElement('a');
    const strong = document.createElement('strong');
    const about = document.createElement('span');
    link.href = root + url;
    strong.textContent = heading || title;
    about.textContent = `${heading ? `${title}: ` : ''}${excerpt(text, wanted)}`;
    link.append(strong, about);
    const item = document.createElement('li');
    item.append(link);
    list.append(item);
  }
  found.replaceChildren(list);
});
box.hidden = false;
