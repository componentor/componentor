// Where someone writes: an editable part of the page that always shows a page of lines.
//
// The browser types: letters, input methods, autocorrect and phone keyboards all change the text of one line, and
// the line is read afterwards. What concerns more than one line is stopped and done as an action on the page, and
// then shown. So the page is never made from HTML that a browser left behind.
import {
  at, copyOf, describe, inOrder, insertPage, insertText, isCaret, joinAfter, joinBefore, remove, removeLine, setLink, split, toggleMark,
} from './actions.js';
import { Built } from './built.js';
import { merge, without } from './changes.js';
import { fromTransfer, toTransfer } from './paste.js';
import { isEmpty, isText, isUnfinished, lengthOf, newLine, samePage, tidy, treeOf } from './page.js';
import { carry, carryCursor, clean, isAddress, isBesideWord, isGlued, isInWord, lookAt, runsOf, splice } from './text.js';

const EMPTY = { lines: [], ordered: {} };
const TAGS = { quote: 'blockquote', item: 'li', paragraph: 'p', picture: 'figure', raw: 'div' };
/** Every element that has a line of its own. */
const LINES = '[data-block], [data-raw], [data-picture]';
const idOf = ({ dataset }) => dataset.block ?? dataset.raw ?? dataset.picture;

export class Surface {
  /** `changed` is called after every change by the person, `looked` when the selection or the page is another, and
   * `clashed` when something can't be undone, and `shown` when the elements on the screen may be others. `pictures` makes the elements of pictures, shows what they
   * say, and gets the files that are pasted. With
   * `isOnlyText` no picture comes in with what is pasted. */
  constructor(root, { say, pictures, changed, looked, shown, clashed = () => {}, isOnlyText = false }) {
    Object.assign(this, { root, pictures, changed, looked, shown, clashed, isOnlyText });
    this.built = new Built({
      say,
      write: (id, words, text) => this.describe(id, words, `words ${text}`),
      leave: (id) => this.leave(id, 1),
      pressed: (event) => this.pressed(event),
    });
    this.boxes = new Map();
    this.past = [];
    this.future = [];
    this.page = EMPTY;
    this.isComposing = false;
    this.observer = new MutationObserver((records) => this.absorb(records));
    // What happens in the fields of a picture or a part is theirs.
    const isOurs = ({ target }) => !target.closest?.('[data-picture], [data-raw] textarea');
    for (const name of ['beforeinput', 'input', 'keydown', 'compositionstart', 'compositionend', 'dragstart', 'dragend', 'drop', 'blur', 'pointerdown']) {
      root.addEventListener(name, (event) => isOurs(event) && this[name](event));
    }
    // Browsers don't agree about where these happen when a picture is chosen.
    for (const name of ['copy', 'cut', 'paste']) {
      document.addEventListener(name, (event) => {
        const { activeElement } = document;
        if (activeElement === root || (root.contains(activeElement) && activeElement.matches('[data-picture]'))) this[name](event);
      });
    }
    document.addEventListener('selectionchange', () => this.selected());
  }

  // Showing.

  /** Show a page from somewhere else, such as with what others changed. The person stays where they are. */
  show(page) {
    // A browser says a little later that someone has clicked somewhere else.
    if (document.activeElement === this.root && !this.isComposing) this.selection = this.read() ?? this.selection;
    // With the words they were at, when others changed the text around them.
    const move = this.selection && isCaret(this.selection) ? carryCursor : carry;
    const carried = ({ id, offset }) => {
      const [before, after] = [this.page, page].map(({ lines }) => lines.find((line) => line.id === id));
      return { id, offset: before && after ? move(before.text, after.text, offset) : offset };
    };
    if (this.selection) {
      const { focus } = this.selection;
      this.selection = { anchor: carried(this.selection.anchor), focus: carried(focus) };
      const [before, after] = [this.page, page].map(({ lines }) => lines.find(({ id }) => id === focus.id)?.text);
      const at = this.selection.focus;
      const isStill = this.beside && samePoint(this.beside, focus) && isInWord(after?.[at.offset]);
      const isNew = before !== undefined && after !== undefined && isBesideWord(before, after, focus.offset, at.offset);
      /** Where the word after the cursor is somebody else's, and came while the cursor stood there. */
      this.beside = isCaret(this.selection) && (isStill || isNew) ? at : null;
    }
    this.page = page.lines.length ? page : { ...page, lines: [newLine()] };
    this.selection ??= at(this.page.lines[0].id);
    // An input method would lose what it's writing. It's shown when that is done.
    if (this.isComposing) return;
    this.render();
    this.looked();
  }

