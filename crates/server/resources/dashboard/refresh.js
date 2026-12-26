// Brings the title and the parts of a page with `data-live` up to date, without loading it again.
//
// The page is asked for once more, and only what the server now says differently is changed. Everything else is left as
// it is: what is typed or chosen, the open menu, the focus, and what scripts have added. A window that someone has open
// stays as it was too (see `meanwhile.js`).
import { hold, isLost, isOpen, lose, release } from './meanwhile.js';
import { showTimes } from './times.js';

/** What the server sent last, for each part. This runs before any other script has changed the page. */
const sent = new Map([...document.querySelectorAll('[data-live]')].map((part) => [part.dataset.live, part.cloneNode(true)]));

let { title } = document;

/** Whether the page itself is gone, such as that of something that was deleted for good. */
export let isGone = false;

/** The question that hasn't been asked yet, for everyone who wants one meanwhile. */
let next = null;
let last = Promise.resolve();

/** Get everything that is new. Whether anything was. More than one wish at a time becomes one more question.
 *
 * It ends with the first question that was asked after the wish. It doesn't wait for the wishes of others, because on a
 * busy site there is always one more. */
export function refresh() {
  next ??= last = last.then(ask, ask);
  return next;
}

function ask() {
  next = null;
  return once();
}

async function once() {
  // Nobody asked for it, so it doesn't count as using the site.
  const answer = await fetch(location.href, { headers: { 'x-by-itself': '1' }, cache: 'no-store' })
    .then((response) => {
      isGone = response.status === 404;
      return response.ok && !response.redirected ? response.text() : null;
    })
    // The connection is gone, or the page is being left. The next thing that's heard asks again.
    .catch(() => null);
  if (answer === null) return false;
  const page = new DOMParser().parseFromString(answer, 'text/html');
  let isNew = page.title !== title;
  if (isNew) document.title = title = page.title;
  steady(() => {
    const { activeElement } = document;
    for (const part of document.querySelectorAll('[data-live]')) {
      const name = part.dataset.live;
      const next = page.querySelector(`[data-live="${name}"]`);
      const before = sent.get(name);
      if (!next || !before || before.isEqualNode(next)) continue;
      isNew = true;
      sent.set(name, next.cloneNode(true));
      update(part, before, next);
      showTimes(part);
    }
    if (document.activeElement !== activeElement && activeElement.isConnected) activeElement.focus({ preventScroll: true });
  });
  return isNew;
}

const keyOf = (node) => (node.nodeType === Node.ELEMENT_NODE && (node.dataset?.key || node.id)) || '';

/** Make `now`, which began as `before`, what `next` is. */
function update(now, before, next) {
  if (before.isEqualNode(next)) return;
  if (now instanceof HTMLFormElement && isOpen(now)) {
    hold(now, before, next, bring);
  } else {
    if (now instanceof HTMLFormElement) release(now);
    bring(now, before, next);
  }
}

function bring(now, before, next) {
  if (now.nodeType !== Node.ELEMENT_NODE) {
    if (now.nodeValue !== next.nodeValue) now.nodeValue = next.nodeValue;
    return;
  }
  for (const { name, value } of next.attributes) if (before.getAttribute(name) !== value) now.setAttribute(name, value);
  for (const { name } of [...before.attributes]) if (!next.hasAttribute(name)) now.removeAttribute(name);
  const [here, old] = [[...now.childNodes].filter((node) => !isLost(node)), [...before.childNodes]];
  const isKnown = here.length === old.length && here.every((node, index) => node.nodeName === old[index].nodeName);
  const free = new Set(isKnown ? old.keys() : []);
  const nodes = [...next.childNodes].map((child) => {
    for (const index of free) {
      if (old[index].nodeName !== child.nodeName || keyOf(old[index]) !== keyOf(child)) continue;
      free.delete(index);
      update(here[index], old[index], child);
      return here[index];
    }
    return document.importNode(child, true);
  });
  const stays = new Set(nodes);
  for (const node of here) if (!stays.has(node) && !lose(node)) node.remove();
  nodes.forEach((node, index) => {
    if (now.childNodes[index] !== node) now.insertBefore(node, now.childNodes[index] ?? null);
  });
}

/** Do something to the page, and keep what the person looks at where it is on the screen. `find` gives the element to
 * hold on to, and gives it again after. */
export function steady(change, find = lookedAt()) {
  // Some browsers do this by themselves, and then it would be done twice.
  document.documentElement.style.overflowAnchor = 'none';
  const top = scrollY > 0 ? find()?.getBoundingClientRect().top : undefined;
  change();
  const now = top === undefined ? undefined : find();
  if (now?.isConnected) scrollBy({ top: now.getBoundingClientRect().top - top, behavior: 'instant' });
}

/** The first thing on the screen that has a name of its own. */
function lookedAt() {
  const found = [...document.querySelectorAll('[data-live] [data-key]')].find((one) => one.getBoundingClientRect().bottom > 60);
  return () => found;
}
