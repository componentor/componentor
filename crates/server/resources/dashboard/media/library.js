// The library: uploading, searching while someone types, and what is done to several pictures at once. The page shows itself
// again from the server after each change, so what it says is always what is stored.
import { refresh } from '../refresh.js';
import { api } from './api.js';
import { $, $$, counted, toast, words } from './common.js';
import { dropping } from './drop.js';
import { sendTo } from './send.js';
import { Uploads } from './uploads.js';

/** How long someone stops typing before the search begins, in milliseconds. */
const PAUSE = 250;

const page = $('[data-library-page]');
const tileOf = (id) => $(`[data-tile][data-key="${id}"]`, page);

if ($('[data-uploads]', page)) {
  const uploads = new Uploads({
    send: sendTo((file) => `/api/v1/media?name=${encodeURIComponent(file.name)}`, $('[data-uploads]', page).dataset),
    arrived: async ({ id }) => {
      await refresh();
      tileOf(id)?.classList.add('is-new');
    },
  });
  // The fields and the buttons come and go with what the library holds.
  document.addEventListener('change', ({ target }) => {
    if (!target.matches('[data-files="library"]')) return;
    uploads.take([...target.files]);
    target.value = '';
  });
  document.addEventListener('click', ({ target }) => {
    const button = target.closest('[data-pick]');
    if (button) $(`[data-from="${button.dataset.pick}"]`, page).click();
  });
  const curtain = $('[data-drop-window]', page);
  dropping((event) => (curtain.hidden = !event), (files) => uploads.take(files));
}

/* Searching. The address follows, so that the way back and a new window show the same. */
let pause;
const search = () => {
  clearTimeout(pause);
  const field = $('[data-search]', page);
  const address = new URL(location.href);
  for (const name of ['after', 'before', 'search']) address.searchParams.delete(name);
  if (field.value.trim()) address.searchParams.set('search', field.value.trim());
  if (address.href === location.href) return;
  history.replaceState(null, '', address);
  refresh();
};
page.addEventListener('input', ({ target }) => {
  if (!target.matches('[data-search]')) return;
  clearTimeout(pause);
  pause = setTimeout(search, PAUSE);
});
$('#filter', page).addEventListener('submit', (event) => {
  if (document.activeElement?.matches('[data-search]') !== true) return;
  event.preventDefault();
  search();
});

/* Several at once */
const chosen = () => $$('[data-row]:checked', page).map(({ value }) => value);
const empty = () => $('c-list form', page)?.reset();

/** Do the same to each, and show what came of it. Gives those that it worked for. */
const each = async (ids, action) => {
  const answers = await Promise.all(ids.map((id) => api('POST', `/media/${id}/${action}`)));
  await refresh();
  const done = ids.filter((_, index) => answers[index].ok);
  return done;
};

const toTrash = async (ids) => {
  const done = await each(ids, 'trash');
  empty();
  if (!done.length) {
    toast(words('failed'));
    return;
  }
  toast(counted(words('trashedOne'), words('trashed'), done.length), async () => {
    const back = await each(done, 'restore');
    toast(words(back.length === done.length ? 'restored' : 'failed'));
  });
};

const ask = $('#trash-many');
let asked = [];
/** Pages that use any of them are named first. */
const askFirst = async (ids) => {
  const { ok, json } = await api('GET', `/media/uses?ids=${ids.join(',')}`);
  if (!ok) {
    toast(words('failed'));
    return;
  }
  const { entries, others } = json;
  if (!entries.length && !others) {
    await toTrash(ids);
    return;
  }
  asked = ids;
  $('[data-used-by]', ask).replaceChildren(...entries.map(({ id, title }) => {
    const item = document.createElement('li');
    const link = document.createElement('a');
    Object.assign(link, { href: `/dashboard/entries/${id}`, textContent: title });
    item.append(link);
    return item;
  }));
  const more = $('[data-used-more]', ask);
  more.hidden = !others;
  more.textContent = more.dataset.usedMore.replace('#', others);
  ask.returnValue = '';
  ask.showModal();
};
ask.addEventListener('close', () => ask.returnValue === 'trash' && toTrash(asked));

page.addEventListener('click', ({ target }) => {
  if (!target.closest('[data-download-chosen]')) return;
  for (const id of chosen()) {
    const link = document.createElement('a');
    Object.assign(link, { href: `/api/v1/media/${id}/original`, download: '' });
    link.click();
  }
});
page.addEventListener('submit', (event) => {
  if (!event.submitter?.matches('[data-trash-chosen]')) return;
  event.preventDefault();
  const ids = chosen();
  if (ids.length) askFirst(ids);
});