  /** Show a page that something made here for the person, such as a tool. It's one step to undo, and they stay where they are. */
  put(page) {
    this.sync();
    const { page: before, selection: from } = this;
    this.show(page);
    if (samePage(before, this.page)) return;
    this.past.push({ before, after: this.page, from, selection: this.selection, kind: null });
    this.future = [];
    this.looked();
  }

  render() {
    const tree = treeOf(this.page);
    const boxes = new Map();
    const build = (id) => {
      const node = tree.get(id);
      const tag = node.type === 'list' ? (node.ordered ? 'ol' : 'ul') : TAGS[node.type] ?? `h${node.line.level}`;
      let box = this.boxes.get(id);
      if (box?.localName !== tag || (node.type === 'item') !== Boolean(box.dataset.item)) box = this.box(node, tag);
      boxes.set(id, box);
      if (node.type === 'item') this.write(box.firstChild, node.line);
      else if (node.type === 'picture') this.pictures.show(box, node.line);
      else if (node.type === 'raw') this.built.show(box, node.line);
      else if (node.line) this.write(box, node.line);
      if (['item', 'list', 'quote'].includes(node.type)) {
        fill(box, [...(node.type === 'item' ? [box.firstChild] : []), ...node.inside.map(build)]);
      }
      return box;
    };
    const { activeElement } = document;
    fill(this.root, tree.get(null).inside.map(build));
    this.boxes = boxes;
    // A picture that moves in the page loses the keyboard for a moment.
    if (activeElement !== document.activeElement && this.root.contains(activeElement)) activeElement.focus({ preventScroll: true });
    this.root.toggleAttribute('data-empty', this.page.lines.length === 1 && this.page.lines[0].type === 'paragraph' && isEmpty(this.page.lines[0]) && !this.page.lines[0].quote);
    // What was done here is no news.
    this.observer.takeRecords();
    this.observer.observe(this.root, { childList: true, characterData: true, subtree: true });
    this.select();
    this.shown?.();
  }

  box({ id, type }, tag) {
    if (type === 'picture') return this.pictures.make(id);
    if (type === 'raw') return this.built.make(id);
    const box = document.createElement(tag);
    if (type === 'item') {
      box.dataset.item = id;
      const words = document.createElement('div');
      words.dataset.block = id;
      box.append(words);
    } else if (type !== 'list' && type !== 'quote') {
      box.dataset.block = id;
    }
    return box;
  }

  /** Put the text of a line in its element, unless it's there already. */
  write(element, line) {
    const wanted = element.cloneNode(false);
    for (const { text, bold, italic, href } of runsOf(line)) {
      let node = document.createTextNode(text);
      for (const [tag, on] of [['em', italic], ['strong', bold], ['a', href]]) {
        if (!on) continue;
        const outer = document.createElement(tag);
        if (tag === 'a') outer.setAttribute('href', href);
        outer.append(node);
        node = outer;
      }
      wanted.append(node);
    }
    // An empty last line is only there for the browser with this.
    if (!line.text || line.text.endsWith('\n')) wanted.append(document.createElement('br'));
    element.normalize();
    if (!element.isEqualNode(wanted)) element.replaceChildren(...wanted.childNodes);
  }

  // Selecting.

  blockOf(id) {
    const box = this.boxes.get(id);
    return box?.dataset.item ? box.firstChild : box;
  }

