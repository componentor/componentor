
// ---- Writing right on the page. The browser does what it always does with a text, and what stands there afterwards is read
// and sent. Only bold, italic, links and lines are made here.

let writing = null;
/** Each word is one step to undo, also when somebody writes fast. */
let steps = 0;
/** What was written is sent with a number, and what is shown says which of them it knows. */
const wrote = { element: null, sent: 0, heard: 0 };
/** What was made here, and isn't on the page as far as the one around it knows: whoever writes doesn't wait for that. Each id
 * has its type, and the number that it was sent with. */
const made = new Map();
const isMade = (id) => made.has(id) && made.get(id).number > wrote.heard;
/** And the other way: what was taken away here, and is still in what the page around this one shows. */
const unmade = new Map();
const isUnmade = (id) => unmade.has(id) && unmade.get(id).number > wrote.heard;
/** Whether more was written in an element than what is shown knows of. */
const isWaitingFor = (element) => wrote.element === element && wrote.heard < wrote.sent;

function takeAway(element) {
  unmade.set(idOf(element), { number: wrote.sent });
  element.remove();
}

/** A new element after `before`, to go on writing in at once. */
function makeAfter(before, type, runs) {
  const letters = 'abcdefghijklmnopqrstuvwxyz0123456789';
  const id = Array.from(crypto.getRandomValues(new Uint32Array(10)), (number) => letters[number % letters.length]).join('');
  const element = make(type === 'core/list-item' ? 'li' : 'p');
  element.dataset.block = id;
  wrote.sent += 1;
  made.set(id, { type, number: wrote.sent });
  state.types[id] = type;
  write(element, runs);
  before.after(element);
  return id;
}

/** Make an element one that somebody writes in. Gives where, or null when it has no text. */
function open(element) {
  let host = hostOf(element);
  if (!host) return null;
  const isWrapped = host === element && inside(element).length > 0;
  // In a list, the points inside a point aren't a part of its text.
  if (isWrapped) {
    host = make('span');
    host.dataset.words = '';
    const own = [...element.childNodes].filter((node) => !idOf(node));
    element.prepend(host);
    host.append(...own);
  }
  const { text, label, hint: words } = kindOf(element);
  /** `part` is what is chosen in the text while something new is shown, and `isHere` whether the keyboard is in it. */
  writing = { element, host, isWrapped, rich: text === 'rich', last: storedFrom(runsIn(host)), part: null, isHere: false };
  host.contentEditable = 'true';
  host.spellcheck = true;
  host.setAttribute('role', 'textbox');
  host.setAttribute('aria-label', label ?? '');
  host.setAttribute('aria-multiline', String(writing.rich));
  if (words && !host.textContent) host.dataset.hint = words;
  element.dataset.writing = '';
  return host;
}

/** Begin to write in an element, with the cursor at `point` in the window, or after `at` letters, or else at the end. */
function startWriting(element, { point, at } = {}) {
  if (writing?.element !== element) {
    stopWriting();
    if (!hostOf(element)) return;
    open(element);
    steps += 1;
    if (state.chosen !== idOf(element)) choose(idOf(element));
    tell('writing', { id: idOf(element) });
  }
  const { host } = writing;
  host.focus({ preventScroll: Boolean(point) });
  const spot = point && placeUnder(point);
  if (spot && host.contains(spot.startContainer)) select(spot);
  else choosePart(...Array(2).fill(at ?? lengthOf(runsIn(host))));
  draw();
}

const lengthOf = (runs) => runs.reduce((sum, { text }) => sum + text.length, 0);

// What is new from the page around this one, while somebody writes. Their place in the text stays, and so do their words.

