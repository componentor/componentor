// The fields that hold others: groups, and those with rows, which are repeaters, flexible content, galleries, and lists of what
// a field points at. The templates are in content/field.html, and what a place is, is in `rows.js`.
//
// Each of them says what it has as one value, and shows another one without disturbing who writes in it: a row is the same
// element for as long as it's there, wherever it goes. What is in a row is only made when somebody opens it, so a long list is
// quick. Nothing here knows how anything is saved.
import { lineAt, made, sorting } from '../dragging.js';
import { ask, Leads } from '../leads.js';
import { toast } from '../media/common.js';
import { sendTo } from '../media/send.js';
import { AT_ONCE, Lost, problemOf, wrongWith } from '../media/uploads.js';
import { plain, RichText } from './rich-text.js';
import { copyOf, ID, newId } from './rows.js';
import { Links } from './tools.js';

const isMac = /Mac|iP(hone|ad|od)/.test(navigator.platform);
const isEmpty = (value) => value == null || value === '' || (typeof value === 'object' && !Object.keys(value).length);
/** How much of what is in a row its line says. */
const [PARTS, LONGEST] = [3, 60];
/** How many ids the site tells about at once. */
const IDS = 100;

let count = 0;
/** What is in a template, with ids of its own for everything in it. */
export function cloned(template) {
  const part = template.content.cloneNode(true);
  const own = `own-${count += 1}-`;
  const known = new Set([...part.querySelectorAll('[id]')].map((element) => {
    const { id } = element;
    element.id = own + id;
    return id;
  }));
  for (const name of ['for', 'aria-describedby', 'aria-labelledby', 'aria-controls', 'popovertarget', 'commandfor', 'name']) {
    for (const element of part.querySelectorAll(`[${name}]`)) {
      element.setAttribute(name, element.getAttribute(name).split(' ').map((id) => (known.has(id) ? own + id : id)).join(' '));
    }
  }
  return part;
}

/** The parts of `root` that a selector finds, but not those that are in something that holds others. */
export const ownIn = (root, selector) => [...root.querySelectorAll(selector)].filter((element) => {
  const holder = element.parentElement.closest('[data-inside]');
  return !holder || holder === root || !root.contains(holder);
});

/** Show the fields that matter with these answers. `valueOf` gives what another field beside them says. */
export function follow(root, valueOf) {
  for (const box of ownIn(root, '[data-show-when]')) {
    const { field, is } = JSON.parse(box.dataset.showWhen);
    box.hidden = ![valueOf(field) ?? false].flat().some((one) => is.includes(one));
  }
}

/** What all fields of an entry that hold others share. */
export class Form {
  /**
   * `make` gives the field for an element. `say` gives a text, and `changed` hears that somebody did something. `media` has the
   * pictures: `shot(id)` gives the element for one, or null, `learn(picture)` gets one from the library, `picker` is the library, and
   * `files` says what a file can be.
   */
  constructor({ root, make, say, changed, media }) {
    Object.assign(this, { root, make, say, changed, media });
    /** What is known of the entries, terms and people that fields point at. */
    this.known = new Map();
    this.done = [];
    this.undone = [];
    // What they need once is beside the fields, with the other windows of the page.
    const screen = root.closest('c-editor, c-builder');
    this.shell = screen.querySelector('template[data-row-shell]');
    this.kinds = screen.querySelector('[data-row-kinds]');
    this.status = screen.querySelector('[data-rows-say]');
    const links = screen.querySelector('[data-rich-link]');
    /** The window for a link in a text with formatting. */
    this.links = links && new Links(links, say);
    if (media) this.send = sendTo((file) => `/api/v1/media?name=${encodeURIComponent(file.name)}`, media.files);
    root.addEventListener('keydown', (event) => this.pressed(event));
  }

  /** The way back for what is done to rows. In a text, it's the browser's own. */
  pressed(event) {
    const { target, key } = event;
    if (!(isMac ? event.metaKey : event.ctrlKey) || event.altKey || !target.closest('[data-rows]') || target.isContentEditable || target.matches('textarea, select, input:not([type="checkbox"], [type="radio"])')) return;
    const isBack = key.toLowerCase() === 'z' && !event.shiftKey;
    if (!isBack && !(key.toLowerCase() === 'z' || (key.toLowerCase() === 'y' && !isMac))) return;
    event.preventDefault();
    event.stopPropagation();
    this.back(...(isBack ? [this.done, this.undone] : [this.undone, this.done]));
  }