  /** Put the selection of the page on the screen, when the person is here. */
  select() {
    if (!this.selection) return;
    const { lines } = this.page;
    const known = ({ id, offset }) => {
      const line = lines.find((one) => one.id === id);
      return line ? { id, offset: Math.min(offset, lengthOf(line)) } : null;
    };
    const focus = known(this.selection.focus) ?? known(this.selection.anchor) ?? { id: lines[Math.min(this.index ?? 0, lines.length - 1)].id, offset: 0 };
    this.selection = { anchor: known(this.selection.anchor) ?? focus, focus };
    this.index = lines.findIndex(({ id }) => id === focus.id);
    if (document.activeElement !== this.root || this.isComposing) return;
    // A picture isn't written in. It has the keyboard itself when it's chosen.
    if (this.chosenPicture()) {
      this.go();
      return;
    }
    const [one, other] = [this.pointAt(this.selection.anchor), this.pointAt(focus)];
    const now = getSelection();
    if (now.anchorNode === one[0] && now.anchorOffset === one[1] && now.focusNode === other[0] && now.focusOffset === other[1]) return;
    now.setBaseAndExtent(...one, ...other);
  }

  /** The picture that is chosen, if nothing else is. */
  chosenPicture() {
    const { anchor, focus } = this.selection;
    const line = anchor.id === focus.id && this.page.lines.find(({ id }) => id === focus.id);
    return line && line.type === 'picture' ? line : null;
  }

  /** Give the keyboard to what is selected. */
  go() {
    const line = this.chosenPicture();
    if (line) {
      const figure = this.blockOf(line.id);
      if (!figure.contains(document.activeElement)) figure.focus({ preventScroll: true });
      return;
    }
    if (document.activeElement !== this.root) this.root.focus({ preventScroll: true });
    this.select();
  }

  /** The place on the screen of a position in the page. */
  pointAt({ id, offset }) {
    const block = this.blockOf(id);
    if (block.dataset.raw || block.dataset.picture) return [block.parentNode, [...block.parentNode.childNodes].indexOf(block) + offset];
    const texts = document.createTreeWalker(block, NodeFilter.SHOW_TEXT);
    let left = offset;
    let last = null;
    while (texts.nextNode()) {
      last = texts.currentNode;
      if (left <= last.data.length) return [last, left];
      left -= last.data.length;
    }
    return last ? [last, last.data.length] : [block, 0];
  }

  /** The position in the page of a place on the screen. */
  positionOf(node, offset) {
    if (!this.root.contains(node)) return null;
    const element = node.nodeType === Node.TEXT_NODE ? node.parentElement : node;
    const block = element.closest(LINES);
    if (block) {
      if (!block.dataset.block) return { id: idOf(block), offset: 0 };
      return { id: block.dataset.block, offset: textIn(block, node, offset).length };
    }
    // Between two elements: the start of the next one, or the end of the last.
    const all = [...this.root.querySelectorAll(LINES)];
    const next = node.childNodes[offset];
    const found = next && all.find((one) => next.contains(one) || next.compareDocumentPosition(one) & Node.DOCUMENT_POSITION_FOLLOWING);
    if (found && node.contains(found)) return { id: idOf(found), offset: 0 };
    const last = all.filter((one) => node.contains(one)).at(-1) ?? all.at(-1);
    return last && { id: idOf(last), offset: last.dataset.raw ? 0 : last.dataset.picture ? 1 : textIn(last).length };
  }

  read(range) {
    const [anchor, focus] = range
      ? [this.positionOf(range.startContainer, range.startOffset), this.positionOf(range.endContainer, range.endOffset)]
      : [this.positionOf(getSelection().anchorNode ?? document, getSelection().anchorOffset), this.positionOf(getSelection().focusNode ?? document, getSelection().focusOffset)];
    const isHere = (position) => position && this.page.lines.some(({ id }) => id === position.id);
    return isHere(anchor) && isHere(focus) ? { anchor, focus } : null;
  }