/** What of an element isn't the text that somebody writes in. */
const OURS = ['contenteditable', 'spellcheck', 'role', 'aria-label', 'aria-multiline', 'data-writing', 'data-hint', 'data-empty', 'data-lifted'];
function restOf(element) {
  const bare = (one) => {
    const copy = one.cloneNode(false);
    for (const name of OURS) copy.removeAttribute(name);
    return copy.outerHTML;
  };
  const isPart = (child) => idOf(child) || (kindOf(element).text === 'plain' && child.nodeName !== 'SPAN');
  // The heading of a part of an accordion has the text in it, and an icon beside it.
  const words = wordsOf(element);
  const isAround = (child) => child !== words && child.contains(words) && words !== element;
  const inIt = [...element.children].filter(isPart).map((child) => bare(child) + [...child.querySelectorAll('*')].map(bare).join('') + (isAround(child) ? '' : child.textContent));
  return bare(element) + inIt.join('');
}

const textOf = (runs) => runs.map(({ text }) => text).join('');

/** The text that somebody writes in was `was` and is `now`: what was chosen in it is at the same words. A cursor at the end of a word
 * that somebody else is still writing stays at the end of it, so that nobody's words come in the middle of it. `editor/text.js` has
 * the same for everything that isn't in this frame. */
function stay(was, now) {
  const { part } = writing;
  if (!part) return;
  const isCaret = part[0] === part[1];
  let start = 0;
  while (start < Math.min(was.length, now.length) && was[start] === now[start]) start += 1;
  let end = 0;
  while (end < Math.min(was.length, now.length) - start && was.at(-1 - end) === now.at(-1 - end)) end += 1;
  const isIn = (text, at) => IN_WORD.test(text[at] ?? '');
  const carry = (before) => {
    let at = before <= start ? before : before >= was.length - end ? before + now.length - was.length : now.length - end;
    if (isCaret && isIn(was, before - 1) && !isIn(was, before) && isIn(now, at - 1)) while (isIn(now, at)) at += 1;
    return at;
  };
  const [from, to] = part.map(carry);
  const isAfterMine = part[0] === writing.beside || (part[0] === was.length && !isIn(was, was.length - 1));
  /** Where the word after the cursor is somebody else's, and came while the cursor stood there. */
  writing.beside = isCaret && isAfterMine && !isIn(now, from - 1) && isIn(now, from) ? from : null;
  writing.part = [from, to];
}

/** Another text in the same place, with the cursor at the same words. */
function rewrite(runs) {
  const { host } = writing;
  const was = textOf(runsIn(host));
  writing.part ??= [was.length, was.length];
  write(host, runs);
  if (host.lastChild?.nodeName === 'BR') host.append(document.createElement('br'));
  stay(was, textOf(runs));
  if (document.activeElement === host) choosePart(...writing.part);
  writing.last = storedFrom(runs);
  steps += 1;
  showStyle();
}

/** The element that somebody writes in is `now` for the page around this one. Gives what is on the page after that. */
function keepWriting(was, now) {
  const { host } = writing;
  const words = runsIn(hostOf(now));
  const isNew = !isWaitingFor(was) && !isSameText(host, hostOf(now));
  const isOther = restOf(was) !== restOf(now);
  if (!isNew && !isOther) return was;
  // Letters that are being put together, as in Japanese, are lost when anything around them moves.
  if (writing.isComposing) {
    state.isStale = true;
    return was;
  }
  if (!isOther) {
    rewrite(words);
    return was;
  }
  // It's another element for the browser, such as a smaller heading, or has something new in it.
  was.replaceWith(now);
  goOnIn(now, isNew ? words : runsIn(host));
  return now;
}

/** Go on writing in `now`, which is the same element for whoever writes, with the cursor at the same words. */
function goOnIn(now, runs = isWaitingFor(writing.element) ? runsIn(writing.host) : runsIn(hostOf(now))) {
  const { element, host, isHere, part, beside } = writing;
  const was = textOf(runsIn(host));
  writing = null;
  if (wrote.element === element) wrote.element = now;
  write(open(now), runs);
  Object.assign(writing, { last: storedFrom(runs), isHere, part, beside });
  stay(was, textOf(runs));
  if (isHere) writing.host.focus({ preventScroll: true });
  if (isHere && writing.part) choosePart(...writing.part);
  toolsFor = null;
}

