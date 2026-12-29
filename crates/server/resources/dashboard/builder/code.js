// The page as text, beside the page itself. Both ways are live: what is written here is on the page as soon as it can be read,
// and what happens on the page is written here. What is only half written never disturbs the page: that stays as it was, and the
// line says what is wrong with it. And the page never disturbs that: what is half written stays, whatever happens on the page, until
// it's whole or somebody takes it away. The core compares it with the page that it was begun from.
import { carry } from '../editor/text.js';
import { complete } from './complete.js';
import { make } from './controls.js';
import { linesOf } from './highlight.js';

const indentOf = (line) => /^ */.exec(line)[0].length;

export class Code {
  /** `chosen` hears which element the cursor is in, and `half` whether something here is only half written. */
  constructor(root, { book, catalog, say, chosen, half }) {
    Object.assign(this, { root, book, catalog, say, chosen, half });
    this.input = root.querySelector('textarea');
    this.colors = root.querySelector('pre');
    this.problem = root.querySelector('[data-problem]');
    this.scroller = root.querySelector('.build-code-text');
    this.list = root.querySelector('[role="listbox"]');
    this.only = root.querySelector('[data-only]');
    this.turns = 0;
    this.shown = [];
    this.lines = [];
    this.id = null;
    /** The text at each step since it was whole, to go back through, and those that were gone back from. */
    this.typed = [];
    this.untyped = [];
    this.error = null;
    /** The element whose text is all that is shown, or null for the whole page. */
    this.part = null;
    this.input.addEventListener('beforeinput', (event) => this.before(event));
    this.input.addEventListener('input', () => {
      this.untyped = [];
      this.written();
    });
    this.input.addEventListener('keydown', (event) => this.pressed(event));
    this.input.addEventListener('blur', () => {
      this.turns += 1;
      this.close();
      // What was written is set as everything else is, when it's whole.
      if (!this.error) this.read();
    });
    for (const name of ['keyup', 'click']) this.input.addEventListener(name, (event) => this.looked(event));
    this.only.addEventListener('change', () => {
      this.part = this.only.checked ? this.id : null;
      this.read(true);
    });
    this.list.addEventListener('pointerdown', (event) => {
      event.preventDefault();
      const option = event.target.closest('[role="option"]');
      if (option) this.take(Number(option.dataset.index));
    });
  }

