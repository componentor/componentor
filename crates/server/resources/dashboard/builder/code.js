// The page as text, beside the page itself. Both ways are live: what is written here is on the page as soon as it can be read,
// and what happens on the page is written here. What is only half written never disturbs the page: that stays as it was, and the
// line says what is wrong with it. And the page never disturbs that: what is half written stays, whatever happens on the page, until
// it's whole or somebody takes it away. The core compares it with the page that it was begun from.
import { carryPart } from '../editor/text.js';
import { CodeField, indentOf } from './code-field.js';
import { complete } from './complete.js';
import { linesOf } from './highlight.js';

export class Code extends CodeField {
  /** `chosen` hears which element the cursor is in, and `half` whether something here is only half written. */
  constructor(root, { book, catalog, say, chosen, half }) {
    super(root, { say, half });
    Object.assign(this, { book, catalog, chosen });
    this.only = root.querySelector('[data-only]');
    this.lines = [];
    this.id = null;
    /** The element whose text is all that is shown, or null for the whole page. */
    this.part = null;
    for (const name of ['keyup', 'click']) this.input.addEventListener(name, (event) => this.looked(event));
    this.only.addEventListener('change', () => {
      this.part = this.only.checked ? this.id : null;
      this.read(true);
    });
  }

  linesOf(text) {
    return linesOf(text);
  }

  offers(text, at) {
    return complete(text, at, this.catalog);
  }

  /** What was written is set as everything else is, when it's whole. */
  left() {
    if (!this.error) this.read();
  }

  fail(error) {
    super.fail(error);
    this.only.disabled = Boolean(error) || (!this.id && !this.part);
  }

  open(isOpen) {
    this.root.hidden = !isOpen;
    if (isOpen && !this.error) this.read(true);
    else if (isOpen) this.paint();
  }

  // From the page to the text.

  /** Get the text from the page. The core keeps that page, to compare with what is written here. */
  read(isAll = false) {
    if (!this.isOpen) return;
    const { text, lines } = this.book.ask({ do: 'text', is_held: true });
    this.full = text.replace(/\n$/, '');
    /** The same as the page itself would write it. */
    this.plain = this.full;
    this.lines = lines;
    this.base = this.book.page;
    this.typed = [];
    this.fail(null);
    this.put(isAll);
  }

  /** Something has happened on the page. */
  changed(by) {
    // What is half written waits. It's put together with what is new as soon as it's whole.
    if (!this.isOpen || by === 'code' || this.error) return;
    if (document.activeElement === this.input && this.plain) this.join();
    else this.read();
  }

  /** Only what others have changed comes in while somebody writes here. The rest stays as it was written, also a space that the
   * next word is about to follow. */
  join() {
    const { text, lines } = this.book.ask({ do: 'text', is_held: true });
    const [now, was, mine] = [text.replace(/\n$/, ''), this.plain, this.full].map((one) => one.split('\n'));
    if (was.length !== mine.length) return this.read();
    let start = 0;
    while (start < Math.min(now.length, was.length) && now[start] === was[start]) start += 1;
    let end = 0;
    while (end < Math.min(now.length, was.length) - start && now.at(-1 - end) === was.at(-1 - end)) end += 1;
    this.full = [...mine.slice(0, start), ...now.slice(start, now.length - end), ...mine.slice(mine.length - end)].join('\n');
    this.plain = now.join('\n');
    this.lines = lines;
    this.base = this.book.page;
    return this.put();
  }

  /** The lines that are shown: all of them, or those of one element without the space before them. */
  range() {
    const all = this.full.split('\n');
    const found = this.part && this.lines.find(([id]) => id === this.part);
    if (!found) return { all, first: 0, last: all.length, indent: 0 };
    const [, first, last] = found;
    return { all, first: first - 1, last, indent: indentOf(all[first - 1]) };
  }

  put(isAll) {
    if (this.part && !this.book.find(this.part)) this.part = null;
    const { all, first, last, indent } = this.range();
    const text = all.slice(first, last).map((line) => line.slice(Math.min(indent, indentOf(line)))).join('\n');
    const { input } = this;
    if (input.value !== text) {
      // The cursor stays at the same words.
      const [from, to] = carryPart(input.value, text, input.selectionStart, input.selectionEnd);
      input.value = text;
      input.setSelectionRange(from, to);
    }
    this.paint();
    this.mark(isAll);
  }