/** The element is gone, and somebody writes in it. Their words go to the page around this one, which knows what to do. */
function stray(isMine) {
  const { element, host, part } = writing;
  const words = storedFrom(runsIn(host));
  const isHere = document.hasFocus();
  writing = null;
  tell('writing', { id: null });
  if (!isMine) tell('stray', { id: idOf(element), ...words, at: part?.[1] ?? null, isHere });
}

const select = (range) => {
  const selection = getSelection();
  selection.removeAllRanges();
  selection.addRange(range);
};

function placeUnder({ x, y }) {
  const spot = document.caretPositionFromPoint?.(x, y);
  if (!spot) return document.caretRangeFromPoint?.(x, y) ?? null;
  const range = document.createRange();
  range.setStart(spot.offsetNode, spot.offset);
  return range;
}

/** `isDone` when somebody said so, and wants to do something with the element itself next. */
function stopWriting(isDone = false) {
  if (!writing) return;
  const { element, host, isWrapped } = writing;
  written();
  writing = null;
  for (const name of ['contenteditable', 'spellcheck', 'role', 'aria-label', 'aria-multiline']) host.removeAttribute(name);
  delete element.dataset.writing;
  // What browsers leave behind goes, such as an empty line.
  write(host, runsIn(host));
  if (isWrapped) host.replaceWith(...host.childNodes);
  hint(element);
  getSelection().removeAllRanges();
  tell('writing', { id: null, isDone: isDone === true });
  askAgain();
  drawAgain();
}

/** What a browser or a program puts in a text by itself, and can't be in one. */
const isForeign = (host) => host.textContent.search(CONTROL) >= 0 || host.textContent.search(LINES) >= 0
  || Boolean(host.querySelector(':not(br, b, strong, i, em, a)')) || [...host.querySelectorAll('a')].some((link) => !isAddress(link.getAttribute('href') ?? ''));

const IN_WORD = /[\p{L}\p{N}\p{M}]/u;

/** What was typed right before somebody else's word gets a space after it. Otherwise both would go on writing in one word. */
function keepApart() {
  const { host, beside } = writing;
  const [at, end] = chosenPart() ?? [];
  if (typeof beside !== 'number' || !(at > beside) || at !== end) return;
  const runs = runsIn(host);
  const text = runs.map((run) => run.text).join('');
  writing.beside = null;
  if (IN_WORD.test(text[at - 1]) && IN_WORD.test(text[at] ?? '')) {
    write(host, [...cut(runs, 0, at), { text: ' ' }, ...cut(runs, at)]);
    choosePart(at, at);
    // A space or a quote, and the word is still to come.
  } else writing.beside = at;
}

/** Send what stands there now, when that is new. */
function written() {
  if (!writing.isComposing) keepApart();
  const { element, host, last } = writing;
  if (!writing.isComposing && isForeign(host)) {
    const part = chosenPart();
    write(host, runsIn(host));
    if (part) choosePart(...part);
  }
  const now = storedFrom(runsIn(host));
  if (!host.textContent && !host.querySelector('br + br')) host.replaceChildren();
  if (JSON.stringify(now) === JSON.stringify(last)) return;
  if (/\s$/.test(last.text) && !/\s$/.test(now.text)) steps += 1;
  writing.last = now;
  wrote.element = element;
  wrote.sent += 1;
  tell('wrote', { id: idOf(element), ...now, step: steps, number: wrote.sent });
  drawAgain();
}

/** What is chosen in the text, in characters. */
function chosenPart() {
  const selection = getSelection();
  if (!writing || !selection.rangeCount) return null;
  const { startContainer, startOffset, endContainer, endOffset } = selection.getRangeAt(0);
  if (!writing.host.contains(startContainer) || !writing.host.contains(endContainer)) return null;
  return [placeOf(writing.host, startContainer, startOffset), placeOf(writing.host, endContainer, endOffset)];
}