  selected() {
    if (document.activeElement !== this.root || this.isComposing) return;
    // Something was typed, and its event is still to come.
    this.absorb(this.observer.takeRecords());
    const selection = this.read();
    if (!selection) return;
    if (this.look && !(isCaret(selection) && samePoint(selection.focus, this.look.at))) this.look = null;
    this.selection = selection;
    if (this.beside && !(isCaret(selection) && samePoint(selection.focus, this.beside))) this.beside = null;
    this.index = this.page.lines.findIndex(({ id }) => id === selection.focus.id);
    if (this.chosenPicture()) this.go();
    this.looked();
  }

  /** Read what was typed and chosen last, when its events are still to come. */
  sync() {
    if (document.activeElement !== this.root || this.isComposing) return;
    this.absorb(this.observer.takeRecords());
    this.selection = this.read() ?? this.selection;
  }

  // Changing.

  /** Do an action: a function that takes the page and the selection, and gives new ones. */
  act(action, ...more) {
    this.sync();
    const isHere = this.root.contains(document.activeElement);
    const { page, selection } = action(this.page, this.selection, ...more);
    const step = this.commit(this.apart(page, selection), selection);
    this.render();
    if (isHere) this.go();
    this.looked();
    return step;
  }

  /** Say something else about a picture. `kind` is for typing, where all of it is one step. Gives the step. */
  describe(id, settings, kind = null) {
    const { page, selection } = describe(this.page, at(id), id, settings);
    const step = this.commit(page, selection, kind && `${kind} ${id}`);
    this.refresh();
    return step;
  }

  /** The picture that a place was waiting for is there. Nobody did anything now, so it's no step of its own: it's as if it
   * had been there from the start. */
  settle(id, given) {
    const known = new Map();
    // What someone has said about it already stays.
    const settled = ({ settings, ...line }) => {
      const isDescribed = settings.description || settings.decorative;
      return { ...line, settings: { ...settings, ...(isDescribed ? { picture: given.picture } : given) } };
    };
    const withIt = (page) => {
      if (!known.has(page)) {
        const isWaiting = (line) => line.id === id && isUnfinished(line);
        known.set(page, page.lines.some(isWaiting) ? { ...page, lines: page.lines.map((line) => (isWaiting(line) ? settled(line) : line)) } : page);
      }
      return known.get(page);
    };
    for (const step of [...this.past, ...this.future]) Object.assign(step, { before: withIt(step.before), after: withIt(step.after) });
    this.page = withIt(this.page);
    this.changed();
    this.refresh();
  }

  /** Another page, by the person. `kind` is for typing, where a word is undone at once and not each letter. It gives the
   * step, if there was anything to do. */
  commit(page, selection, kind = null) {
    const before = this.page;
    const [last] = this.past.slice(-1);
    const isNew = !samePage(before, page);
    if (isNew) {
      const goesOn = kind && last?.kind === kind && last.after === before && samePoint(last.selection.focus, this.selection.focus);
      if (goesOn) Object.assign(last, { after: page, selection });
      else this.past.push({ before, after: page, from: this.selection, selection, kind });
      this.future = [];
    }
    this.page = page;
    this.selection = selection;
    this.index = page.lines.findIndex(({ id }) => id === selection.focus.id);
    if (before !== page) this.changed();
    return isNew ? this.past.at(-1) : null;
  }

  /** Take back one step, though others may have come after it. It's a step of its own. */
  takeBack({ before, after, from }) {
    this.sync();
    this.commit(merge(after, before, this.page), from);
    this.refresh();
    this.go();
  }

  /** Take back the last step, and nothing that others did since. Gives false when there's nothing, or when others have changed the same
   * thing: then the step is forgotten, and `clashed` is called. */
  undo() {
    return this.turn(this.past, this.future, ({ before, after, from }) => [without(before, after, this.page), from]);
  }

  redo() {
    return this.turn(this.future, this.past, ({ before, after, selection }) => [without(after, before, this.page), selection]);
  }

  turn(steps, others, back) {
    this.sync();
    const step = steps.pop();
    if (!step) return false;
    const isHere = this.root.contains(document.activeElement);
    const [page, selection] = back(step);
    if (!page) {
      this.looked();
      this.clashed();
      return false;
    }
    others.push({ ...step, kind: null });
    this.page = page.lines.length ? page : { ...page, lines: [newLine()] };
    this.selection = selection;
    this.render();
    if (isHere) this.go();
    this.changed();
    this.looked();
    return true;
  }

