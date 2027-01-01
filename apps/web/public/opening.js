/**
 * For the page in index.html, before the app is there. When one of its files gets lost on the way nothing of the app
 * runs, and only this can say so. So it stands by itself, uses nothing of the app, and is written in words that a browser
 * of ten years ago understands. Once the app has drawn something, it has nothing more to do.
 */
(function () {
  var A_MOMENT_MS = 500;
  // As in opening.css, where the words about it are.
  var LONG_MS = 10000;
  var isLost = false;

  function page() {
    return document.getElementById('opening');
  }

  /** The app may have taken what a link brings along out of the address by then, and puts it back; see main.tsx. */
  function loadAgain() {
    if (typeof Event === 'function') window.dispatchEvent(new Event('reload'));
    location.reload();
  }

  /** If the browser does not say, it is not tried by itself, or it could go on for ever. */
  function isFirstTry() {
    var visit = performance.getEntriesByType && performance.getEntriesByType('navigation')[0];
    return Boolean(visit) && visit.type !== 'reload';
  }

  function offerToTryAgain() {
    var button = page().querySelector('button');
    button.onclick = loadAgain;
    button.hidden = false;
    return button;
  }

  function say(title, text) {
    page().querySelector('h1').textContent = title;
    page().querySelector('p').textContent = text;
    page().querySelector('.start-text').removeAttribute('data-waiting');
    offerToTryAgain().focus();
  }

  /**
   * A phone that goes from one network to the next loses everything that is under way, but only once. So the first time
   * nobody is asked.
   */
  function lose() {
    if (isLost) return;
    isLost = true;
    setTimeout(function () {
      if (!isFirstTry()) {
        if (page()) say('Roadie could not be loaded', 'Check your connection, then try again. Your songs are safe.');
      } else if (navigator.onLine === false) {
        // That can take long, and by then somebody may play.
        window.addEventListener('online', function () {
          if (page()) loadAgain();
        });
      } else {
        loadAgain();
      }
    }, A_MOMENT_MS);
  }

  // Files say so where they are asked for and nowhere else, hence `true`. One that is only fetched early does not matter:
  // it is asked for once more when it is needed. Without its styles the app does run, but nobody can use it.
  window.addEventListener(
    'error',
    function (event) {
      // The app has drawn something and says itself what is wrong. A page that is still being read is not that far.
      if (!page() && document.readyState !== 'loading') return;
      var file = event.target;
      if (file.tagName === 'SCRIPT' || (file.tagName === 'LINK' && file.rel === 'stylesheet')) lose();
      else if (event.error instanceof SyntaxError && String(event.filename).indexOf(location.origin) === 0) {
        say('This browser cannot run Roadie', 'Update it, or open Roadie in another one. Your songs are safe.');
      }
    },
    true
  );

  // From main.tsx, about a file that the app itself has asked for. If this takes care of it, the app has nothing to say.
  window.addEventListener('lost', function (event) {
    if (!page() || !isFirstTry()) return;
    event.preventDefault();
    lose();
  });

  setTimeout(function () {
    if (page()) offerToTryAgain();
  }, LONG_MS);
})();