  /** Something was done to rows. `undo` takes it back, and gives what does it again. */
  did(undo) {
    this.done.push(undo);
    this.undone = [];
    this.changed();
  }

  back(from, to, step = from.at(-1)) {
    if (!from.includes(step)) return;
    from.splice(from.indexOf(step), 1);
    const again = step();
    if (again) to.push(again);
    this.changed();
  }

  tell(text) {
    this.status.textContent = text;
  }

  /** Ask which kind of row somebody wants, when there are several. */
  choose(kinds) {
    if (kinds.length === 1) return Promise.resolve(kinds[0]);
    const { kinds: dialog } = this;
    return new Promise((done) => {
      let chosen = null;
      dialog.querySelector('[data-kinds]').replaceChildren(...kinds.map((kind) => {
        const button = Object.assign(made('button', 'row-kind', kind.dataset.label), { type: 'button' });
        button.addEventListener('click', () => {
          chosen = kind;
          dialog.close();
        });
        return button;
      }));
      dialog.addEventListener('close', () => done(chosen), { once: true });
      dialog.showModal();
    });
  }

  /** Find out what these are called, and tell who asked. */
  async learn(kinds, ids, told) {
    const news = ids.filter((id) => !this.known.has(id));
    if (!news.length) return;
    // The site tells about so many at once.
    for (let from = 0; from < news.length; from += IDS) {
      const some = news.slice(from, from + IDS);
      const answer = await ask({ ...kinds, ids: some.join(',') }, new AbortController().signal);
      // Without an answer nothing is known, and it's asked again the next time.
      if (!answer) return;
      for (const id of some) this.known.set(id, null);
      for (const one of answer.found) this.known.set(one.id, one);
    }
    told();
  }
}

/** What a field says, in a few words, from the element of the field: what was chosen, and not how it's stored. */
export function wordsOf(element, value, form) {
  const { kind } = element.dataset;
  if (isEmpty(value) || value === false) return '';
  if (kind === 'yes') return element.dataset.label;
  if (kind === 'one' || kind === 'several') {
    return [value].flat().map((one) => (
      [...element.querySelectorAll('option')].find((option) => option.value === one)?.textContent
      ?? [...element.querySelectorAll('.check')].find((box) => box.value === one)?.closest('label').textContent.trim() ?? one)).join(', ');
  }
  if (kind === 'link') return value.text || value.url || '';
  if (kind === 'chosen') return [value].flat().map((id) => form.known.get(id)?.name).filter(Boolean).join(', ');
  if (kind === 'date' || kind === 'moment') {
    const time = new Date(kind === 'date' ? `${value}T12:00:00` : value);
    return Number.isNaN(Number(time)) ? String(value) : time.toLocaleString(document.documentElement.lang, { dateStyle: 'medium', ...(kind === 'moment' && { timeStyle: 'short' }) });
  }
  if (kind === 'rows' || kind === 'gallery') return Array.isArray(value) ? `${element.dataset.label}: ${value.length}` : '';
  if (kind === 'rich') return plain(value);
  if (kind === 'group') return sayIn(element.querySelector('template[data-kind-of-row]'), value, form).join(' · ');
  if (kind === 'image' || kind === 'file' || typeof value === 'object') return '';
  return String(value).replace(/\s+/g, ' ').trim();
}

/** What the fields of a template say with these values: a few of them, each by itself. */
function sayIn(template, values, form) {
  const all = ownIn(template.content, '[data-field]').map((element) => wordsOf(element, values?.[element.dataset.field.slice(6)], form)).filter(Boolean);
  return all.slice(0, PARTS).map((text) => (text.length > LONGEST ? `${text.slice(0, LONGEST).trimEnd()}…` : text));
}

/** The fields of a group or a row. */
class Inside {
  constructor(element, template, form) {
    this.element = element;
    element.append(cloned(template));
    this.fields = ownIn(element, '[data-field]').map((one) => form.make(one));
    this.others = {};
    for (const name of ['input', 'change']) {
      element.addEventListener(name, ({ target }) => {
        const field = this.fields.find((one) => one.element.contains(target));
        if (name === 'change') field?.tidy();
        this.follow();
      });
    }
  }

  now() {
    const values = this.fields.map((field) => [field.key, field.now()]).filter(([, value]) => !isEmpty(value));
    return { ...this.others, ...Object.fromEntries(values) };
  }

