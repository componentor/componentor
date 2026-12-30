// Where an item of a menu lands. How it's moved is in `dragging.js`.
//
// Up and down choose what it's between, and sideways how far in it is. The ghost says in words what it lands under, a line
// shows where, and the one that it will be under has a frame.
import { lineAt, made, sorting } from './dragging.js';
import { $, rowOf, send, tell } from './menus-sending.js';
import { refresh } from './refresh.js';

/** How many levels a menu has. */
const LEVELS = 3;

/** Where an item lands: between two others, as far in as the pointer has gone sideways. The list is read each time,
 * because others can change it meanwhile. */
class Landing {
  constructor(row) {
    this.id = row.dataset.key;
    this.name = row.dataset.name;
    this.tree = row.parentElement;
    this.level = Number(row.dataset.level);
    this.tree.classList.add('is-sorting');
    this.step = parseFloat(getComputedStyle(this.tree).getPropertyValue('--step')) * parseFloat(getComputedStyle(document.documentElement).fontSize);
    this.line = made('div', 'drop-line is-fixed');
  }

  renewed() {
    return refresh();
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
    this.along = this.moving.length - 1;
    this.others = [...all.slice(0, from), ...all.slice(to)];
    for (const one of all) one.classList.toggle('is-moving', this.moving.includes(one));
    return true;
  }

  find({ clientY: y }, sideways) {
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
    lineAt(this.line, y, left + x, width - x);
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

  async drop({ isPossible, parent, before }) {
    const fields = [['item', this.id], ['parent', parent?.dataset.key ?? ''], ['before', before]];
    if (isPossible && (await send(this.tree.dataset.tree, () => fields))) tell(this.id);
  }

  /** The item is where it stays. */
  end() {
    for (const one of this.tree.querySelectorAll('.is-moving')) one.classList.remove('is-moving');
    if (rowOf(this.id)) $('[data-grip]', rowOf(this.id)).focus({ preventScroll: true });
  }
}

sorting({ rows: '.tree-item', isnt: 'dialog, .menu-holder', lift: (row) => new Landing(row) });
