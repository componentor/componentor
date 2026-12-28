// The page Menus. Every change is a form of the page. This sends the forms without leaving it, one after the other, and
// adds two ways to move an item: dragging it, and the arrow keys on its handle.
import { follow } from './ghost.js';
import { refresh } from './refresh.js';

const $ = (selector, from = document) => from.querySelector(selector);

/** How far the pointer goes before a press is a drag. */
const NEAR = 5;
/** How far from the edges of the window the page begins to scroll, and how fast. */
const [TOP, BOTTOM, SPEED] = [90, 60, 9];
/** How many levels a menu has. */
const LEVELS = 3;

let last = Promise.resolve();
/** Send a form as the browser would, and bring the page up to date. What the next page would say is said here. Whether it
 * was done. `done` comes before the page is up to date. */
function send(address, fields, done) {
  last = last.then(async () => {
    const answer = await fetch(address, { method: 'POST', body: new URLSearchParams([...(Array.isArray(fields) ? fields : Object.entries(fields)), ['by_script', 'yes']]) }).catch(() => null);
    // Nobody answered. The browser's own way says so better, and nothing is lost by showing the page again.
    if (!answer?.ok || new URL(answer.url).pathname !== location.pathname) {
      location.assign(answer?.redirected ? answer.url : location.href);
      return false;
    }
    const page = new DOMParser().parseFromString(await answer.text(), 'text/html');
    const notice = $('.app-content > .notice', page);
    if (notice) say(notice.textContent.trim());
    // What was wrong before isn't any more.
    else for (const toast of document.querySelectorAll('c-toasts .toast')) toast.remove();
    const isDone = !notice?.matches('.notice-danger');
    if (isDone) done?.();
    await refresh();
    return isDone;
  });
  return last;
}

function say(text) {
  const toasts = $('c-toasts');
  if (toasts?.show) toasts.show(text);
  else $('[data-live-said]').textContent = text;
}

const rowOf = (id) => $(`[data-tree] > [data-key="${CSS.escape(id)}"]`);

/** Say where an item is now, for whoever can't see it. */
function tell(id) {
  const row = rowOf(id);
  if (row) $('[data-moved]').textContent = `${row.dataset.name}: ${$('[data-at]', row).textContent}`;
}

document.addEventListener('submit', async (event) => {
  const { target: form, submitter } = event;
  if (form.matches('[data-find]')) {
    event.preventDefault();
    find(form);
    return;
  }
  if (!form.matches('[data-stay]')) return;
  event.preventDefault();
  const { id } = document.activeElement;
  const isDone = await send(form.action, [...new FormData(form, submitter)], () => form.closest('dialog')?.close());
  // What was chosen there is another choice now.
  if (id && document.activeElement === document.body) document.getElementById(id)?.focus({ preventScroll: true });
  if (!isDone) return;
  if (form.id === 'step') tell(submitter.value.split(':')[1]);
  else if (form.isConnected && !form.closest('dialog')) form.reset();
});

// A place shows what is chosen for it at once.
document.addEventListener('change', ({ target }) => target.matches('.menu-choice select') && target.form.requestSubmit());

// The list to add from follows what is typed. The address has it too, so the page still has it when it brings itself up to
// date.
function find(form) {
  const wanted = new FormData(form).get('find').trim();
  history.replaceState(null, '', wanted ? `?${new URLSearchParams({ find: wanted })}` : location.pathname);
  refresh();
}
document.addEventListener('input', ({ target }) => target.form?.matches('[data-find]') && find(target.form));

const KEYS = { ArrowUp: 'up', ArrowDown: 'down', ArrowLeft: 'out', ArrowRight: 'in' };
document.addEventListener('keydown', async (event) => {
  const grip = event.target.closest?.('[data-grip]');
  if (!grip || !KEYS[event.key] || event.ctrlKey || event.metaKey || event.altKey) return;
  event.preventDefault();
  const id = grip.closest('[data-key]').dataset.key;
  if (await send($('#step').action, { do: `${KEYS[event.key]}:${id}` })) tell(id);
});

document.addEventListener('pointerdown', (event) => {
  const grip = event.target.closest?.('[data-grip]');
  if (grip && !event.button && event.isPrimary) drag(event, grip.closest('[data-key]'));
});

/** Where an item lands: between two others, as far in as the pointer has gone sideways. The list is read each time,
 * because others can change it meanwhile. */
class Landing {
  constructor(row) {
    this.id = row.dataset.key;
    this.tree = row.parentElement;
    this.level = Number(row.dataset.level);
    this.step = parseFloat(getComputedStyle(this.tree).getPropertyValue('--step')) * parseFloat(getComputedStyle(document.documentElement).fontSize);
    this.line = Object.assign(document.createElement('div'), { className: 'drop-line' });
  }