  show(values) {
    const known = new Set(this.fields.map(({ key }) => key));
    this.others = Object.fromEntries(Object.entries(values ?? {}).filter(([name]) => !known.has(name)));
    for (const field of this.fields) field.show(values?.[field.key]);
    this.follow();
  }

  follow() {
    follow(this.element, (name) => this.fields.find(({ key }) => key === name)?.now());
  }

  /** The way to a place in here: everything that it goes through. */
  way([name, ...rest]) {
    const field = this.fields.find(({ key }) => key === name);
    return field ? [field, ...(rest.length ? field.way?.(rest) ?? [] : [])] : [];
  }
}

/** What fields that hold others have in common with the simple ones. */
class Holder {
  constructor(element, form) {
    Object.assign(this, { element, form, kind: element.dataset.kind, label: element.dataset.label });
    [this.name, this.key] = element.dataset.field.split(' ');
    this.input = element;
  }

  tidy() {}

  error(text) {
    const place = ownIn(this.element, '[data-holder-error]')[0];
    place.hidden = !text;
    place.querySelector('span').textContent = text ?? '';
  }
}

export class Group extends Holder {
  constructor(element, form) {
    super(element, form);
    this.inside = new Inside(element.querySelector('[data-inside]'), element.querySelector('template[data-kind-of-row]'), form);
  }

  now() {
    const value = this.inside.now();
    return isEmpty(value) ? null : value;
  }

  show(value) {
    this.inside.show(value);
  }

  words(value) {
    return wordsOf(this.element, value, this.form);
  }

  way(rest) {
    return this.inside.way(rest);
  }
}

const rowOf = new WeakMap();

/** One row. Until somebody opens it, it's a line that says what is in it. */
class Row {
  constructor(list, value) {
    this.list = list;
    this.id = list.idOf(value);
    this.value = value;
    this.element = cloned(list.form.shell).firstElementChild;
    const part = (name) => this.element.querySelector(`[data-row-${name}]`);
    Object.assign(this, { says: part('says'), more: part('more'), about: part('about'), shot: part('shot'), box: part('body'), button: part('open'), wrong: part('wrong') });
    this.grip = this.element.querySelector('[data-grip]');
    rowOf.set(this.element, this);
    list.dress(this);
    this.button.addEventListener('click', () => this.open(this.box.hidden));
    this.element.querySelector('.row-top').addEventListener('click', ({ target }) => {
      const act = target.closest('[data-row-do]');
      if (!act) return;
      act.closest('[popover]').hidePopover();
      this.act(act.dataset.rowDo);
    });
    this.grip.addEventListener('keydown', (event) => {
      const by = { ArrowUp: -1, ArrowDown: 1 }[event.key];
      if (!by || event.ctrlKey || event.metaKey || event.altKey) return;
      event.preventDefault();
      this.list.step(this, by);
      this.grip.focus();
    });
    this.draw();
  }

  /** The template with the fields of this row. */
  get template() {
    return this.list.templateOf(this.value);
  }

  now() {
    return this.inside ? { ...this.inside.now(), ...this.own } : this.value;
  }

  /** What a row has besides its fields. */
  get own() {
    return this.list.ownOf(this.value);
  }

  show(value) {
    this.value = value;
    this.inside?.show(value);
    this.draw();
  }

  /** The line of the row. */
  draw() {
    const { list, own, value } = this;
    const { name, more = '', about = '', shot = null, isMissing = false } = list.lineOf(this, { ...value, ...(this.inside && this.now()), ...own });
    const text = name || list.form.say('row-empty');
    if (this.says.textContent !== text) this.says.textContent = text;
    // What is open is right below, and its name is enough.
    this.more.textContent = this.box.hidden ? more : '';
    this.element.classList.toggle('is-empty', !name);
    this.element.classList.toggle('is-missing', isMissing);
    this.about.textContent = about;
    this.about.hidden = !about;
    const now = this.shot.firstElementChild;
    if (now?.src !== shot?.src) this.shot.replaceChildren(...(shot ? [shot] : []));
    this.shot.hidden = !shot && !isMissing;
    this.call();
  }

  get title() {
    return this.says.textContent;
  }