  // From the text to the page.

  written(isTurn = false) {
    const { all, first, last, indent } = this.range();
    const lines = this.input.value.split('\n').map((line) => (line ? ' '.repeat(indent) + line : line));
    const text = [...all.slice(0, first), ...lines, ...all.slice(last)].join('\n');
    this.whole = text;
    this.paint();
    const answer = this.book.write(text, `code ${this.turns}`);
    if (answer.error) {
      this.fail({ says: answer.error, language: answer.language, line: (answer.line ?? 1) - first, character: answer.character });
    } else {
      this.fail(null);
      this.full = text;
      this.plain = answer.held.replace(/\n$/, '');
      this.lines = answer.lines;
      this.base = this.book.page;
      if (!isTurn) this.typed = [];
      // Others have changed the page since this text was made: their lines come in now.
      if (this.book.isTextOld) this.join();
      if (this.part && !this.book.find(this.part)) this.follow();
      this.mark();
    }
    this.suggest();
  }

  /** Take away what is half written, and show the page as it is. */
  letGo() {
    this.error = null;
    this.fail(null);
    this.read(true);
  }

  /** What to bring back when the window is closed with it: the text, and the page that it was begun from. */
  kept() {
    return { kind: 'code', page: this.base, text: this.whole };
  }

  /** `kept` is from a window that was closed. */
  bring({ page, text }) {
    const { text: was, lines, error } = this.book.ask({ do: 'hold', page });
    if (error) return false;
    this.base = page;
    this.part = null;
    this.full = was.replace(/\n$/, '');
    this.plain = this.full;
    this.lines = lines;
    this.input.value = text;
    this.written();
    return true;
  }

  /** The element that was shown alone is another one now: whatever is in its place. */
  follow() {
    const line = this.lineAt(this.input.selectionStart);
    this.part = this.at(line)?.[0] ?? null;
    this.only.checked = Boolean(this.part);
    if (!this.part) this.read(true);
  }

  // Colors, and what is chosen.

  lineAt(at) {
    return this.range().first + this.input.value.slice(0, at).split('\n').length;
  }

  /** The innermost element on a line. */
  at(line) {
    return this.lines.findLast(([, first, last]) => first <= line && line <= last) ?? null;
  }

  /** The cursor is somewhere else: the element there is chosen on the page too. */
  looked({ type, key }) {
    if (type === 'keyup' && !/^(Arrow|Home|End|Page)/.test(key)) return;
    if (type === 'click') this.close();
    if (this.error || !this.list.hidden) return;
    const [id] = this.at(this.lineAt(this.input.selectionStart)) ?? [];
    if (id && id !== this.id) this.chosen(id);
  }

  /** Another element is chosen. */
  choose(id) {
    this.id = id;
    this.only.disabled = Boolean(this.error) || (!id && !this.part);
    if (this.part && id && this.part !== id && document.activeElement !== this.input) {
      this.part = id;
      if (this.isOpen && !this.error) this.put(true);
    }
    this.mark(document.activeElement !== this.input);
  }

  mark(isSeen = false) {
    if (!this.isOpen) return;
    const { first: begin } = this.range();
    const [, first = 0, last = -1] = (!this.part && !this.error && this.lines.find(([id]) => id === this.id)) || [];
    const { children } = this.colors;
    const now = new Set();
    for (let line = first; line <= last; line += 1) if (children[line - begin - 1]) now.add(children[line - begin - 1]);
    // Only the lines that are chosen, or were: a page can have ten thousand.
    for (const line of this.marked ?? []) if (!now.has(line)) line.classList.remove('is-chosen');
    for (const line of now) line.classList.add('is-chosen');
    this.marked = now;
    const [line] = now;
    if (isSeen && line) this.see(line);
  }

  /** Bring a line into view when it isn't. That has to know how high every line is, which takes a while on a long page, so it
   * waits until what somebody just did is on the screen. */
  see(line) {
    this.seen = line;
    requestAnimationFrame(() => setTimeout(() => {
      if (this.seen !== line) return;
      this.seen = null;
      if (line.isConnected && !this.root.hidden) line.scrollIntoView({ block: 'nearest' });
    }));
  }
}
