// What the page is made of, as a tree: to see what is in what, and to choose and move things without the pointer. What lacks a
// name or a description has a mark.
import { drawing } from './add.js';
import { make, rename } from './controls.js';

export const PENCIL = 'm4.500 19.500 1-4.500L16.200 4.300a1.800 1.800 0 0 1 2.600 0l.9.9a1.800 1.800 0 0 1 0 2.600L9 18.500ZM14 6.500l3.500 3.500';
export const EYE = 'M2.500 12S6 5.500 12 5.500 21.500 12 21.500 12 18 18.500 12 18.500 2.500 12 2.500 12ZM15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0Z';
export const CLOSED = 'M3.500 9.500c1.700 2.800 4.600 5 8.500 5s6.800-2.200 8.500-5M6 13l-2 2.800M10 14.300l-.8 3.400M14 14.300l.8 3.400M18 13l2 2.800';
/** The most characters of a name, as the core has it. */
export const MOST = 60;

export class Tree {
  /** `choose` chooses an element, and `act` does one of `up`, `down`, `leave`, `enter`, `copy`, `remove`, `hide` and `write` with it.
   * `name` gives it another name. */
  constructor(root, { book, catalog, say, choose, act, near, name }) {
    Object.assign(this, { root, book, catalog, say, choose, act, name });
    /** The element that is getting another name. */
    this.naming = null;
    this.closed = new Set();
    /** The elements that an AI tool has changed. */
    this.marked = new Set();
    this.rows = new Map();
    root.addEventListener('click', ({ target }) => {
      const row = target.closest('[role="treeitem"]');
      if (!row) return;
      const { id } = row.dataset;
      const { does } = target.closest('button')?.dataset ?? {};
      if (target.closest('input')) return;
      if (does === 'name') this.rename(id);
      else if (does === 'hide') this.act('hide', id);
      else if (target.closest('.build-open')) this.turn(id);
      else this.choose(id);
    });
    root.addEventListener('dblclick', ({ target }) => {
      const row = target.closest('[role="treeitem"]');
      if (row && !target.closest('button, input, .build-open')) this.rename(row.dataset.id);
    });
    root.addEventListener('keydown', (event) => this.pressed(event));
    root.addEventListener('pointerover', ({ target }) => near(target.closest('[role="treeitem"]')?.dataset.id ?? null));
    root.addEventListener('pointerleave', () => near(null));
    this.line = make('div', { className: 'build-tree-line', hidden: true });
  }

  isOpen(id) {
    return !this.closed.has(id);
  }

  turn(id) {
    if (!this.closed.delete(id)) this.closed.add(id);
    this.show(this.chosen);
  }

  mark(ids) {
    this.marked = ids;
    this.show(this.chosen);
  }

  /** The elements in the order that they're seen, with how deep each is. */
  * seen(elements = this.book.page.root, level = 1) {
    for (const element of elements) {
      yield [element, level];
      if (this.isOpen(element.id)) yield* this.seen(element.slots?.default ?? [], level + 1);
    }
  }

  show(chosen) {
    this.chosen = chosen;
    for (const id of chosen ? this.book.above(chosen) : []) this.closed.delete(id);
    const missing = new Map(this.book.reminders.map(({ element, lacks }) => [element, lacks]));
    const rows = [...this.seen()].map(([element, level]) => this.row(element, level, missing.get(element.id)));
    const had = this.root.contains(document.activeElement);
    // Only what is new is put on the page, so that a long tree is quick too.
    rows.forEach((row, index) => { if (this.root.children[index] !== row) this.root.insertBefore(row, this.root.children[index] ?? null); });
    while (this.root.children.length > rows.length) this.root.lastElementChild.remove();
    this.rows = new Map(rows.map((row) => [row.dataset.id, row]));
    const now = this.rows.get(chosen) ?? rows[0];
    for (const row of rows) row.tabIndex = row === now ? 0 : -1;
    if (had) now?.focus({ preventScroll: true });
    this.rows.get(chosen)?.scrollIntoView({ block: 'nearest' });
    this.root.hidden = !rows.length;
  }

  row(element, level, lacks) {
    const { id, type } = element;
    const { catalog } = this;
    const inside = this.book.inside(id);
    const hidden = catalog.hiddenOn(element);
    // Beside a name of its own, it says what it is.
    const says = element.style?.called ? catalog.label(type) : catalog.excerpt(element);
    const key = JSON.stringify([type, level, inside.length > 0, this.isOpen(id), catalog.nameOf(element), says, lacks, hidden, this.marked.has(id)]);
    let row = this.rows.get(id);
    // Nothing is taken away under the hands of whoever writes a name.
    if (row?.dataset.key !== key && !(row && this.naming === id)) {
      const open = inside.length ? make('span', { className: 'build-open' }, drawing('m9.500 7 5 5-5 5')) : make('span', { className: 'build-open' });
      const mark = lacks ? make('span', { className: 'build-mark', title: this.say(`lacks-${lacks}`) }, make('span', { className: 'hide' }, this.say(`lacks-${lacks}`))) : '';
      const byAi = this.marked.has(id) ? make('span', { className: 'build-mark is-by-ai', title: this.say('changed-by-ai') }, make('span', { className: 'hide' }, this.say('changed-by-ai'))) : '';
      const next = make('div', { role: 'treeitem', 'aria-level': String(level), 'aria-expanded': inside.length ? String(this.isOpen(id)) : undefined }, open, drawing(catalog.iconOf(type)), make('span', { className: 'build-tree-name' }, make('b', {}, catalog.nameOf(element)), says && ' ', says && make('span', {}, says)), mark, byAi, ...this.tools(hidden));
      next.classList.toggle('is-hidden', hidden.length === catalog.widths.length);
      next.dataset.id = id;
      next.dataset.key = key;
      next.style.setProperty('--level', level);
      if (row?.isConnected) row.replaceWith(next);
      row = next;
    }
    row.setAttribute('aria-selected', String(id === this.chosen));
    return row;
  }