  /** Its name and where it is, for whoever hears the page. */
  call() {
    const { form } = this.list;
    this.grip.setAttribute('aria-label', form.say('row-move', { name: this.title }));
    this.element.querySelector('[data-row-at]').textContent = this.at ? form.say('row-at', { name: this.title, ...this.at }) : '';
  }

  /** Say where it is now, and what can be done with it there. */
  place(index, all) {
    const { isFull, lists } = this.list;
    this.at = { at: index + 1, count: all };
    this.call();
    this.element.querySelector('[data-row-number]').textContent = index + 1;
    const can = { above: !isFull, below: !isFull, copy: !isFull, up: index > 0 || lists.length > 1, down: index < all - 1 || lists.length > 1 };
    for (const [name, may] of Object.entries(can)) for (const act of this.element.querySelectorAll(`:scope > .row-top [data-row-do="${name}"]`)) act.disabled = !may;
  }

  open(isOpen = true) {
    if (isOpen && !this.inside && this.template) {
      this.box.setAttribute('data-inside', '');
      this.inside = new Inside(this.box, this.template, this.list.form);
      this.inside.show(this.value);
    }
    this.box.hidden = !isOpen;
    this.draw();
    this.element.classList.toggle('is-open', isOpen);
    this.button.setAttribute('aria-expanded', String(isOpen));
    this.list.folded();
  }

  /** The first thing to fill in. */
  begin() {
    ([...this.box.querySelectorAll('input, textarea, select, button, [contenteditable]')].find((one) => !one.closest('.tools')) ?? this.button).focus();
  }

  act(name) {
    const { list } = this;
    if (name === 'above') list.add(list.before(this));
    else if (name === 'below') list.add(this.id);
    else if (name === 'copy') list.copy(this);
    else if (name === 'remove') list.takeAway(this);
    else {
      list.step(this, name === 'up' ? -1 : 1);
      this.grip.focus();
    }
  }

  error(text) {
    this.wrong.hidden = !text;
    this.wrong.querySelector('span').textContent = text ?? '';
    this.element.classList.toggle('is-wrong', Boolean(text));
  }

  get label() {
    return `${this.list.form.say('row-number', { number: this.list.rows.indexOf(this) + 1 })}`;
  }

  way(rest) {
    if (this.inside || !rest.length || !this.template) return this.inside?.way(rest) ?? [];
    // It's folded. What the field is called is known all the same, and it shows itself as the row.
    const source = ownIn(this.template.content, '[data-field]').find(({ dataset }) => dataset.field === `field ${rest[0]}`);
    return source ? [{ element: this.element, source, label: source.dataset.label }] : [];
  }
}

/** A field with rows: the ones of a repeater or of flexible content, and what the others here begin from. */
export class Rows extends Holder {
  constructor(element, form) {
    super(element, form);
    this.holder = ownIn(element, '[data-rows]')[0];
    this.templates = ownIn(element, 'template[data-kind-of-row]');
    this.most = Number(element.dataset.max) || Infinity;
    this.button = ownIn(element, '[data-add]')[0];
    this.fold = ownIn(element, '[data-fold-all]')[0];
    this.rows = [];
    this.holder.setAttribute('data-inside', '');
    this.button?.addEventListener('click', () => this.add(this.rows.at(-1)?.id ?? null));
    this.fold?.addEventListener('click', () => {
      const isOpen = !this.rows.some((row) => !row.box.hidden);
      for (const row of this.rows) row.open(isOpen);
    });
    // What is written in a row is in its line.
    this.holder.addEventListener('input', ({ target }) => this.rows.find((row) => row.element.contains(target))?.draw());
  }

  get isFull() {
    return this.rows.length >= this.most;
  }

  // What the other kinds of lists do in another way.

  idOf(value) {
    return value[ID];
  }

  valueOf(row) {
    return row.now();
  }

  templateOf({ layout = '' }) {
    return this.templates.find(({ dataset }) => dataset.kindOfRow === layout);
  }

  ownOf({ [ID]: id, layout }) {
    return { [ID]: id, ...(layout && { layout }) };
  }

  lineOf(row, value) {
    const { template } = row;
    const about = this.templates.length > 1 ? template?.dataset.label ?? value.layout : '';
    if (!template) return { name: '', about };
    const picture = ownIn(template.content, '[data-kind="image"], [data-kind="file"]').map(({ dataset }) => value[dataset.field.slice(6)]).find(Boolean);
    const [name = '', ...more] = sayIn(template, value, this.form);
    return { name, more: more.join(' · '), about, shot: picture ? this.form.media.shot(picture.picture ?? picture) : null };
  }

