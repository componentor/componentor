// Moving a row of a list with a mouse, a pen or a finger: the items of a menu, and the rows in the fields of an entry. The grip
// moves it at once. The rest of the row does too with a mouse, and with a finger once it has been held for a moment: until then
// it scrolls the page.
//
// The ghost follows the pointer and says in words where it lands. What a row can be put between is up to the list: see
// `sorting`.
import { follow } from './ghost.js';
import { pressing } from './pressing.js';

/** How far the pointer goes before a press is a drag, and how far a finger may move while it's held. */
const [NEAR, STILL] = [5, 10];
/** How long a finger is held on a row to lift it, in milliseconds. */
const HOLD = 350;
/** How far from the edges of what scrolls the page begins to, and how fast it is at the edge. */
const [TOP, BOTTOM, SPEED] = [110, 80, 16];

export const made = (tag, className, textContent = '') => Object.assign(document.createElement(tag), { className, textContent });

/** The line where something lands. */
export function lineAt(line, y, left, width) {
  Object.assign(line.style, { top: `${y}px`, left: `${left}px`, width: `${width}px` });
  if (!line.isConnected) document.body.append(line);
}

/** A pointer that went down on a row. There is one at a time, and it stays until the next: what the browser makes of it
 * after it's let go, such as a click, is still about it. */
class Press {
  constructor(down, list, row, isAtOnce) {
    this.down = down;
    this.at = down;
    this.list = list;
    this.row = row;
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
    document.addEventListener('live', () => this.ghost && Promise.resolve(this.landing.renewed?.()).then(() => this.ghost && this.show()), { signal });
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
    if (this.ghost) this.show();
  }

  lift() {
    this.landing = this.list.lift(this.row);
    if (!this.landing?.read()) return;
    this.isLifted = true;
    pressing.letUp();
    this.ghost = made('div', 'ghost ghost-row');
    this.words = made('small', '');
    const { landing } = this;
    const name = made('b', '', landing.name);
    if (landing.along) name.append(' ', made('i', 'tag', `+${landing.along}`));
    this.ghost.append(name, this.words);
    (this.row.closest('dialog') ?? document.body).append(this.ghost);
    document.documentElement.classList.add('is-dragging');
    this.show();
    requestAnimationFrame(() => this.scroll());
  }

  /** Where it lands. `null` when somebody else has removed it. */
  place() {
    const { at, down, landing } = this;
    return landing.read() ? landing.find(at, at.clientX - down.clientX) : null;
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

  /** Near an edge the page scrolls, or the panel that the list is in, faster the nearer it is. */
  scroll() {
    if (!this.ghost) return;
    const y = this.at.clientY;
    const { scroller } = this.landing;
    const { top, bottom } = scroller?.getBoundingClientRect() ?? { top: 0, bottom: innerHeight };
    const [above, below] = [(top + TOP - y) / TOP, (y - bottom + BOTTOM) / BOTTOM];
    const by = Math.ceil(SPEED * Math.min(1, Math.max(above, below, 0)));
    if (by) {
      (scroller ?? window).scrollBy({ top: above > 0 ? -by : by, behavior: 'instant' });
      this.show();
    }
    requestAnimationFrame(() => this.scroll());
  }

  async end(isDropped) {
    clearTimeout(this.timer);
    this.stop.abort();
    if (!this.ghost) return;
    const { landing } = this;
    const there = isDropped ? this.place() : null;
    this.ghost.remove();
    this.ghost = null;
    landing.leave();
    document.documentElement.classList.remove('is-dragging');
    if (there) await landing.drop(there);
    landing.end();
  }
}

let press = null;
const lists = [];
const listOf = (event) => {
  for (const list of lists) {
    const row = event.target.closest?.(list.rows);
    if (row) return { list, row };
  }
  return {};
};
/** Whether the row can be held by this. What somebody writes in, or presses for something else, isn't. */
const isHandle = ({ list, row }, target) => Boolean(row) && !target.closest(list.isnt);

/**
 * The rows that `rows` finds can be moved from now on, but not by what `isnt` finds. `lift` gets the row and gives where it can land:
 *
 * - `name` and `along`: what it's called, and how many go with it.
 * - `renewed()`: get what others did, where nothing else does.
 * - `scroller`: what scrolls when the pointer is near its edge, when that isn't the window.
 * - `read()`: look at the lists again, because others can change them meanwhile. False when the row is gone.
 * - `find(at, sideways)`: the place under the pointer.
 * - `show(place)`: show it on the page, and give it in words.
 * - `drop(place)`: put it there.
 * - `leave()`: nothing is dragged any more. `end()`: the row is where it stays.
 */
export function sorting(list) {
  lists.push(list);
}

document.addEventListener('pointerdown', (event) => {
  // Another finger isn't about the one that drags.
  if (!event.isPrimary) return;
  press?.end(false);
  press = null;
  const found = listOf(event);
  if (event.button || !isHandle(found, event.target)) return;
  press = new Press(event, found.list, found.row, event.pointerType === 'mouse' || Boolean(event.target.closest('[data-grip]')));
});

// A finger that has lifted something doesn't scroll. The browser asks this before it scrolls, and only a listener that was
// there when the finger came down is asked.
document.addEventListener('touchmove', (event) => press?.ghost && event.cancelable && event.preventDefault(), { passive: false });
// And holding it is about the item, not about its text.
document.addEventListener('contextmenu', (event) => press && press.down.pointerType !== 'mouse' && isHandle(listOf(event), event.target) && event.preventDefault());
document.addEventListener('dragstart', (event) => isHandle(listOf(event), event.target) && event.preventDefault());
// Letting go of what was dragged isn't choosing it. A click without a pointer, as from the keyboard, has a `detail` of 0.
document.addEventListener('click', (event) => {
  if (!event.detail || !press?.isLifted) return;
  press = null;
  event.preventDefault();
  event.stopPropagation();
}, { capture: true });