function choosePart(from, to) {
  const range = document.createRange();
  range.setStart(...pointAt(writing.host, from));
  range.setEnd(...pointAt(writing.host, to));
  select(range);
}

/** Replace a part of the text, and put the cursor after it, or choose it. */
function splice(from, to, runs, isChosen = false) {
  const all = runsIn(writing.host);
  write(writing.host, [...cut(all, 0, from), ...runs, ...cut(all, to)]);
  const end = from + runs.reduce((sum, { text }) => sum + text.length, 0);
  // A line that is empty at the end has no height without one more.
  if (writing.host.lastChild?.nodeName === 'BR') writing.host.append(document.createElement('br'));
  choosePart(isChosen ? from : end, end);
  written();
}

const styleHere = (runs, from, to) => {
  const part = cut(runs, from === to ? Math.max(0, from - 1) : from, to);
  const all = (name) => part.length > 0 && part.every((run) => run[name]);
  return { bold: all('bold'), italic: all('italic'), href: part.find(({ href }) => href)?.href };
};

/** Make what is chosen bold, italic or a link, or not any more. Without anything chosen, it's the word at the cursor. */
function format(name, href) {
  const part = chosenPart();
  if (!part || !writing.rich) return;
  let [from, to] = part;
  const runs = runsIn(writing.host);
  const text = runs.map((run) => run.text).join('');
  if (from === to) {
    while (from > 0 && /\S/.test(text[from - 1])) from -= 1;
    while (to < text.length && /\S/.test(text[to])) to += 1;
    if (from === to) return;
  }
  const now = styleHere(runs, from, to);
  if (name === 'link' && href === undefined) {
    // The address is asked for on the page around this one.
    writing.linking = [from, to];
    writing.before = part;
    tell('link', { href: now.href ?? '', words: text.slice(from, to) });
    return;
  }
  const change = name === 'link' ? { href: href || undefined } : { [name]: !now[name] };
  steps += 1;
  splice(from, to, cut(runs, from, to).map((run) => ({ ...run, ...change })), true);
  showStyle();
}

/** Which of the tools are on where the cursor is. */
function showStyle() {
  const part = chosenPart();
  if (!part) return;
  const { bold, italic, href } = styleHere(runsIn(writing.host), ...part);
  for (const [name, isOn] of [['bold', bold], ['italic', italic], ['link', Boolean(href)]]) {
    drawn.querySelector(`[data-look="${name}"]`)?.setAttribute('aria-pressed', String(isOn));
  }
}

/** A key while somebody writes. Whether it was for the text. */
function pressedInText(event) {
  const { key, shiftKey } = event;
  const mod = event.metaKey || event.ctrlKey;
  if (event.isComposing) return true;
  if (key === 'Escape') stopWriting(true);
  else if (key === 'Enter' && !mod) {
    if (shiftKey && writing.rich) splice(...chosenPart(), [{ text: '\n' }]);
    else newLine();
  } else if ((key === 'Backspace' && isAtStart()) || (key === 'Delete' && isAtEnd())) {
    joinWith(key === 'Backspace');
  } else if (mod && !event.altKey && { b: 'bold', i: 'italic', k: 'link' }[key.toLowerCase()]) format({ b: 'bold', i: 'italic', k: 'link' }[key.toLowerCase()]);
  else if (mod && ['z', 'y', 's', '/', ']', '['].includes(key.toLowerCase())) return false;
  else return true;
  event.preventDefault();
  return true;
}

const isAt = (place) => chosenPart()?.every((at) => at === place()) ?? false;
const isAtStart = () => isAt(() => 0);
const isAtEnd = () => isAt(() => lengthOf(runsIn(writing.host)));

/** What is new after `element`, each with its type and pieces, in the innermost place that takes it. Somebody writes in the last
 * one after that. `first` is what is left in the element itself, or null when that is gone. */