  /** What only some lists have in the menu of a row. */
  dress() {}

  // What it says, and shows.

  now() {
    return this.rows.length ? this.rows.map((row) => this.valueOf(row)) : null;
  }

  show(value) {
    const values = Array.isArray(value) ? value : [];
    const holds = document.activeElement;
    const known = new Map(this.rows.map((row) => [row.id, row]));
    this.rows = values.map((one) => {
      const row = known.get(this.idOf(one));
      if (row) row.show(one);
      return row ?? new Row(this, one);
    });
    this.arrange();
    // One that was moved here is no longer where the cursor was.
    if (holds !== document.activeElement && this.holder.contains(holds)) holds.focus({ preventScroll: true });
  }

  /** Put the elements where the rows are. */
  arrange() {
    const wanted = new Set(this.rows.map(({ element }) => element));
    for (const element of [...this.holder.children]) if (!wanted.has(element)) element.remove();
    this.rows.forEach(({ element }, index) => {
      if (this.holder.children[index] !== element) this.holder.insertBefore(element, this.holder.children[index] ?? null);
    });
    this.rows.forEach((row, index) => row.place(index, this.rows.length));
    this.element.classList.toggle('has-none', !this.rows.length);
    if (this.button) this.button.disabled = this.isFull;
    const full = ownIn(this.element, '[data-full]')[0];
    if (full) full.hidden = !this.isFull;
    this.folded();
  }

  folded() {
    if (!this.fold) return;
    this.fold.hidden = this.rows.length < 2;
    this.fold.textContent = this.form.say(this.rows.some((row) => !row.box.hidden) ? 'rows-fold' : 'rows-open');
  }

  before(row) {
    return this.rows[this.rows.indexOf(row) - 1]?.id ?? null;
  }

  /** The lists that a row of this one can go to: those with the same fields in the same field of the entry, that can be seen. */
  get lists() {
    const all = this.element.dataset.shape.includes('.') ? this.form.root.querySelectorAll(`[data-shape="${this.element.dataset.shape}"]`) : [this.element];
    return [...all].filter((element) => element === this.element || element.checkVisibility()).map((element) => listOf.get(element)).filter(Boolean);
  }

  // What is done to rows. Each gives what takes it back.

  insert(value, after, isOpen = false) {
    if (!this.element.isConnected) return null;
    const row = new Row(this, value);
    this.rows.splice(this.rows.findIndex(({ id }) => id === after) + 1, 0, row);
    this.arrange();
    if (isOpen) row.open();
    return () => this.take(row.id);
  }

  take(id) {
    const row = this.rows.find((one) => one.id === id);
    if (!row) return null;
    const [value, after] = [this.valueOf(row), this.before(row)];
    this.rows.splice(this.rows.indexOf(row), 1);
    this.arrange();
    return () => this.insert(value, after);
  }

  /** Put a row after another one, here or in another list. */
  put(id, list, after) {
    const row = this.rows.find((one) => one.id === id);
    if (!row || !list.element.isConnected) return null;
    const was = this.before(row);
    this.rows.splice(this.rows.indexOf(row), 1);
    row.list = list;
    list.rows.splice(list.rows.findIndex((one) => one.id === after) + 1, 0, row);
    this.arrange();
    if (list !== this) list.arrange();
    return () => list.put(id, this, was);
  }

  async add(after) {
    if (this.isFull) return;
    const template = await this.form.choose(this.templates);
    if (!template) return;
    const id = newId();
    const layout = template.dataset.kindOfRow;
    this.form.did(this.insert({ [ID]: id, ...(layout && { layout }) }, after, true));
    this.rows.find((row) => row.id === id).begin();
  }

  copy(row) {
    const copy = copyOf(this.valueOf(row));
    this.form.did(this.insert(copy, row.id));
    const made = this.rows.find(({ id }) => id === copy[ID]);
    made.grip.focus();
    this.form.tell(this.form.say('row-copied', { name: row.title }));
  }

  takeAway(row) {
    const next = this.rows[this.rows.indexOf(row) + 1] ?? this.rows[this.rows.indexOf(row) - 1];
    const { form } = this;
    const undo = this.take(row.id);
    form.did(undo);
    (next?.grip ?? this.button ?? this.element.querySelector('input'))?.focus();
    toast(form.say('row-gone', { name: row.title }), () => form.back(form.done, form.undone, undo));
  }

