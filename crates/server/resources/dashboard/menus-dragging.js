// Moving an item of a menu with a mouse, a pen or a finger. The grip moves it at once. The rest of its row does too with a
// mouse, and with a finger once it has been held for a moment: until then it scrolls the page.
//
// Up and down choose what it's between, and sideways how far in it is. The ghost says in words what it lands under, a line
// shows where, and the one that it will be under has a frame.
import { follow } from './ghost.js';
import { $, rowOf, send, tell } from './menus-sending.js';
import { refresh } from './refresh.js';

/** How far the pointer goes before a press is a drag, and how far a finger may move while it's held. */
const [NEAR, STILL] = [5, 10];
/** How long a finger is held on a row to lift it, in milliseconds. */
const HOLD = 350;
/** How far from the edges of the window the page begins to scroll, and how fast it is at the edge. */
const [TOP, BOTTOM, SPEED] = [110, 80, 16];
/** How many levels a menu has. */
const LEVELS = 3;

const made = (tag, className, textContent = '') => Object.assign(document.createElement(tag), { className, textContent });

/** Where an item lands: between two others, as far in as the pointer has gone sideways. The list is read each time,
 * because others can change it meanwhile. */
class Landing {
  constructor(row) {
    this.id = row.dataset.key;
    this.tree = row.parentElement;
    this.level = Number(row.dataset.level);
    this.tree.classList.add('is-sorting');
    this.step = parseFloat(getComputedStyle(this.tree).getPropertyValue('--step')) * parseFloat(getComputedStyle(document.documentElement).fontSize);
    this.line = made('div', 'drop-line');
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
    // A hand never goes straight up or down, so another level takes most of a step.
    const steps = Math.trunc(sideways / this.step + Math.sign(sideways) * 0.25);
    const level = Math.min(most, Math.max(least, this.level + steps));
    const isPossible = level + this.depth <= LEVELS;
    const parent = level ? this.others.slice(0, at).findLast((one) => levelOf(one) === level - 1) : null;
    return { above, below, level, isPossible, parent, before: below && levelOf(below) === level ? below.dataset.key : '' };
  }

  /** Show it on the page, and give it in words. */
  show({ above, below, level, isPossible, parent }) {
    this.line.hidden = !isPossible;
    const { top, left, width } = this.tree.getBoundingClientRect();
    const y = above ? above.getBoundingClientRect().bottom : below?.getBoundingClientRect().top ?? top;
    const x = level * this.step + 8;
    Object.assign(this.line.style, { top: `${y}px`, left: `${left + x}px`, width: `${width - x}px` });
    if (!this.line.isConnected) document.body.append(this.line);
    for (const one of this.others) one.classList.toggle('is-parent', isPossible && one === parent);
    const { under, top: first, nowhere } = this.tree.dataset;
    if (!isPossible) return nowhere;
    return parent ? under.replace('#', () => parent.dataset.name) : first;
  }

  /** Nothing is dragged any more. */
  leave() {
    this.line.remove();
    this.tree.classList.remove('is-sorting');
    for (const one of this.tree.querySelectorAll('.is-parent')) one.classList.remove('is-parent');
  }

  /** The item is where it stays. */
  end() {
    for (const one of this.tree.querySelectorAll('.is-moving')) one.classList.remove('is-moving');
  }
}

/** A pointer that went down on an item. There is one at a time, and it stays until the next: what the browser makes of it
 * after it's let go, such as a click, is still about it. */
class Press {
  constructor(down, row, isAtOnce) {
    this.down = down;
    this.at = down;
    this.id = row.dataset.key;
    this.isAtOnce = isAtOnce;
    this.isLifted = false;
    this.stop = new AbortController();
    if (!isAtOnce) this.timer = setTimeout(() => this.lift(), HOLD);
    const { signal } = this.stop;
    const mine = (does) => (event) => event.pointerId === down.pointerId && does(event);
    addEventListener('pointermove', mine((event) => this.move(event)), { signal });
    addEventListener('pointerup', mine(() => this.end(true)), { signal });
    addEventListener('pointercancel', mine(() => this.end(false)), { signal });
    // Somebody else moved something: the line goes along.
    document.addEventListener('live', () => this.ghost && refresh().then(() => this.ghost && this.show()), { signal });
    addEventListener('keydown', (event) => {
      if (event.key !== 'Escape' || !this.ghost) return;
      event.preventDefault();
      event.stopPropagation();
      this.end(false);
    }, { signal, capture: true });
  }

