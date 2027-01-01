// What the pages of the two books can do besides being read. Everything that is in them is there without this as well.

/** An old address of something that stands on another page since ends at a link to it, and goes on from there by itself. */
function goOn() {
  const old = [...document.querySelectorAll('.elsewhere li')].find(({ id }) => location.hash === `#${id}`);
  if (old) location.replace(old.querySelector('a').href);
}
addEventListener('hashchange', goOn);
goOn();

/** The contents, beside the text or over it: they show where the open page is, and make way for the part one chose. */
const contents = document.getElementById('contents');
const here = contents.querySelector('[aria-current]');
let over = false;
function show() {
  const box = here.offsetParent;
  // The list begins at its beginning as long as the open page is well inside it.
  if (box) box.scrollTop = here.offsetTop > box.clientHeight * 0.6 ? here.offsetTop - box.clientHeight / 3 : 0;
}
contents.addEventListener('toggle', ({ newState }) => {
  over = newState === 'open';
  if (over) show();
});
contents.addEventListener('click', ({ target }) => {
  if (over && target.closest('a[href^="#"]')) contents.hidePopover();
});
show();

/** Commands to take along with one press. */
for (const box of document.querySelectorAll('.snippet:not(.drawn)')) {
  const code = box.querySelector('code');
  const button = document.createElement('button');
  button.type = 'button';
  button.className = 'copy';
  button.ariaLive = 'polite';
  button.textContent = 'Copy';
  let back;
  button.addEventListener('click', async () => {
    try {
      await navigator.clipboard.writeText(code.textContent.trimEnd());
      button.textContent = 'Copied';
    } catch {
      // Then it is marked at least, for the copying one is used to.
      getSelection().selectAllChildren(code);
      button.textContent = 'Not copied';
    }
    clearTimeout(back);
    back = setTimeout(() => (button.textContent = 'Copy'), 3000);
  });
  box.append(button);
}

/** A block that goes on beyond its edge shows it, is a stop for the Tab key, and is called what the heading over it says. */
let heading;
for (const one of document.querySelectorAll('.text :is(h1, h2, h3, pre)')) {
  if (!one.matches('pre')) {
    heading = one.textContent;
    continue;
  }
  const name = heading;
  const look = () => {
    const more = one.scrollWidth - one.clientWidth;
    one.classList.toggle('goes-on', more - one.scrollLeft > 1);
    for (const [key, value] of Object.entries({ tabindex: 0, role: 'region', 'aria-label': name })) {
      if (more > 1) one.setAttribute(key, value);
      else one.removeAttribute(key);
    }
  };
  new ResizeObserver(look).observe(one);
  one.addEventListener('scroll', look);
}

/** The ticks in a list of tasks stay in this browser, by the words of each task. */
const tasks = [...document.querySelectorAll('.task')].map((item) => ({ box: item.querySelector('input'), words: item.textContent.trim() }));
if (tasks.length) {
  const KEY = `roadie-website-ticks:${location.pathname}`;
  const line = document.createElement('p');
  const about = document.createElement('span');
  const clear = document.createElement('button');
  line.className = 'ticks';
  clear.type = 'button';
  clear.className = 'button';
  clear.textContent = 'Clear all ticks';
  line.append(about, clear);
  document.querySelector('.text h1 + p').after(line);

  const keep = () => {
    const ticked = tasks.filter(({ box }) => box.checked).map(({ words }) => words);
    clear.hidden = ticked.length === 0;
    try {
      if (ticked.length) localStorage.setItem(KEY, JSON.stringify(ticked));
      else localStorage.removeItem(KEY);
      about.textContent = 'Your ticks stay in this browser until you clear them.';
    } catch {
      about.textContent = 'This browser keeps nothing for this page. Your ticks are gone when you leave it.';
    }
  };
  let before = [];
  try {
    before = JSON.parse(localStorage.getItem(KEY)) ?? [];
  } catch {
    // Nothing can be kept here, which keep() says.
  }
  for (const { box, words } of tasks) {
    box.checked = before.includes(words);
    box.addEventListener('change', keep);
  }
  clear.addEventListener('click', () => {
    for (const { box } of tasks) box.checked = false;
    keep();
  });
  keep();
}