  /** What was typed gets this look, or the selection does. */
  mark(type) {
    this.sync();
    if (!isCaret(this.selection)) {
      this.act(toggleMark, type);
      return;
    }
    const { focus } = this.selection;
    const line = this.page.lines.find(({ id }) => id === focus.id);
    const now = this.look ?? { ...lookAt(line, focus.offset), at: focus };
    this.look = { ...now, [type]: !now[type] || undefined };
    this.looked();
  }

  /** Read what the browser did to the text. */
  absorb(all) {
    // What is in a picture shows what the page says, and isn't read.
    const records = all.filter(({ target }) => !(target.nodeType === Node.ELEMENT_NODE ? target : target.parentElement)?.closest('[data-picture]'));
    if (!records.length) return;
    const blocks = new Set();
    for (const { target } of records) {
      const element = target.nodeType === Node.ELEMENT_NODE ? target : target.parentElement;
      const block = element?.closest('[data-block]');
      if (block && this.root.contains(block) && this.blockOf(block.dataset.block) === block) blocks.add(block);
      else if (!element?.closest('[data-raw]')) {
        this.recover();
        return;
      }
    }
    const { lines } = this.page;
    let page = this.page;
    let kind = 'typing';
    for (const block of blocks) {
      const index = lines.findIndex(({ id }) => id === block.dataset.block);
      // Someone else took it away meanwhile.
      if (index < 0) continue;
      const line = page.lines[index];
      const text = clean(textIn(block));
      if (text === line.text) continue;
      const caret = this.read()?.focus;
      const near = caret?.id === line.id ? caret.offset : text.length;
      const { from, to, added } = difference(line.text, text, near);
      if (!added) kind = 'deleting';
      // A new word is a new step.
      else if (/\s/.test(line.text[from - 1] ?? ' ') && /^\S/.test(added) && this.past.length) this.past.at(-1).kind = null;
      // What takes the place of something looks like it did.
      const { bold, italic, href } = this.look ?? lookAt(line, to > from ? from + 1 : from);
      page = { ...page, lines: page.lines.with(index, { ...line, ...splice(line, from, to, added ? [{ text: added, bold, italic, href }] : []) }) };
      if (added) this.look = null;
    }
    if (page !== this.page) {
      const selection = this.read() ?? this.selection;
      this.commit(this.apart(page, selection), selection, kind);
    }
    if (this.isComposing) this.looked();
    else this.refresh();
  }

  /** The page, with a space between what was typed right before somebody else's word and that word. Otherwise both would go on writing
   * in one word. While an input method is at work, nothing moves. */
  apart(page, selection) {
    const { beside } = this;
    const { id, offset } = selection.focus;
    if (!beside || this.isComposing || id !== beside.id || offset <= beside.offset) return page;
    const index = page.lines.findIndex((line) => line.id === id);
    const line = page.lines[index];
    this.beside = null;
    if (!line || !isCaret(selection)) return page;
    if (isGlued(line.text, offset)) return { ...page, lines: page.lines.with(index, { ...line, ...splice(line, offset, offset, [{ text: ' ' }]) }) };
    // A space or a quote, and the word is still to come.
    this.beside = selection.focus;
    return page;
  }

  refresh() {
    this.render();
    this.looked();
  }

