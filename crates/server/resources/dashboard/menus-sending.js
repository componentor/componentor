// Sends the forms of a menu without leaving its page, one after the other, and says what came of it.
//
// What a person does here goes in the order that they did it, also when it leads to another page. A browser stops the
// requests of a page as soon as it's on the way to the next, so going there waits for its turn too.
import { refresh } from './refresh.js';

export const $ = (selector, from = document) => from.querySelector(selector);

/** What a page says at its top: the words, whether something was wrong, the new item that it's about, and the form that takes back what was done. */
export function noticeOf(page) {
  const notice = $('.app-content > .notice', page);
  if (!notice) return null;
  const form = $('form', notice);
  return {
    text: $('p', notice).textContent.trim(),
    isProblem: notice.matches('.notice-danger'),
    about: notice.dataset.about,
    undo: form && { label: form.textContent.trim(), address: form.getAttribute('action'), fields: [...new FormData(form)] },
  };
}

let last = Promise.resolve();
/** How much hasn't been answered yet. */
let waiting = 0;
/** Do `work` when everything before it is done. */
export function inTurn(work) {
  waiting += 1;
  last = last.then(work, work).finally(() => (waiting -= 1));
  return last;
}

/** Whether the person is on the way to another page. What the browser stops because of that isn't lost, and they go where
 * they chose. */
let isLeaving = false;
addEventListener('beforeunload', () => (isLeaving = true));
addEventListener('pageshow', ({ persisted }) => {
  if (!persisted) return;
  // They came back to the page as they left it.
  [isLeaving, waiting, last] = [false, 0, Promise.resolve()];
});

/** A form that is on its way to another page. */
let sentOff = null;
/** Go to another page once everything is sent. Nothing comes after it. */
const leave = (go) => inTurn(() => {
  go();
  return new Promise(() => {});
});

/** Do `work` when it's its turn, for someone who stays on this page. */
export function stay(work) {
  isLeaving = false;
  return inTurn(work);
}

/** Send a form as the browser would. Gives the next page, or nothing when this one is being left. */
export async function post(address, fields) {
  // It arrives, also when the page is left meanwhile.
  const answer = await fetch(address, { method: 'POST', body: new URLSearchParams([...fields, ['by_script', 'yes']]), keepalive: true }).catch(() => null);
  const isHere = answer?.ok && new URL(answer.url).pathname.startsWith(location.pathname);
  const text = isHere && (await answer.text().catch(() => null));
  if (text) return new DOMParser().parseFromString(text, 'text/html');
  // Nobody answered. The browser's own way says so better, and nothing is lost by showing the page again.
  if (!isLeaving) location.assign(answer?.redirected && !isHere ? answer.url : location.href);
  return null;
}

/** Send a form in its turn, and bring the page up to date. `read` gives its fields, and is asked by then: what a form says
 * about the menu, such as its version, is about the menu after everything that was done before. What the next page would say
 * is said here, by `wrong` when something was wrong. Whether it was done. `done` comes before the page is up to date. */
export function send(address, read, { done, wrong = say } = {}) {
  const didThen = did;
  return stay(async () => {
    const page = await post(address, read());
    if (!page) return false;
    const notice = noticeOf(page);
    if (notice?.isProblem) wrong(notice.text);
    else {
      // What was said before isn't about what is here now.
      for (const toast of document.querySelectorAll('c-toasts .toast')) toast.remove();
      if (notice) say(notice.text, notice.undo);
      done?.();
    }
    await refresh();
    if (notice?.about) point([notice.about], didThen);
    return !notice?.isProblem;
  });
}

/** The fields of a form as they are now, with the button that was pressed. */
export const fieldsOf = (form, submitter) => [...new FormData(form), ...(submitter?.name ? [[submitter.name, submitter.value]] : [])];

document.addEventListener('submit', (event) => {
  const { target: form, submitter } = event;
  if (!waiting || form === sentOff || form.method !== 'post' || form.matches('[data-stay], #picker form')) return;
  event.preventDefault();
  leave(() => {
    sentOff = form;
    form.requestSubmit(submitter);
  });
});

document.addEventListener('click', (event) => {
  const link = event.target.closest?.('a[href]');
  if (!link || !waiting || link.matches('[data-pick], [data-choose]') || event.button || event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
  event.preventDefault();
  leave(() => location.assign(link.href));
});

export function say(text, undo) {
  const toasts = $('c-toasts');
  if (toasts?.show) toasts.show(text, undo && { label: undo.label, run: () => send(undo.address, () => undo.fields) });
  else $('[data-live-said]').textContent = text;
}

export const rowOf = (id) => $(`[data-tree] > [data-key="${CSS.escape(id)}"]`);

/** How often the person has pressed something. */
export let did = 0;
for (const name of ['pointerdown', 'keydown']) addEventListener(name, () => (did += 1), { capture: true });

/** Show where new items are: all are marked for a moment, and the last one comes into view and is where the person goes on.
 * They stay where they are when they've done something else since `didThen`. */
export function point(ids, didThen) {
  const rows = ids.map(rowOf).filter(Boolean);
  if (!rows.length) return;
  for (const row of rows) {
    row.classList.add('is-new');
    row.addEventListener('animationend', () => row.classList.remove('is-new'), { once: true });
  }
  if (did !== didThen) return;
  $('.tree-open', rows.at(-1)).focus({ preventScroll: true });
  rows.at(-1).scrollIntoView({ block: 'nearest', behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'instant' : 'smooth' });
}

/** Say where an item is now, for whoever can't see it. */
export function tell(id) {
  const row = rowOf(id);
  if (row) $('[data-moved]').textContent = `${row.dataset.name}: ${$('[data-at]', row).textContent}`;
}
