// The front page keeps one way into the app in sight: the header has a button as long as none of those on the page is in
// the window, or while the header covers it.
const header = document.querySelector('.bar');
const play = header.querySelector('.play');
const inSight = new Set();
const look = new IntersectionObserver(
  (changes) => {
    for (const { target, isIntersecting } of changes) inSight[isIntersecting ? 'add' : 'delete'](target);
    play.classList.toggle('needed', inSight.size === 0);
  },
  { rootMargin: `-${header.offsetHeight}px 0px 0px` },
);
for (const button of document.querySelectorAll('main .button.first')) look.observe(button);