  move(row, list, after) {
    if (list === this && after === this.before(row)) return;
    const { form } = this;
    form.did(this.put(row.id, list, after));
    form.tell(form.say('row-at', { name: row.title, at: list.rows.indexOf(row) + 1, count: list.rows.length }));
  }

  /** One step up or down. From the end of a list it goes on in the next one like it. */
  step(row, by) {
    const at = this.rows.indexOf(row);
    if (this.rows[at + by]) {
      this.move(row, this, by > 0 ? this.rows[at + 1].id : this.rows[at - 2]?.id ?? null);
      return;
    }
    const { lists } = this;
    const list = lists[lists.indexOf(this) + by];
    if (list && !list.isFull) this.move(row, list, by > 0 ? null : list.rows.at(-1)?.id ?? null);
  }

  /** A stored value of it as people know it: the rows, one of them, or the ids of all in their order. */
  words(value) {
    const nameOf = (row) => this.lineOf({ template: this.templateOf(row), element: this.element }, row).name;
    return [value].flat().map((one) => (typeof one === 'string' ? this.rows.find(({ id }) => id === one)?.title : nameOf(one))).filter(Boolean).join(', ');
  }

  way([name, ...rest]) {
    const row = this.rows.find(({ id }) => `#${id}` === name);
    return row ? [row, ...row.way(rest)] : [];
  }
}

/** A list by its element. */
const listOf = new WeakMap();

/** Pictures in a row, each with what is said about it here. */
export class Gallery extends Rows {
  constructor(element, form) {
    super(element, form);
    this.waiting = new Set();
    this.element.addEventListener('files', ({ detail }) => this.bring(detail, this.rows.at(-1)?.id ?? null));
    addEventListener('beforeunload', (event) => this.waiting.size && event.preventDefault());
  }

  templateOf() {
    return this.templates[0];
  }

  ownOf({ [ID]: id, picture, only_shared: isOnlyShared }) {
    return { [ID]: id, picture, ...(isOnlyShared && { only_shared: true }) };
  }

  lineOf(_row, { picture, description, decorative }) {
    const shot = this.form.media.shot(picture);
    const name = description || (decorative ? this.form.say('row-decoration') : '');
    return { name: name || this.form.say('row-undescribed'), about: shot ? '' : this.form.say('row-picture-gone'), shot, isMissing: !shot };
  }

  add(after) {
    const { media } = this.form;
    media.picker.open({ several: true, picked: (pictures) => this.place(pictures, after), chose: (files) => this.bring(files, after) });
  }

  /** Put pictures of the library here. All of them are one step to take back. */
  place(pictures, after) {
    let last = after;
    const steps = pictures.slice(0, this.most - this.rows.length).map((picture) => {
      this.form.media.learn(picture);
      const { id, description, decorative } = picture;
      const value = { [ID]: newId(), picture: id, ...(description && { description }), ...(decorative && { decorative: true }) };
      const undo = this.insert(value, last);
      last = value[ID];
      return undo;
    });
    if (steps.length) this.form.did(allOf(steps));
    return last;
  }

  /** Send files to the library, and put each here when it has arrived. */
  async bring(files, after) {
    const { files: words } = this.form.media;
    const lines = files.map((file) => {
      const line = made('li', 'row-waits');
      const text = made('span', '', this.form.say('row-sending', { name: file.name }));
      const bar = Object.assign(made('progress', 'bar'), { max: 100, value: 0, ariaLabel: file.name });
      line.append(text, bar);
      ownIn(this.element, '[data-waiting]')[0].append(line);
      const wrong = wrongWith(file, words);
      const item = { file, line, text, bar };
      if (wrong) this.failed(item, { text: wrong }, after);
      return { ...item, isWrong: Boolean(wrong) };
    });
    const next = lines.filter(({ isWrong }) => !isWrong).values();
    let last = after;
    const work = async () => {
      for (const item of next) {
        const picture = await this.deliver(item, after);
        // In the order in which they arrive, after each other.
        if (picture) last = this.place([picture], this.rows.some(({ id }) => id === last) || last === null ? last : this.rows.at(-1)?.id ?? null);
      }
    };
    await Promise.all(Array.from({ length: AT_ONCE }, work));
  }

