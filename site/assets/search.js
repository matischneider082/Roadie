// Search over all pages, with an index made when the site was built. It is fetched when the field is first used.
const WORD = /wi-fi|[\p{L}\p{N}]+/giu;
const plain = (word) => word.toLowerCase().replace('-', '');
const words = (text) => (text.match(WORD) ?? []).map(plain);

/** They say nothing about a page, so they are asked for only when nothing else was typed. */
const SMALL = new Set('a an and are at be by can do does for from has have how i in is it its me my no of on or our the them this to was what when where which who why will with you your'.split(' '));

/** A word without its ending, so that "crackling" finds "crackles". What is left has to be a word still: "string" stays whole. */
function bare(word) {
  const cut = word
    .replace(/([b-df-hj-km-rtv-z])\1(?=(?:ing|ed)$)/, '$1')
    .replace(/(?:ies|ing|(?<!e)ed|(?<!s)s)$/, '')
    .replace(/(?<=.{4})e$/, '');
  return cut.length > 2 && /[aeiouy]/.test(cut) ? cut : word;
}

/** What people call something, and what these pages call it. */
const NAMES = new Map(
  Object.entries({
    phone: 'android iphone mobile smartphone cellphone',
    tablet: 'ipad',
    laptop: 'chromebook macbook notebook',
    cost: 'price pay paid fee trial',
    latency: 'lag laggy delay',
    crackles: 'pops popping glitch stutter',
    account: 'login password signup register',
    microphone: 'voice sing vocals',
    delete: 'erase remove uninstall',
    licence: 'license copyright',
    session: 'jam multiplayer band',
    practise: 'practice',
    colour: 'color',
  }).flatMap(([here, elsewhere]) => elsewhere.split(' ').map((name) => [bare(name), bare(here)])),
);

/** Whether all that differs is one letter: wrong, missing, too many, or in the place of its neighbour. */
function near(a, b) {
  let same = 0;
  while (same < a.length && a[same] === b[same]) same++;
  const [x, y] = [a.slice(same), b.slice(same)];
  return x.slice(1) === y.slice(1) || x.slice(1) === y || x === y.slice(1) || (x[0] === y[1] && x[1] === y[0] && x.slice(2) === y.slice(2));
}

/** Reads the index once. Then it answers what is typed with every part of a page that has all of it, the best first. */
export function reader(index) {
  const parts = index.map(([title, heading, url, text]) => ({ title, heading, url, text, in: [title, heading || title, text].map(words) }));
  const known = [...new Set([...parts.flatMap((part) => part.in.flat()), ...NAMES.keys()])];

  /** How well a word on a page answers one that was typed: 1 if it is the same, 0 if it is another. */
  function meaning(typed) {
    const root = bare(typed);
    const name = NAMES.get(root);
    const weigh = (word) => (word === typed ? 1 : word.startsWith(typed) ? 0.9 : word.startsWith(root) ? 0.8 : name && word.startsWith(name) ? 0.7 : 0);
    if (name || typed.length < 4 || known.some((word) => weigh(word) > 0)) return weigh;
    // Nobody wrote that, so it may be a mistake. It is compared with beginnings too, as the word may not be complete yet.
    const meant = known.filter((word) => [-1, 0, 1].some((more) => near(typed, word.slice(0, typed.length + more)))).flatMap((word) => [word, NAMES.get(word) ?? word]);
    return (word) => (meant.some((one) => word.startsWith(one)) ? 0.5 : 0);
  }

  /** The words around the first one that was looked for. */
  function excerpt(text, wanted) {
    const at = [...text.matchAll(WORD)].find(([word]) => wanted.some((weigh) => weigh(plain(word)) > 0))?.index ?? 0;
    const from = at < 40 ? 0 : text.indexOf(' ', at - 40) + 1;
    const cut = text.length > from + 110;
    const shown = text.slice(from, from + 110);
    return `${from ? '... ' : ''}${cut ? `${shown.slice(0, shown.lastIndexOf(' '))} ...` : shown}`;
  }

  return (text) => {
    const typed = words(text);
    const large = typed.filter((word) => !SMALL.has(word));
    const wanted = (large.length ? large : typed).map(meaning);
    if (wanted.length === 0) return [];
    const scores = parts.map(({ in: [, heading] }) => (typed.length > 1 && ` ${heading.join(' ')} `.includes(` ${typed.join(' ')} `) ? 9 : 0));
    for (const weigh of wanted) {
      // A heading counts more than the title over it, and both more than the text, however often a word is in there.
      const best = (some) => Math.max(0, ...some.map(weigh));
      const found = parts.map(({ in: [title, heading, body] }) => 6 * best(title) + 9 * best(heading) + Math.min(4, body.reduce((all, word) => all + weigh(word), 0)));
      // The fewer parts have a word, the more it says.
      const rare = Math.log(1 + parts.length / found.filter(Boolean).length);
      found.forEach((one, i) => (scores[i] = one ? scores[i] + one * rare : -Infinity));
    }
    return parts
      .map((part, i) => ({ part, score: scores[i] }))
      .filter((hit) => hit.score > 0)
      .sort((a, b) => b.score - a.score)
      .map(({ part: { title, heading, url, text: body } }) => ({ title, heading, url, about: excerpt(body, wanted) }));
  };
}