  /** A browser changed more than the text of a line, though it was asked not to. Read all of it again. */
  recover() {
    const known = new Map(this.page.lines.map((line) => [line.id, line]));
    const here = getSelection();
    const lines = [];
    let selection = null;
    const place = (id, block) => {
      if (!here.focusNode || !block.contains(here.focusNode)) return;
      selection = at(id, block.nodeType === Node.TEXT_NODE ? here.focusOffset : textIn(block, here.focusNode, here.focusOffset).length);
    };
    const add = (block, like) => {
      const text = clean(block.nodeType === Node.TEXT_NODE ? block.data : textIn(block));
      const line = like && lines.every(({ id }) => id !== like.id) ? like : newLine({}, like ?? lines.at(-1));
      if (!like && !text.trim()) return;
      const { from, to, added } = difference(line.text, text, text.length);
      lines.push({ ...line, ...splice(line, from, to, added ? [{ text: added }] : []) });
      place(line.id, block);
    };
    const read = (node) => {
      if (node.nodeType === Node.TEXT_NODE) add(node);
      else if (node.dataset?.raw || node.dataset?.picture) known.has(idOf(node)) && lines.push(known.get(idOf(node)));
      else if (node.dataset?.block) add(node, known.get(node.dataset.block));
      else if (node.querySelector?.(LINES) || node === this.root) [...node.childNodes].forEach(read);
      else if (node.nodeType === Node.ELEMENT_NODE) add(node);
    };
    read(this.root);
    const page = tidy({ lines: lines.length ? lines : [newLine()], ordered: this.page.ordered });
    this.commit(page, selection ?? at(page.lines[0].id));
    // Nothing of what is there now is trusted.
    this.boxes = new Map();
    if (!this.isComposing) this.refresh();
  }

  // What the browser says.

  beforeinput(event) {
    const { inputType: type } = event;
    if (type === 'insertCompositionText' || (this.isComposing && type.startsWith('insert'))) return;
    this.sync();
    const own = (action, ...more) => {
      event.preventDefault();
      this.act(action, ...more);
    };
    const [range] = event.getTargetRanges?.() ?? [];
    const target = (range && this.read(range)) ?? this.selection;
    const isOneLine = target.anchor.id === target.focus.id && this.selection.anchor.id === this.selection.focus.id;
    if (type === 'insertParagraph') own(split);
    else if (type === 'insertLineBreak') own(insertText, [{ text: '\n', ...this.typedLook() }]);
    else if (/^insert(Text|ReplacementText|FromYank|Transpose)$/.test(type)) {
      // Typing in one line is the browser's.
      if (isOneLine) return;
      const text = clean(event.data ?? event.dataTransfer?.getData('text/plain') ?? '');
      own(insertText, text ? [{ text, ...this.typedLook() }] : []);
    } else if (/^delete(?!ByCut|ByDrag)/.test(type)) {
      const { focus } = this.selection;
      const line = this.page.lines.find(({ id }) => id === focus.id);
      if (!isCaret(this.selection)) own(remove);
      else if (!isText(line)) event.preventDefault();
      else if (/Backward$|^deleteEntireSoftLine/.test(type) && focus.offset === 0) own((page) => joinBefore(page, line.id));
      else if (/Forward$/.test(type) && focus.offset === line.text.length) own((page) => joinAfter(page, line.id));
    } else {
      event.preventDefault();
      if (type === 'historyUndo') this.undo();
      if (type === 'historyRedo') this.redo();
      if (type === 'formatBold') this.mark('bold');
      if (type === 'formatItalic') this.mark('italic');
    }
  }

  /** How the next typed text looks. */
  typedLook() {
    const [{ index, offset }] = inOrder(this.page, this.selection);
    const { bold, italic, href } = this.look ?? lookAt(this.page.lines[index], offset);
    return { bold, italic, href };
  }

  input() {
    this.absorb(this.observer.takeRecords());
  }

  /** The tools work on what was chosen last. */
  blur() {
    this.selection = this.read() ?? this.selection;
  }

  compositionstart() {
    this.sync();
    // What is written goes in one line, so there has to be only one.
    if (this.selection.anchor.id !== this.selection.focus.id) this.act(remove);
    this.isComposing = true;
  }

  compositionend() {
    this.isComposing = false;
    this.sync();
    this.commit(this.apart(this.page, this.selection), this.selection, 'typing');
    this.refresh();
    this.composed?.();
  }

  keydown(event) {
    // Not every browser says by itself that this is only a new line.
    if (event.key === 'Enter' && event.shiftKey && !event.isComposing) {
      event.preventDefault();
      this.sync();
      this.act(insertText, [{ text: '\n', ...this.typedLook() }]);
      return;
    }
    if (this.reach(event)) return;
    this.pressed?.(event);
  }