function goOn(element, { first, news, gone = [], at = 0, words }) {
  const { host } = writing;
  steps += 1;
  if (first) {
    write(host, first);
    // It goes along with what is new, as one step.
    writing.last = storedFrom(first);
  }
  stopWriting();
  let before = first ? element : gone[0];
  while (holderOf(before) !== page && !takes(holderOf(before), news[0].type)) before = holderOf(before);
  const after = idOf(before);
  const blocks = news.map(({ type, runs }) => {
    const id = makeAfter(before, type, runs);
    before = find(id);
    return { id, type, ...storedFrom(runs) };
  });
  tell('split', { from: first && { id: idOf(element), ...storedFrom(first) }, after, blocks, gone: gone.map(idOf), words, number: wrote.sent });
  for (const one of gone) takeAway(one);
  startWriting(before, { at });
}

/** Enter: what is after the cursor becomes an element of its own, as in any text, and an empty point ends its list. A text of
 * one line is done. */
function newLine() {
  const { element, host, rich } = writing;
  if (!rich) {
    stopWriting(true);
    return;
  }
  const [from, to] = chosenPart() ?? [0, 0];
  const runs = runsIn(host);
  const isPoint = typeOf(element) === 'core/list-item';
  if (isPoint && !runs.length && !inside(element).length) {
    const list = holderOf(element);
    const isOnly = inside(list).length === 1;
    // The point itself goes, and the text comes after its list.
    if (isOnly) goOn(element, { first: null, news: [{ type: 'core/paragraph', runs: [] }], gone: [list] });
    else endList(element, list);
    return;
  }
  goOn(element, { first: cut(runs, 0, from), news: [{ type: isPoint ? 'core/list-item' : 'core/paragraph', runs: cut(runs, to) }] });
}

function endList(element, list) {
  stopWriting();
  let before = list;
  while (holderOf(before) !== page && !takes(holderOf(before), 'core/paragraph')) before = holderOf(before);
  const id = makeAfter(before, 'core/paragraph', []);
  tell('split', { from: null, after: idOf(before), blocks: [{ id, type: 'core/paragraph', text: '', marks: [] }], gone: [idOf(element)], number: wrote.sent });
  takeAway(element);
  startWriting(find(id));
}

/** Backspace at the start of a text joins it with the one before, and Delete at the end with the next one. One without words is
 * taken away. What isn't a text stays where it is. */
function joinWith(isBefore) {
  const { element, host } = writing;
  const all = inside(holderOf(element));
  const other = all[all.indexOf(element) + (isBefore ? -1 : 1)];
  const isText = other && kindOf(other).text === 'rich' && writing.rich;
  if (!isText) {
    if (runsIn(host).length || !isBefore) return;
    stopWriting();
    tell('do', { what: 'remove', id: idOf(element) });
    return;
  }
  const [first, second] = isBefore ? [other, element] : [element, other];
  const [one, two] = [first, second].map((each) => runsIn(each === element ? host : hostOf(each)));
  const [keep, gone] = one.length ? [first, second] : [second, first];
  // Elements inside a point would lose what they belong to.
  if (inside(gone).length || (one.length && two.length && inside(first).length)) return;
  steps += 1;
  writing.last = storedFrom(runsIn(host));
  if (keep !== element) stopWriting();
  const both = [...one, ...two];
  if (keep === element) {
    write(host, both);
    writing.last = storedFrom(both);
  } else write(hostOf(keep), both);
  wrote.element = keep;
  wrote.sent += 1;
  tell('joined', { keep: { id: idOf(keep), ...storedFrom(both) }, gone: idOf(gone), number: wrote.sent });
  takeAway(gone);
  startWriting(keep, { at: lengthOf(one) });
  drawAgain();
}

