// CSS that somebody writes: for the element that is chosen, for this page, or for the whole site. It's seen at once, and goes where
// everything else that is changed goes: on the page, or into the design that somebody tries out. There's one text for each of the
// three, and one that is only half written waits for itself, whichever of them is open.
import { carryPart } from '../editor/text.js';
import { CodeField } from './code-field.js';
import { match } from './complete.js';
import { cssNext, cssParts } from './css-words.js';
import { byLine } from './highlight.js';

const CSS = 'core/css';
/** The most steps to go back through in the CSS of the site, which the page knows nothing of. */
const STEPS = 200;

export class Css extends CodeField {
  begins = /[\w@:\s(,-]/;
  opens = /\{$/;
  closes = /^\s*\}/;

  /** `half` hears what is only half written: `{ key, what, id, text }`, with `isHalf`. `stray` gets a text whose element is gone, and
   * `picture` lets somebody choose one. `aimed` hears that it's for something else now, or closed. */
  constructor(root, { book, catalog, design, say, half, stray, picture, aimed }) {
    super(root, { say, half: (isHalf) => this.isLeft(isHalf) });
    Object.assign(this, { book, catalog, design, tell: half, stray, aimed });
    /** What is half written, by what it's for. */
    this.halves = new Map();
    this.what = 'page';
    this.id = null;
    this.about = root.querySelector('[data-css-about]');
    this.choices = new Map([...root.querySelectorAll('[name="css-for"]')].map((input) => [input.value, input]));
    for (const [what, input] of this.choices) input.addEventListener('change', () => {
      this.left();
      this.aim(what);
    });
    root.querySelector('[data-css-picture]').addEventListener('click', () => picture(({ picture: id }, pictures) => {
      this.pictures = pictures;
      const { value, selectionStart: from, selectionEnd: to } = this.input;
      const isIn = /url\(\s*$/.test(value.slice(0, from));
      this.type(isIn ? `"picture:${id}"${/^\s*\)/.test(value.slice(to)) ? '' : ')'}` : `url("picture:${id}")`);
      this.input.focus();
      return true;
    }));
  }

  linesOf(text) {
    return byLine(cssParts(text));
  }

  offers(text, at) {
    const next = cssNext(text.slice(0, at), this.catalog, this.what === 'element');
    return next && match(next.all, next.typed, at);
  }

  /** The element with the CSS of this page, or null while there's none. */
  get ofPage() {
    return this.book.page.root.find(({ type }) => type === CSS)?.id ?? null;
  }

  get key() {
    return this.what === 'element' ? this.id : this.what;
  }

  /** What is there now, wherever it's kept. */
  stands() {
    if (this.what === 'site') return this.design.now.changed.css ?? '';
    return this.book.find(this.what === 'page' ? this.ofPage : this.id)?.style?.css ?? '';
  }

  /** `chosen` is the element that is chosen on the page. */
  open(isOpen, chosen = null) {
    this.root.hidden = !isOpen;
    if (!isOpen) {
      this.aimed();
      return;
    }
    this.chosen = chosen;
    this.aim(this.what === 'element' && !chosen ? 'page' : this.what, chosen);
  }

  /** Write for something else: `what` is `element`, `page` or `site`. */
  aim(what, id = this.chosen) {
    // The CSS of the page has a place in it, that can be chosen like anything else.
    const isOfPage = what === 'element' && id !== null && id === this.ofPage;
    if (this.choices.get(what)?.hidden || (what === 'element' && !this.book.find(id))) what = 'page';
    this.what = isOfPage ? 'page' : what;
    this.id = this.what === 'element' ? id : null;
    this.typed = [];
    this.untyped = [];
    this.turns += 1;
    const half = this.halves.get(this.key);
    this.isHalf = Boolean(half);
    this.told = this.stands();
    this.input.value = half?.text ?? this.told;
    this.input.setSelectionRange(0, 0);
    this.scroller.scrollTop = 0;
    if (half) this.written(true);
    else {
      this.fail(null);
      this.paint();
    }
    this.close();
    this.showWhat();
  }

  showWhat() {
    const element = this.book.find(this.what === 'element' ? this.id : this.chosen);
    const isForElement = Boolean(element) && element.id !== this.ofPage;
    this.choices.get('element').disabled = !isForElement;
    for (const [what, input] of this.choices) input.checked = what === this.what;
    this.aimed();
    this.about.textContent = this.say(`css-for-${this.what}`, { name: element ? this.catalog.nameOf(element) : '' });
  }

  /** Another element is chosen on the page. */
  choose(id) {
    this.chosen = id;
    if (!this.isOpen) return;
    if (this.what === 'element' && id !== this.id) this.aim(id ? 'element' : 'page', id);
    else this.showWhat();
  }

  // From here to where it belongs.

  /** What was written is where it belongs, or `{ error }` says why not. */
  give(text) {
    const css = text.trim() ? text : null;
    const { pictures } = this;
    this.pictures = undefined;
    if (this.what === 'site') return this.design.put('css', css, pictures);
    const id = this.what === 'page' ? this.ofPage : this.id;
    if (!id && !css) return null;
    let wrong = null;
    const edit = id ? { do: 'set_style', block: id, style: { css } } : { do: 'insert', block: { type: CSS, style: { css } }, at: { start_of: null } };
    this.book.edit([edit], { key: `css ${this.key} ${this.turns}`, about: id ? [id] : [], pictures, by: 'css', isQuiet: true, wrong: (answer) => { wrong = answer; } });
    return wrong;
  }

  written(isTurn = false) {
    this.paint();
    // What this changes tells about it at once, and that is nobody else's work.
    this.isGiving = true;
    const wrong = this.give(this.input.value);
    this.isGiving = false;
    this.told = this.stands();
    if (wrong) this.fail({ says: wrong.error, language: wrong.language, line: wrong.line ?? 1, character: wrong.character });
    else {
      this.fail(null);
      if (!isTurn && this.what !== 'site') this.typed = [];
    }
    if (this.typed.length > STEPS) this.typed.shift();
    this.suggest();
  }

  /** Whether it goes back, or on, by itself. */
  canTurn(what) {
    if (!this.isOpen) return false;
    return what === 'undo' ? (this.what === 'site' || Boolean(this.error)) && this.typed.length > 0 : this.untyped.length > 0;
  }

  /** The page knows the steps of what is on it. Those of the site's CSS are only here. */
  turn(what) {
    const isOfSite = this.isOpen && this.what === 'site';
    const { error } = this;
    if (isOfSite) this.error ??= {};
    const isDone = super.turn(what);
    if (isOfSite && !isDone) this.error = error;
    // Whoever is in this text never takes back something on the page, which it has nothing to do with.
    return isDone || (isOfSite && this.root.contains(document.activeElement));
  }

  /** Nobody writes here just now. A place for CSS that has none left goes. */
  left() {
    if (!this.isOpen || this.error || this.what !== 'page' || this.input.value.trim()) return;
    const id = this.ofPage;
    if (id && !this.stands()) this.book.edit([{ do: 'remove', block: id }], { key: `css page ${this.turns}`, about: [id], by: 'css' });
  }

  // From there to here.

  /** Something is different on the page or in the design. */
  changed(by) {
    for (const [key, { what, id, text }] of this.halves) {
      if (what !== 'element' || this.book.find(id)) continue;
      this.halves.delete(key);
      this.tell(false, { key });
      this.stray(text);
      if (key === this.key) this.isHalf = false;
    }
    if (!this.isOpen) return;
    if (this.what === 'element' && !this.book.find(this.id)) {
      this.aim('page', null);
      return;
    }
    if (this.isGiving || by === 'css' || this.halves.has(this.key)) return;
    const now = this.stands();
    if (now === this.told) return;
    this.told = now;
    const { input } = this;
    const [from, to] = carryPart(input.value, now, input.selectionStart, input.selectionEnd);
    input.value = now;
    input.setSelectionRange(from, to);
    this.typed = [];
    this.fail(null);
    this.paint();
  }

  // What is only half written.

  isLeft(isHalf) {
    const { key, what, id } = this;
    if (isHalf) this.halves.set(key, { what, id, text: this.input.value });
    else this.halves.delete(key);
    this.tell(isHalf, { key, ...this.halves.get(key) });
  }

  /** Take away what is half written of one of them. Gives what it was. */
  letGo(key) {
    const was = this.halves.get(key);
    this.halves.delete(key);
    this.tell(false, { key });
    if (key === this.key) this.again();
    return was;
  }

  /** What was half written in a window that was closed, or was let go. Whether it has a place here. */
  bring({ what, id, text }) {
    const key = what === 'element' ? id : what;
    if (!this.choices.has(what) || this.choices.get(what).hidden || (what === 'element' && !this.book.find(id)) || this.halves.has(key)) return false;
    this.halves.set(key, { what, id, text });
    this.tell(true, { key, what, id, text });
    if (key === this.key) this.again();
    return true;
  }

  again() {
    if (this.isOpen) this.aim(this.what, this.id ?? this.chosen);
  }
}