  /** The arrows go to a picture that is next to the cursor. Browsers go past it, or to a place where nobody can write. */
  reach(event) {
    const { key, altKey, ctrlKey, metaKey, shiftKey, isComposing } = event;
    const step = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[key];
    if (!step || altKey || ctrlKey || metaKey || shiftKey || isComposing) return false;
    this.sync();
    if (!isCaret(this.selection)) return false;
    const { lines } = this.page;
    const { id, offset } = this.selection.focus;
    const index = lines.findIndex((line) => line.id === id);
    const next = lines[index + step];
    if (next?.type !== 'picture' || !isText(lines[index])) return false;
    if (/Left|Right/.test(key)) {
      if (offset !== (step > 0 ? lines[index].text.length : 0)) return false;
    } else {
      const [line] = getSelection().getRangeAt(0).getClientRects();
      const { top, bottom } = this.blockOf(id).getBoundingClientRect();
      // Another line of the same text is closer.
      if (line && (step > 0 ? bottom - line.bottom : line.top - top) > line.height / 2) return false;
    }
    event.preventDefault();
    this.choose(next.id);
    return true;
  }

  /** Choose a picture, or put the cursor in a line. */
  choose(id, offset = 0) {
    this.selection = at(id, offset);
    this.go();
    this.scroll();
    this.looked();
  }

  /** From a picture to the line before or after it. At the edge of the page, there is a new one to write in. */
  leave(id, step) {
    const { lines } = this.page;
    const next = lines[lines.findIndex((line) => line.id === id) + step];
    if (next) {
      this.choose(next.id, step < 0 ? lengthOf(next) : 0);
      return;
    }
    this.selection = at(id, step < 0 ? 0 : 1);
    this.act(split);
    this.scroll();
  }

  /** Below the last picture there is room to write, but no line yet. */
  pointerdown(event) {
    const last = this.page.lines.at(-1);
    if (event.target !== this.root || last.type !== 'picture' || event.clientY < this.blockOf(last.id).getBoundingClientRect().bottom) return;
    event.preventDefault();
    this.root.focus({ preventScroll: true });
    this.leave(last.id, 1);
  }

  /** Take away a picture, with what is on its way to it. Gives the step. */
  removePicture(id) {
    return this.act((page) => removeLine(page, id));
  }

  copy(event) {
    this.sync();
    const selection = this.whole();
    if (isCaret(selection)) return;
    event.preventDefault();
    toTransfer(event.clipboardData, copyOf(this.page, selection), (id) => this.pictures.addressOf(id));
  }

  cut(event) {
    this.copy(event);
    this.selection = this.whole();
    if (!isCaret(this.selection)) this.act(remove);
  }

  /** What is selected, with all of a picture that is chosen. */
  whole() {
    const line = this.chosenPicture();
    return line ? { anchor: { id: line.id, offset: 0 }, focus: { id: line.id, offset: 1 } } : this.selection;
  }

  /** What somebody brings from somewhere else, as far as it can be here. */
  pieceOf(transfer) {
    const piece = fromTransfer(transfer);
    return this.isOnlyText ? { ...piece, lines: piece.lines.filter(isText) } : piece;
  }

  paste(event) {
    event.preventDefault();
    this.sync();
    const piece = this.pieceOf(event.clipboardData);
    // A program that copies text can add a picture of it, which nobody wants. A picture alone is a file.
    const files = [...event.clipboardData.files];
    if (files.length && !(piece.isRich && piece.lines.length)) {
      this.pictures.paste(files);
      return;
    }
    const text = event.clipboardData.getData('text/plain').trim();
    if (!isCaret(this.selection) && this.selection.anchor.id === this.selection.focus.id && /^(https?|mailto):/i.test(text) && isAddress(text)) {
      this.act(setLink, text);
      return;
    }
    this.act(insertPage, piece);
    this.pictures.leftOut(piece.left);
    this.scroll();
  }