  /** What can be done with the pointer right here. The keyboard has its own ways, and the panel has both for everybody. */
  tools(hidden) {
    const { widths } = this.catalog;
    const where = hidden.map((name) => widths.find((width) => width.name === name).label).join(', ');
    const isAll = hidden.length === widths.length;
    const says = isAll ? this.say('hidden') : hidden.length ? this.say('hidden-on', { where }) : '';
    const tool = (does, path, title) => {
      const button = make('button', { type: 'button', className: 'build-tree-tool', tabIndex: -1, title, 'aria-hidden': 'true' }, drawing(path));
      button.dataset.does = does;
      return button;
    };
    const eye = tool('hide', hidden.length ? CLOSED : EYE, `${says ? `${says}. ` : ''}${this.say(isAll ? 'show' : 'hide')} (H)`);
    eye.classList.toggle('is-on', hidden.length > 0);
    return [...(says ? [make('span', { className: 'hide' }, says)] : []), tool('name', PENCIL, `${this.say('rename')} (F2)`), eye];
  }

  /** Write another name for an element, in its row. Without one it's called what it is. */
  rename(id) {
    const element = this.book.find(id);
    for (const above of this.book.above(id)) this.closed.delete(above);
    this.choose(id);
    this.show(id);
    const row = this.rows.get(id);
    if (!element || !row || this.naming === id) return;
    this.naming = id;
    const field = rename({
      value: element.style?.called ?? '',
      says: this.say('name-of', { name: this.catalog.label(element.type) }),
      most: MOST,
      done: (name, isByKeys) => {
        this.naming = null;
        if (name !== null && name !== (element.style?.called ?? '')) this.name(id, name || null);
        // The row is made again, also when it has the same name as before.
        const now = this.rows.get(id);
        if (now) now.dataset.key = '';
        this.show(this.chosen);
        if (isByKeys) this.rows.get(id)?.focus();
      },
    });
    field.placeholder = this.catalog.label(element.type);
    row.querySelector('.build-tree-name').replaceChildren(field);
    field.focus();
    field.select();
  }

  focus() {
    (this.rows.get(this.chosen) ?? this.root.firstElementChild)?.focus();
  }

  pressed(event) {
    const { key, altKey } = event;
    const id = event.target.closest('[role="treeitem"]')?.dataset.id;
    if (!id || event.metaKey || event.ctrlKey || event.target.closest('input')) return;
    const ids = [...this.rows.keys()];
    const at = ids.indexOf(id);
    const go = (to) => to && this.choose(to);
    const [first] = this.book.inside(id);
    const act = {
      ArrowDown: () => (altKey ? this.act('down', id) : go(ids[at + 1])),
      ArrowUp: () => (altKey ? this.act('up', id) : go(ids[at - 1])),
      ArrowRight: () => (altKey ? this.act('enter', id) : first && (this.isOpen(id) ? go(first.id) : this.turn(id))),
      ArrowLeft: () => (altKey ? this.act('leave', id) : first && this.isOpen(id) ? this.turn(id) : go(this.book.ownerOf(id))),
      Home: () => go(ids[0]),
      End: () => go(ids.at(-1)),
      Enter: () => this.act('write', id),
      Delete: () => this.act('remove', id),
      Backspace: () => this.act('remove', id),
      F2: () => this.rename(id),
      h: () => this.act('hide', id),
    }[key.length === 1 ? key.toLowerCase() : key];
    if (!act) return;
    event.preventDefault();
    event.stopPropagation();
    act();
  }

  /** Where something of `type` would land with the pointer here, as an edit has it, or null. It's shown with a line. `within` has the only
   * elements that it can be in, if it's said. */
  placeAt({ clientX, clientY }, type, dragged, within) {
    this.line.remove();
    const row = document.elementFromPoint(clientX, clientY)?.closest?.('.build-tree [role="treeitem"]');
    if (!row) return null;
    const { id } = row.dataset;
    if (id === dragged || this.book.above(id).includes(dragged)) return null;
    const { top, height } = row.getBoundingClientRect();
    const part = (clientY - top) / height;
    const owner = this.book.ownerOf(id);
    const can = (holder) => (this.catalog.takes(holder && this.book.find(holder).type, type) || holder === null) && (!within || within.includes(holder));
    const isIn = can(id) && (part > .3 || !can(owner)) && (part < .7 || this.book.inside(id).length > 0 || !can(owner));
    if (!isIn && !can(owner)) return null;
    const [where, at] = isIn ? ['in', { start_of: id }] : part < .5 ? ['before', { before: id }] : ['after', { after: id }];
    this.line.className = `build-tree-line is-${where}`;
    this.line.hidden = false;
    row.append(this.line);
    return at;
  }

  clear() {
    this.line.remove();
  }
}