/**
 * The field on a page. It takes the keys of the search in the app: Enter opens the first hit, the arrows go through all of
 * them, and Escape comes back.
 */
function attach(box) {
  const form = box.querySelector('form');
  const field = document.getElementById('wanted');
  const count = document.getElementById('count');
  const found = document.getElementById('found');
  const { root, book } = box.dataset;
  // The open book comes first. That the others are from another one is said above them.
  const books = Object.entries({ 'guide/': 'In the guide', 'develop/': 'For developers' }).sort(([a], [b]) => (b === book) - (a === book));
  let index;
  let find;
  let saying;

  /** What did not arrive is asked for again the next time. */
  const load = () =>
    (index ??= fetch(`${root}search.json`)
      .then((file) => (file.ok ? file.json() : Promise.reject(file.status)))
      .then((parts) => (find = reader(parts)))
      .catch(() => (index = undefined)));

  /** One line, for whoever listens as well. How many there are is said when the typing is over. */
  function say(text, soon = false) {
    clearTimeout(saying);
    if (soon) saying = setTimeout(say, 500, text);
    else count.textContent = text;
  }

  function item({ title, heading, url, about }) {
    const link = document.createElement('a');
    const strong = document.createElement('strong');
    const text = document.createElement('span');
    link.href = root + url;
    strong.textContent = heading || title;
    text.textContent = `${heading ? `${title}: ` : ''}${about}`;
    link.append(strong, text);
    const one = document.createElement('li');
    one.append(link);
    return one;
  }

  async function show() {
    const typed = field.value;
    if (words(typed).length === 0) {
      say('');
      return found.replaceChildren();
    }
    if (!find) say('Searching');
    await load();
    // Somebody types on, and is answered then.
    if (typed !== field.value) return;
    if (!find) return say(`Search did not load. Check your connection and type again${book ? ', or choose a page from the list' : ''}.`);
    const hits = find(typed);
    const lists = books.flatMap(([part, name], i) => {
      const some = hits.filter(({ url }) => url.startsWith(part)).slice(0, i ? 3 : 6);
      if (some.length === 0) return [];
      const list = document.createElement('ol');
      list.append(...some.map(item));
      if (part === book) return [list];
      const title = document.createElement('p');
      title.id = `found-${i}`;
      title.textContent = name;
      list.setAttribute('aria-labelledby', title.id);
      return [title, list];
    });
    found.replaceChildren(...lists);
    const shown = found.querySelectorAll('a').length;
    const all = shown < hits.length ? `${shown} of ${hits.length}` : shown;
    say(shown ? `${all} ${hits.length === 1 ? 'result' : 'results'}` : 'Nothing found. Try another word, or fewer.', count.textContent !== 'Searching');
  }

  // The index comes when somebody reaches for the field, not before.
  field.addEventListener('focus', load);
  field.addEventListener('input', show);
  form.addEventListener('submit', async (event) => {
    event.preventDefault();
    const typed = field.value;
    await show();
    if (typed === field.value) found.querySelector('a')?.click();
  });
  box.addEventListener('keydown', (event) => {
    const stops = [field, ...found.querySelectorAll('a')];
    const at = stops.indexOf(document.activeElement);
    const to = event.key === 'Escape' && at > 0 ? 0 : at + ({ ArrowDown: 1, ArrowUp: -1 }[event.key] ?? NaN);
    if (!stops[to]) return;
    event.preventDefault();
    stops[to].focus();
  });
  box.hidden = false;
}
if (globalThis.document) attach(document.getElementById('search'));