  /** The line with the cursor, in view. */
  scroll() {
    this.blockOf(this.selection.focus.id)?.scrollIntoView({ block: 'nearest' });
  }

  dragstart(event) {
    this.sync();
    this.dragged = isCaret(this.selection) ? null : this.selection;
    if (this.dragged) toTransfer(event.dataTransfer, copyOf(this.page, this.dragged), (id) => this.pictures.addressOf(id));
  }

  dragend() {
    this.dragged = null;
  }

  drop(event) {
    // Files are taken wherever they land.
    if (event.dataTransfer.types.includes('Files')) return;
    event.preventDefault();
    const point = document.caretPositionFromPoint?.(event.clientX, event.clientY);
    const range = point ? null : document.caretRangeFromPoint?.(event.clientX, event.clientY);
    const to = point ? this.positionOf(point.offsetNode, point.offset) : range && this.positionOf(range.startContainer, range.startOffset);
    if (!to) return;
    const piece = this.pieceOf(event.dataTransfer);
    const { dragged } = this;
    this.dragged = null;
    this.root.focus();
    this.pictures.leftOut(piece.left);
    this.act((page) => {
      if (!dragged || event.ctrlKey || event.altKey) return insertPage(page, at(to.id, to.offset), piece);
      const target = afterRemoving(page, dragged, to);
      if (!target) return { page, selection: dragged };
      return insertPage(remove(page, dragged).page, at(target.id, target.offset), piece);
    });
  }
}

/** Where a position is after a selection is taken away. `null` when it's in it. */
function afterRemoving(page, selection, { id, offset }) {
  const [from, to] = inOrder(page, selection);
  const index = page.lines.findIndex((line) => line.id === id);
  const isBefore = index < from.index || (index === from.index && offset <= from.offset);
  if (isBefore || index > to.index) return { id, offset };
  if (index < to.index || offset < to.offset) return null;
  return { id: page.lines[from.index].id, offset: from.offset + offset - to.offset };
}

const samePoint = (one, other) => one.id === other.id && one.offset === other.offset;

/** Make `children` what is in `parent`, and move only what isn't there. */
function fill(parent, children) {
  children.forEach((child, index) => {
    if (parent.childNodes[index] !== child) parent.insertBefore(child, parent.childNodes[index] ?? null);
  });
  while (parent.childNodes.length > children.length) parent.lastChild.remove();
}

/** The text in a line on the screen, up to a place in it. */
function textIn(block, node, offset) {
  let text = '';
  let isDone = false;
  const read = (parent) => {
    for (const [index, child] of [...parent.childNodes].entries()) {
      if (parent === node && index >= offset) isDone = true;
      if (isDone) return;
      if (child.nodeType === Node.TEXT_NODE) {
        text += child === node ? child.data.slice(0, offset) : child.data;
      } else if (child.nodeName === 'BR') {
        // The last one only makes room for the cursor.
        if (block.contains(child) && !isLast(block, child)) text += '\n';
      } else read(child);
      if (child === node) isDone = true;
      if (isDone) return;
    }
    if (parent === node) isDone = true;
  };
  if (block === node && offset === 0) return '';
  read(block);
  return text;
}

function isLast(block, node) {
  while (node !== block) {
    if (node.nextSibling && (node.nextSibling.nodeName !== '#text' || node.nextSibling.data)) return false;
    node = node.parentNode;
  }
  return true;
}

/** What one change made of `before`: the part that is gone and the part that is new, at the cursor when it could be
 * in several places. */
function difference(before, after, caret) {
  const most = Math.min(before.length, after.length);
  let end = 0;
  const longest = Math.min(most, after.length - Math.min(caret, after.length));
  while (end < longest && before[before.length - 1 - end] === after[after.length - 1 - end]) end += 1;
  let from = 0;
  while (from < most - end && before[from] === after[from]) from += 1;
  while (end < most - from && before[before.length - 1 - end] === after[after.length - 1 - end]) end += 1;
  return { from, to: before.length - end, added: after.slice(from, after.length - end) };
}