  read() {
    const all = [...this.tree.querySelectorAll(':scope > [data-key]')];
    const from = all.findIndex((one) => one.dataset.key === this.id);
    if (from < 0 || !this.tree.isConnected) return false;
    const { level, depth } = all[from].dataset;
    let to = from + 1;
    while (to < all.length && Number(all[to].dataset.level) > Number(level)) to += 1;
    this.depth = Number(depth);
    /** The item with those under it. They go along. */
    this.moving = all.slice(from, to);
    this.others = [...all.slice(0, from), ...all.slice(to)];
    for (const one of all) one.classList.toggle('is-moving', this.moving.includes(one));
    return true;
  }

  find(y, sideways) {
    const index = this.others.findIndex((one) => {
      const { top, height } = one.getBoundingClientRect();
      return y < top + height / 2;
    });
    const at = index < 0 ? this.others.length : index;
    const [above, below] = [this.others[at - 1], this.others[at]];
    const levelOf = (one) => Number(one.dataset.level);
    // It can be under the one above it, and it never takes in what comes after it.
    const least = below ? levelOf(below) : 0;
    const most = Math.max(least, Math.min(above ? levelOf(above) + 1 : 0, LEVELS - this.depth));
    const level = Math.min(most, Math.max(least, this.level + Math.round(sideways / this.step)));
    const isPossible = level + this.depth <= LEVELS;
    const parent = level ? this.others.slice(0, at).findLast((one) => levelOf(one) === level - 1) : null;
    return { above, below, level, isPossible, parent: parent?.dataset.key ?? '', before: below && levelOf(below) === level ? below.dataset.key : '' };
  }

  show({ above, below, level, isPossible }) {
    this.line.hidden = !isPossible;
    const { top, left, width } = this.tree.getBoundingClientRect();
    const y = above ? above.getBoundingClientRect().bottom : below?.getBoundingClientRect().top ?? top;
    const x = level * this.step + 8;
    Object.assign(this.line.style, { top: `${y}px`, left: `${left + x}px`, width: `${width - x}px` });
    if (!this.line.isConnected) document.body.append(this.line);
  }

  end() {
    this.line.remove();
    for (const one of this.tree.querySelectorAll('.is-moving')) one.classList.remove('is-moving');
  }
}

function drag(down, row) {
  const id = row.dataset.key;
  let [at, ghost, landing] = [down, null, null];
  /** `null` when somebody else has removed it. */
  const place = () => (landing.read() ? landing.find(at.clientY, at.clientX - down.clientX) : null);
  const show = () => {
    follow(ghost, at);
    const there = place();
    if (there) landing.show(there);
    else end(false);
  };
  const scroll = () => {
    if (!ghost) return;
    const by = at.clientY < TOP ? -SPEED : at.clientY > innerHeight - BOTTOM ? SPEED : 0;
    if (by) {
      scrollBy({ top: by, behavior: 'instant' });
      show();
    }
    requestAnimationFrame(scroll);
  };
  const lift = () => {
    landing = new Landing(row);
    landing.read();
    ghost = Object.assign(document.createElement('div'), { className: 'ghost' });
    ghost.append(Object.assign(document.createElement('span'), { textContent: row.dataset.name }));
    const along = landing.moving.length - 1;
    if (along) ghost.append(Object.assign(document.createElement('i'), { className: 'tag', textContent: `+${along}` }));
    document.body.append(ghost);
    document.documentElement.classList.add('is-dragging');
    requestAnimationFrame(scroll);
  };
  const stop = new AbortController();
  const end = async (isDropped) => {
    stop.abort();
    if (!ghost) return;
    const there = isDropped ? place() : null;
    ghost.remove();
    ghost = null;
    landing.line.remove();
    document.documentElement.classList.remove('is-dragging');
    if (there?.isPossible && (await send(landing.tree.dataset.tree, { item: id, parent: there.parent, before: there.before }))) tell(id);
    landing.end();
    if (rowOf(id)) $('[data-grip]', rowOf(id)).focus({ preventScroll: true });
  };
  const { signal } = stop;
  addEventListener('pointermove', (event) => {
    if (event.pointerId !== down.pointerId) return;
    at = event;
    if (!ghost && Math.hypot(at.clientX - down.clientX, at.clientY - down.clientY) < NEAR) return;
    if (!ghost) lift();
    show();
  }, { signal });
  addEventListener('pointerup', (event) => event.pointerId === down.pointerId && end(true), { signal });
  addEventListener('pointercancel', (event) => event.pointerId === down.pointerId && end(false), { signal });
  // Somebody else moved something: the line goes along.
  document.addEventListener('live', () => ghost && refresh().then(() => ghost && show()), { signal });
  addEventListener('keydown', (event) => {
    if (event.key !== 'Escape' || !ghost) return;
    event.preventDefault();
    event.stopPropagation();
    end(false);
  }, { signal, capture: true });
}
