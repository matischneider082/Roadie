// A press on a picture opens it over the page, large enough to read. Without this the link leads to the file.
document.addEventListener('click', (event) => {
  const link = event.target.closest?.('a.picture');
  if (!link || event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
  event.preventDefault();
  const dialog = document.createElement('dialog');
  const close = document.createElement('button');
  const room = document.createElement('div');
  const picture = new Image();
  const shown = link.querySelector('img');
  dialog.className = 'whole';
  dialog.ariaLabel = 'Picture';
  close.type = 'button';
  close.textContent = 'Close';
  close.addEventListener('click', () => dialog.close());
  picture.alt = shown.alt;
  // A phone is shown the app as it is on a phone, and gets that picture here too.
  picture.src = shown.currentSrc || link.href;
  room.append(picture);
  dialog.append(close, room);
  dialog.addEventListener('close', () => dialog.remove());
  document.body.append(dialog);
  dialog.showModal();
});