/** The paragraphs in what was copied. Some programs put an empty line between two, and others only say so in the HTML. */
function paragraphsIn(data) {
  const text = clean(data.getData('text/plain'));
  const inner = text.replace(/^\s*\n|\n\s*$/g, '');
  if (/\n[^\S\n]*\n/.test(inner)) return inner.split(/\n[^\S\n]*(?:\n[^\S\n]*)+/);
  const template = document.createElement('template');
  template.innerHTML = data.getData('text/html');
  const many = template.content.querySelectorAll('p, li, h1, h2, h3, h4, h5, h6').length;
  return many > 1 && inner.includes('\n') ? inner.split('\n').filter((line) => line.trim()) : [text];
}

/** What more than words there can be in what was copied. */
const FORMED = 'h1, h2, h3, h4, h5, h6, ul, ol, blockquote, table, b, strong, i, em, a[href], img, figure, [style*="font-weight"], [style*="font-style"], [style*="mso-list"]';
function isFormed(html) {
  const template = document.createElement('template');
  template.innerHTML = html;
  return Boolean(template.content.querySelector(FORMED));
}

/** Words are put in the text here. Everything else is made into elements by the page around this one, and until that is done nobody
 * writes in the text: then what is put there is put in what stands there. */
function paste(data) {
  const { element, host, rich } = writing;
  const [html, words] = [data.getData('text/html'), data.getData('text/plain')];
  const files = picturesIn(data);
  if (files.length && !words) {
    const at = { after: idOf(element) };
    stopWriting();
    tell('files', { files, at });
    return;
  }
  if (rich && isFormed(html)) {
    const [from, to] = chosenPart();
    stopWriting();
    tell('pasted', { id: idOf(element), from, to, html, text: words });
    return;
  }
  const all = paragraphsIn(data);
  const [from, to] = chosenPart();
  const look = styleOfRun(from);
  steps += 1;
  if (!rich) splice(from, to, [{ ...look, text: all.join(' ').replaceAll('\n', ' ') }]);
  else if (all.length === 1) splice(from, to, [{ ...look, text: all[0] }]);
  else {
    const runs = runsIn(host);
    const type = typeOf(element) === 'core/list-item' ? 'core/list-item' : 'core/paragraph';
    const [begin, ...more] = all;
    const news = more.map((text, index) => ({ type, runs: [{ text }, ...(index === more.length - 1 ? cut(runs, to) : [])] }));
    goOn(element, { first: [...cut(runs, 0, from), { ...look, text: begin }], news, at: more.at(-1).length, words: all.join('\n\n') });
  }
}

page.addEventListener('beforeinput', (event) => {
  if (!writing) return;
  // Other ways to the same: from a menu, or from the keyboard of a phone.
  const { inputType: type } = event;
  const known = { formatBold: 'bold', formatItalic: 'italic' }[type];
  if (type === 'insertParagraph') newLine();
  else if (type === 'deleteContentBackward' && isAtStart()) joinWith(true);
  else if (type === 'insertLineBreak' && writing.rich) splice(...chosenPart(), [{ text: '\n' }]);
  else if (known) format(known);
  else if (type === 'historyUndo' || type === 'historyRedo') tell('key', { key: 'z', mod: true, shiftKey: type === 'historyRedo' });
  else if (!type.startsWith('format')) return;
  event.preventDefault();
});
page.addEventListener('input', () => writing && written());
page.addEventListener('paste', (event) => {
  if (!writing) return;
  event.preventDefault();
  paste(event.clipboardData);
});
page.addEventListener('compositionstart', () => { if (writing) writing.isComposing = true; });
page.addEventListener('compositionend', () => {
  if (!writing) return;
  writing.isComposing = false;
  written();
  askAgain();
});
const styleOfRun = (at) => {
  const { bold, italic } = cut(runsIn(writing.host), at - 1, at)[0] ?? {};
  return { bold, italic };
};
document.addEventListener('selectionchange', () => {
  if (!writing) return;
  // Somebody went elsewhere in the text. What was typed is heard of later, and an input method isn't done yet.
  if (typeof writing.beside === 'number' && !writing.isComposing && chosenPart()?.some((at) => at !== writing.beside) && storedFrom(runsIn(writing.host)).text === writing.last.text) writing.beside = null;
  showStyle();
});