  get isOpen() {
    return !this.root.hidden;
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
      const [from, to] = [input.selectionStart, input.selectionEnd].map((at) => carry(input.value, text, at));
      input.value = text;
      input.setSelectionRange(from, to);
    }
    this.paint();
    this.mark(isAll);
  }

  // From the text to the page.

  /** The next letters. What stood here before them is a step, for each word and each line. */
  before({ inputType, data }) {
    const { value } = this.input;
    const isStep = !this.typed.length || !inputType?.startsWith('insertText') || /\s/.test(data ?? '') || inputType !== this.lastInput;
    this.lastInput = inputType;
    if (isStep) this.step(value);
  }

  step(value = this.input.value) {
    if (this.typed.at(-1)?.value !== value) this.typed.push({ value, at: this.input.selectionStart });
  }

  /** Go back here first, as long as something is half written. Whether there was anything to go back to. */
  turn(what) {
    const [from, to] = what === 'undo' ? [this.typed, this.untyped] : [this.untyped, this.typed];
    if (!this.isOpen || (what === 'undo' && !this.error) || !from.length) return false;
    const { value, at } = from.pop();
    const { input } = this;
    to.push({ value: input.value, at: input.selectionStart });
    input.value = value;
    input.setSelectionRange(at, at);
    this.written(true);
    this.close();
    return true;
  }

  written(isTurn = false) {
    const { all, first, last, indent } = this.range();
    const lines = this.input.value.split('\n').map((line) => (line ? ' '.repeat(indent) + line : line));
    const text = [...all.slice(0, first), ...lines, ...all.slice(last)].join('\n');
    this.whole = text;
    this.paint();
    const answer = this.book.write(text, `code ${this.turns}`);
    if (answer.error) {
      this.fail({ says: answer.error, language: answer.language, line: (answer.line ?? 1) - first });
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

  fail(error) {
    this.error = error;
    const { problem, input } = this;
    problem.hidden = !error;
    input.setAttribute('aria-invalid', String(Boolean(error)));
    this.only.disabled = Boolean(error) || (!this.id && !this.part);
    // Each time, so that all of it is kept.
    if (error || this.isHalf) {
      this.isHalf = Boolean(error);
      this.half(this.isHalf);
    }
    for (const line of this.colors.querySelectorAll('.is-wrong')) line.classList.remove('is-wrong');
    if (!error) return;
    const line = Math.max(1, Math.min(error.line, this.colors.childElementCount));
    this.colors.children[line - 1]?.classList.add('is-wrong');
    problem.querySelector('b').textContent = this.say('line', { line });
    // What is to be written as it is stands between ` and `.
    const words = problem.querySelector('[lang]');
    words.lang = error.language ?? 'en';
    words.replaceChildren(...error.says.split('`').map((words, index) => (index % 2 ? make('code', {}, words) : words)));
  }

  // Colors, and what is chosen.

  /** Only the lines that are different are made again. */
  paint() {
    const lines = linesOf(this.input.value);
    const keys = lines.map((line) => JSON.stringify(line));
    const { colors, shown } = this;
    let start = 0;
    while (start < keys.length && keys[start] === shown[start]) start += 1;
    let end = 0;
    while (end < Math.min(keys.length, shown.length) - start && keys.at(-1 - end) === shown.at(-1 - end)) end += 1;
    for (let index = shown.length - end - 1; index >= start; index -= 1) colors.children[index].remove();
    const next = colors.children[start] ?? null;
    for (let index = start; index < keys.length - end; index += 1) {
      const line = make('div', {}, ...lines[index].map(([kind, words]) => (kind ? make('span', { className: `is-${kind}` }, words) : words)));
      if (!lines[index].length) line.append(document.createElement('br'));
      colors.insertBefore(line, next);
    }
    this.shown = keys;
  }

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

  // Completing.

  suggest(isAsked = false) {
    const { input } = this;
    const at = input.selectionStart;
    const found = at === input.selectionEnd && (isAsked || /[\w<"./:;\s-]/.test(input.value[at - 1] ?? '')) ? complete(input.value, at, this.catalog) : null;
    if (!found || (!isAsked && /\n/.test(input.value[at - 1]))) return this.close();
    this.found = { ...found, at };
    this.list.replaceChildren(...found.items.map(({ word, says }, index) => {
      const option = make('div', { role: 'option', id: `build-code-${index}`, 'aria-selected': 'false' }, make('b', {}, word), says ? make('span', {}, says) : '');
      option.dataset.index = index;
      return option;
    }));
    this.list.hidden = false;
    const { left, bottom, top } = this.pointOf(found.from);
    const { left: near, top: over, width, height } = this.root.getBoundingClientRect();
    const isAbove = bottom - over + this.list.offsetHeight + 8 > height;
    Object.assign(this.list.style, { left: `${Math.max(8, Math.min(left - near, width - this.list.offsetWidth - 8))}px`, top: `${isAbove ? top - over - this.list.offsetHeight - 4 : bottom - over + 4}px` });
    return this.point(0);
  }

  /** Where a character is on the screen. */
  pointOf(at) {
    const lines = this.input.value.slice(0, at).split('\n');
    const line = this.colors.children[lines.length - 1];
    let left = lines.at(-1).length;
    const range = document.createRange();
    range.selectNodeContents(line);
    const texts = document.createTreeWalker(line, NodeFilter.SHOW_TEXT);
    for (let node = texts.nextNode(); node; node = texts.nextNode()) {
      if (left <= node.length) {
        range.setStart(node, left);
        range.setEnd(node, left);
        break;
      }
      left -= node.length;
    }
    const spot = range.getBoundingClientRect();
    return spot.height ? spot : line.getBoundingClientRect();
  }

  point(index) {
    const options = [...this.list.children];
    this.index = (index + options.length) % options.length;
    options.forEach((option, at) => option.setAttribute('aria-selected', String(at === this.index)));
    options[this.index].scrollIntoView({ block: 'nearest' });
    this.input.setAttribute('aria-activedescendant', options[this.index].id);
  }

  close() {
    this.list.hidden = true;
    this.input.removeAttribute('aria-activedescendant');
  }

  take(index) {
    const { from, items } = this.found;
    const { put, cursor = -1, isMore } = items[index];
    this.close();
    this.type(put, from, cursor < 0 ? put.length : cursor);
    if (isMore || /""$/.test(put)) this.suggest(true);
    else this.close();
  }

  /** Put words in the text, as if somebody had written them. */
  type(words, from = this.input.selectionStart, cursor = words.length) {
    const { input } = this;
    this.step();
    this.untyped = [];
    input.setRangeText(words, from, input.selectionEnd, 'end');
    input.setSelectionRange(from + cursor, from + cursor);
    this.written();
  }

  pressed(event) {
    const { key } = event;
    if (event.isComposing) return;
    // The cursor may be somewhere else by now.
    if (!this.list.hidden && this.found.at !== this.input.selectionStart) this.close();
    const isOpen = !this.list.hidden;
    if (key === ' ' && event.ctrlKey) this.suggest(true);
    else if (isOpen && key === 'ArrowDown') this.point(this.index + 1);
    else if (isOpen && key === 'ArrowUp') this.point(this.index - 1);
    else if (isOpen && (key === 'Enter' || key === 'Tab') && !event.metaKey && !event.ctrlKey) this.take(this.index);
    else if (isOpen && key === 'Escape') this.close();
    else if (key === 'Enter' && !event.metaKey && !event.ctrlKey) this.newLine();
    else return;
    event.preventDefault();
    event.stopPropagation();
  }

  /** The next line begins below this one, or further in when something was opened. */
  newLine() {
    const { input } = this;
    const before = input.value.slice(0, input.selectionStart);
    const line = before.slice(before.lastIndexOf('\n') + 1);
    const indent = ' '.repeat(indentOf(line));
    const isOpened = /<[a-z][^>]*[^/]>$|<[a-z]+>$/i.test(line);
    const isBetween = isOpened && input.value.slice(input.selectionEnd).startsWith('</');
    this.turns += 1;
    const inside = `\n${indent}${isOpened ? '  ' : ''}`;
    this.type(isBetween ? `${inside}\n${indent}` : inside, input.selectionStart, inside.length);
    this.close();
  }
}
