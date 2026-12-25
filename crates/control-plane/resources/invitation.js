// An invitation link has its code after the `#`, which never leaves the browser by itself. This sends it on, and takes
// it out of the address and the history. Without scripts, people paste the link into the form.
const link = document.querySelector('form[data-from-address]');
if (link) {
  const sendOn = () => {
    if (location.hash.length < 2 || location.hash === '#main') return;
    link.elements.code.value = location.hash.slice(1);
    history.replaceState(null, '', location.pathname);
    link.requestSubmit();
  };
  addEventListener('hashchange', sendOn);
  sendOn();
}

// Copies a new link. Without scripts there's no such button, and the link is there to be selected.
const copy = document.querySelector('button[data-copy]');
if (copy && navigator.clipboard) {
  const field = document.getElementById(copy.dataset.copy);
  copy.hidden = false;
  copy.addEventListener('click', async () => {
    const said = document.getElementById('copied');
    try {
      await navigator.clipboard.writeText(field.value);
      said.textContent = 'The link is copied.';
    } catch {
      field.select();
      said.textContent = 'Your browser didn’t allow that. The link is selected, so you can copy it yourself.';
    }
  });
}