  async deliver(item, after) {
    const { file, line, bar } = item;
    this.waiting.add(item);
    let said;
    try {
      said = await this.form.send(file, (state, part) => (state === 'sending' ? (bar.value = part * 100) : bar.removeAttribute('value')), new AbortController().signal);
    } catch (error) {
      if (!(error instanceof Lost)) throw error;
      said = { error: { code: 'lost', message: this.form.media.files.broke ?? this.form.say('row-not-sent') } };
    }
    this.waiting.delete(item);
    if (said.error) {
      this.failed(item, problemOf(said.error, this.form.media.files), after);
      return null;
    }
    line.remove();
    return said.picture;
  }

  failed({ file, line, text, bar }, { text: why, canTryAgain }, after) {
    bar.remove();
    text.textContent = `${file.name}: ${why}`;
    line.classList.add('is-wrong');
    const act = (label, run) => {
      const button = Object.assign(made('button', 'button button-line button-small', this.form.say(label)), { type: 'button' });
      button.addEventListener('click', () => {
        line.remove();
        run();
      });
      line.append(button);
    };
    if (canTryAgain) act('try-again', () => this.bring([file], after));
    act('close', () => {});
  }

  valueOf(row) {
    const { decorative, ...value } = row.now();
    return { ...value, ...(decorative && { decorative }) };
  }
}

const allOf = (steps) => () => {
  const again = steps.toReversed().map((step) => step()).filter(Boolean);
  return again.length ? allOf(again) : null;
};

/** What a field points at: entries, terms or people, or a file of the library. It's one, or a list in an order. */
export class Chosen extends Rows {
  constructor(element, form) {
    super(element, form);
    const { to, only, several } = element.dataset;
    this.isSeveral = several === 'true';
    if (!this.isSeveral) this.most = 1;
    this.kinds = { to, ...(only && { only }) };
    this.finder = ownIn(element, '[data-find]')[0];
    if (!this.finder) return;
    this.leads = new Finder(this.finder, this.label, this.kinds, (one) => this.choose(one));
    // The icon stays in the field.
    this.finder.closest('.input-icon').after(...this.leads.under);
    this.leads.isTaken = (id) => this.rows.some((row) => row.id === id);
    // What is looked for isn't something that was filled in.
    this.finder.addEventListener('input', (event) => event.stopPropagation());
  }

  idOf({ id }) {
    return id;
  }

  valueOf({ id }) {
    return id;
  }

  ownOf({ id }) {
    return { id };
  }

  templateOf() {
    return null;
  }

  dress({ element, button }) {
    button.removeAttribute('aria-expanded');
    button.disabled = true;
    element.classList.add('is-short');
    for (const act of element.querySelectorAll('[data-row-do="above"], [data-row-do="below"], [data-row-do="copy"], hr')) act.remove();
  }

  lineOf(row, { id }) {
    if (this.kind === 'file') {
      const shot = this.form.media.shot(id);
      return { name: this.form.media.nameOf(id) || this.form.say(shot ? 'row-file' : 'row-picture-gone'), shot, isMissing: !shot };
    }
    const one = this.form.known.get(id);
    if (one === undefined) return { name: '…' };
    const link = row.element.querySelector('[data-row-link]');
    // One that may not be read has only a name.
    if (link && this.kinds.to === 'posts' && one?.kind) {
      link.href = `/dashboard/entries/${id}`;
      link.hidden = false;
    }
    return one ? { name: one.name, about: [one.kind, one.state?.[1]].filter(Boolean).join(' · ') } : { name: this.form.say('row-pointed-gone'), isMissing: true };
  }

  get lists() {
    return [this];
  }

  words(value) {
    return wordsOf(this.element, value, this.form);
  }

  now() {
    const ids = this.rows.map(({ id }) => id);
    return this.isSeveral ? (ids.length ? ids : null) : ids[0] ?? null;
  }

  show(value) {
    const ids = [value ?? []].flat();
    super.show(ids.map((id) => ({ id })));
    if (this.kind !== 'file') this.form.learn(this.kinds, ids, () => this.rows.forEach((row) => row.draw()));
  }

  arrange() {
    super.arrange();
    if (this.finder) this.finder.closest('[data-finds]').hidden = this.isFull;
    if (this.button) this.button.hidden = this.isFull;
  }

  add() {
    const { media } = this.form;
    media.picker.open({ picked: ([picture]) => this.file(picture), chose: ([file]) => this.bring(file) });
  }