  move(event) {
    // It was let go where nobody could hear it.
    if (!event.buttons) {
      this.end(false);
      return;
    }
    this.at = event;
    const { down, at } = this;
    const away = Math.hypot(at.clientX - down.clientX, at.clientY - down.clientY);
    if (!this.ghost && !this.isAtOnce) {
      // The finger scrolls.
      if (away > STILL) this.end(false);
      return;
    }
    if (!this.ghost && away < NEAR) return;
    if (!this.ghost) this.lift();
    this.show();
  }

  lift() {
    const row = rowOf(this.id);
    if (!row) return;
    this.isLifted = true;
    this.landing = new Landing(row);
    this.landing.read();
    this.ghost = made('div', 'ghost');
    this.words = made('small', '');
    const name = made('b', '', row.dataset.name);
    const along = this.landing.moving.length - 1;
    if (along) name.append(' ', made('i', 'tag', `+${along}`));
    this.ghost.append(name, this.words);
    document.body.append(this.ghost);
    document.documentElement.classList.add('is-dragging');
    this.show();
    requestAnimationFrame(() => this.scroll());
  }

  /** Where it lands. `null` when somebody else has removed it. */
  place() {
    const { at, down, landing } = this;
    return landing.read() ? landing.find(at.clientY, at.clientX - down.clientX) : null;
  }

  show() {
    const there = this.place();
    if (!there) {
      this.end(false);
      return;
    }
    const words = this.landing.show(there);
    if (this.words.textContent !== words) this.words.textContent = words;
    follow(this.ghost, this.at);
  }

  /** Near an edge of the window the page scrolls, faster the nearer it is. */
  scroll() {
    if (!this.ghost) return;
    const y = this.at.clientY;
    const [above, below] = [(TOP - y) / TOP, (y - innerHeight + BOTTOM) / BOTTOM];
    const by = Math.ceil(SPEED * Math.min(1, Math.max(above, below, 0)));
    if (by) {
      scrollBy({ top: above > 0 ? -by : by, behavior: 'instant' });
      this.show();
    }
    requestAnimationFrame(() => this.scroll());
  }

  async end(isDropped) {
    clearTimeout(this.timer);
    this.stop.abort();
    if (!this.ghost) return;
    const { id, landing } = this;
    const there = isDropped ? this.place() : null;
    this.ghost.remove();
    this.ghost = null;
    landing.leave();
    document.documentElement.classList.remove('is-dragging');
    const fields = there?.isPossible && [['item', id], ['parent', there.parent?.dataset.key ?? ''], ['before', there.before]];
    if (fields && (await send(landing.tree.dataset.tree, () => fields))) tell(id);
    landing.end();
    if (rowOf(id)) $('[data-grip]', rowOf(id)).focus({ preventScroll: true });
  }
}

let press = null;
document.addEventListener('pointerdown', (event) => {
  // Another finger isn't about the one that drags.
  if (!event.isPrimary) return;
  press?.end(false);
  press = null;
  const row = event.target.closest?.('.tree-item');
  if (!row || event.button || event.target.closest('dialog, .menu-holder')) return;
  press = new Press(event, row, event.pointerType === 'mouse' || Boolean(event.target.closest('[data-grip]')));
});

// A finger that has lifted something doesn't scroll. The browser asks this before it scrolls, and only a listener that was
// there when the finger came down is asked.
document.addEventListener('touchmove', (event) => press?.ghost && event.cancelable && event.preventDefault(), { passive: false });
// And holding it is about the item, not about its text.
document.addEventListener('contextmenu', (event) => press && press.down.pointerType !== 'mouse' && event.target.closest?.('.tree-item') && event.preventDefault());
document.addEventListener('dragstart', (event) => event.target.closest?.('.tree-item') && event.preventDefault());
// Letting go of what was dragged isn't choosing it. A click without a pointer, as from the keyboard, has a `detail` of 0.
document.addEventListener('click', (event) => {
  if (!event.detail || !press?.isLifted) return;
  press = null;
  event.preventDefault();
  event.stopPropagation();
}, { capture: true });
