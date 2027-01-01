// A place to write code in: with a number for each line, colors, what can come next, and the steps of what is only half written.
// The words are in an ordinary field, so everything works there that works in any other, and the colors lie behind it. What the
// code is, and what becomes of it, is up to `Code`, for a page as text, and `Css`.
import { make } from './controls.js';

export const indentOf = (line) => /^ */.exec(line)[0].length;

export class CodeField {
  /** After these letters it says what can come next, without anybody asking. */
  begins = /[\w<"./:;\s-]/;
  /** What a line ends with when the next one is further in, and what follows when that is closed already. */
  opens = /<[a-z][^>]*[^/]>$|<[a-z]+>$/i;
  closes = /^<\//;

  /** `half` hears whether something here is only half written. */
  constructor(root, { say, half }) {
    Object.assign(this, { root, say, half });
    this.input = root.querySelector('textarea');
    this.colors = root.querySelector('pre');
    this.problem = root.querySelector('[data-problem], [data-css-problem]');
    this.scroller = root.querySelector('.build-code-text');
    this.list = root.querySelector('[role="listbox"]');
    this.turns = 0;
    this.shown = [];
    /** The text at each step since it was whole, to go back through, and those that were gone back from. */
    this.typed = [];
    this.untyped = [];
    this.error = null;
    this.input.addEventListener('beforeinput', (event) => this.before(event));
    this.input.addEventListener('input', () => {
      this.untyped = [];
      this.written();
    });
    this.input.addEventListener('keydown', (event) => this.pressed(event));
    this.input.addEventListener('blur', () => {
      this.turns += 1;
      this.close();
      this.left();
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

  fail(error) {
    this.error = error;
    const { problem, input } = this;
    problem.hidden = !error;
    input.setAttribute('aria-invalid', String(Boolean(error)));
    // Each time, so that all of it is kept.
    if (error || this.isHalf) {
      this.isHalf = Boolean(error);
      this.half(this.isHalf);
    }
    for (const line of this.colors.querySelectorAll('.is-wrong')) line.classList.remove('is-wrong');
    if (!error) return;
    const line = Math.max(1, Math.min(error.line, this.colors.childElementCount));
    this.colors.children[line - 1]?.classList.add('is-wrong');
    problem.querySelector('b').textContent = error.character ? this.say('line-character', { line, character: error.character }) : this.say('line', { line });
    // What is to be written as it is stands between ` and `.
    const words = problem.querySelector('[lang]');
    words.lang = error.language ?? 'en';
    words.replaceChildren(...error.says.split('`').map((words, index) => (index % 2 ? make('code', {}, words) : words)));
  }

  /** Only the lines that are different are made again. */
  paint() {
    const lines = this.linesOf(this.input.value);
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

  // What can come next.

  suggest(isAsked = false) {
    const { input } = this;
    const at = input.selectionStart;
    const found = at === input.selectionEnd && (isAsked || this.begins.test(input.value[at - 1] ?? '')) ? this.offers(input.value, at) : null;
    if (!found || (!isAsked && /\n/.test(input.value[at - 1]))) return this.close();
    this.found = { ...found, at };
    this.list.replaceChildren(...found.items.map(({ word, says }, index) => {
      const option = make('div', { role: 'option', id: `${this.list.id}-${index}`, 'aria-selected': 'false' }, make('b', {}, word), says ? make('span', {}, says) : '');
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
    const isOpened = this.opens.test(line);
    const isBetween = isOpened && this.closes.test(input.value.slice(input.selectionEnd));
    this.turns += 1;
    const inside = `\n${indent}${isOpened ? '  ' : ''}`;
    this.type(isBetween ? `${inside}\n${indent}` : inside, input.selectionStart, inside.length);
    this.close();
  }
}