  file(picture) {
    this.form.media.learn(picture);
    this.form.did(this.insert({ id: picture.id }, null));
  }

  choose(one) {
    if (this.isFull || this.rows.some(({ id }) => id === one.id)) return;
    this.form.known.set(one.id, one);
    this.form.did(this.insert({ id: one.id }, this.rows.at(-1)?.id ?? null));
    if (this.isFull) this.rows.at(-1).grip.focus();
  }
}
// One file is sent as many are.
for (const name of ['deliver', 'failed']) Chosen.prototype[name] = Gallery.prototype[name];
Chosen.prototype.waiting = new Set();
Chosen.prototype.place = function place([picture]) {
  this.file(picture);
};
Chosen.prototype.bring = function bring(file) {
  return Gallery.prototype.bring.call(this, [file].flat(), null);
};

/** The field that finds what can be pointed at, by its title. */
class Finder extends Leads {
  constructor(input, label, kinds, chosen) {
    super(input, label, kinds);
    this.chosen = chosen;
  }

  optionOf(one, index) {
    const option = super.optionOf(one, index);
    this.found = index ? this.found : new Map();
    this.found.set(one.id, one);
    if (this.isTaken?.(one.id)) option.setAttribute('aria-disabled', 'true');
    return option;
  }

  choose({ dataset: { id } }) {
    this.close();
    this.input.value = '';
    this.chosen(this.found.get(id));
  }

  tell() {}
}

const KINDS = { rich: RichText, group: Group, rows: Rows, gallery: Gallery, chosen: Chosen, file: Chosen };
/** The field for an element that holds others or a text with formatting, or null when it's a simple one. */
export function holderOf(element, form) {
  const kind = KINDS[element.dataset.kind];
  if (!kind) return null;
  const field = new kind(element, form);
  listOf.set(element, field);
  return field;
}

/** Where a row lands: between two others, in its own list or another one like it. */
class Landing {
  constructor(top) {
    this.row = rowOf.get(top.parentElement);
    this.list = this.row.list;
    this.name = this.row.title;
    this.along = 0;
    this.line = made('div', 'drop-line is-fixed');
    let box = this.list.element.parentElement;
    while (box && box !== document.body && !(/auto|scroll/.test(getComputedStyle(box).overflowY) && box.scrollHeight > box.clientHeight)) box = box.parentElement;
    this.scroller = box === document.body ? null : box;
  }

  read() {
    this.list = this.row.list;
    this.row.element.classList.add('is-moving');
    return this.row.element.isConnected;
  }

  find({ clientY: y }) {
    const boxes = this.list.lists.filter(({ element }) => !this.row.element.contains(element)).map((list) => ({ list, box: box(list.element) }));
    const far = ({ box: { top, bottom } }) => Math.max(top - y, y - bottom, 0);
    const [{ list }] = boxes.sort((one, other) => far(one) - far(other) || one.box.height - other.box.height);
    const others = list.rows.filter((row) => row !== this.row);
    const index = others.findIndex(({ element }) => {
      const { top, bottom } = box(element);
      return y < (top + bottom) / 2;
    });
    const at = index < 0 ? others.length : index;
    return { list, above: others[at - 1], below: others[at], isPossible: list === this.list || !list.isFull };
  }

  show({ list, above, below, isPossible }) {
    this.line.hidden = !isPossible;
    const { left, width, top } = list.holder.getBoundingClientRect();
    const y = above ? box(above.element).bottom : below ? box(below.element).top : top;
    lineAt(this.line, y, left, width);
    const { say } = list.form;
    if (!isPossible) return say('row-lands-nowhere', { count: list.most });
    const holder = list === this.list ? null : list.element.closest('.row');
    const inside = holder ? `${rowOf.get(holder).title}: ` : '';
    return inside + (above ? say('row-lands-after', { name: above.title }) : say('row-lands-first'));
  }

  drop({ list, above, isPossible }) {
    if (isPossible) this.list.move(this.row, list, above?.id ?? null);
  }

  leave() {
    this.line.remove();
  }

  end() {
    this.row.element.classList.remove('is-moving');
    if (this.row.element.isConnected) this.row.grip.focus({ preventScroll: true });
  }
}
const box = (element) => element.getBoundingClientRect();

sorting({ rows: '.row-top', isnt: '.menu-holder', lift: (top) => new Landing(top) });
