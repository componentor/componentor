// As it was released in 0.2.2. The test "whatever 0.2.2 kept is read as it was" lets it keep pages. Never change it.
// What someone does to a page while writing. Each action takes a page and a selection, and gives new ones. A
// selection is `{ anchor, focus }`, and both are `{ id, offset }`: a line, and a position in its text.
import { DEEPEST, isEmpty, isText, lengthOf, newId, newLine, sameList, tidy, withRuns } from './page.js';
import { cut, runsOf, splice } from './text.js';

export const at = (id, offset = 0) => ({ anchor: { id, offset }, focus: { id, offset } });
export const isCaret = ({ anchor, focus }) => anchor.id === focus.id && anchor.offset === focus.offset;

/** The selection from its first position to its last, with the number of each line. */
export function inOrder({ lines }, { anchor, focus }) {
  const place = ({ id, offset }) => {
    const index = Math.max(lines.findIndex((line) => line.id === id), 0);
    return { index, offset: Math.min(offset, lengthOf(lines[index])) };
  };
  const [one, other] = [place(anchor), place(focus)];
  return one.index < other.index || (one.index === other.index && one.offset <= other.offset) ? [one, other] : [other, one];
}

/** The lines in the selection. One that is only touched at its start isn't in it. */
export function chosen(page, selection) {
  const [from, to] = inOrder(page, selection);
  const last = to.index > from.index && to.offset === 0 ? to.index - 1 : to.index;
  return page.lines.slice(from.index, last + 1);
}

const done = (page, lines, selection, ordered = {}) => ({ page: tidy({ lines, ordered: { ...page.ordered, ...ordered } }), selection });
const change = (page, selection, update) => {
  const ids = new Set(chosen(page, selection).filter(isText).map(({ id }) => id));
  return page.lines.map((line) => (ids.has(line.id) ? update(line) : line));
};

/** A page always has a line to write in, or something else in it. */
const atLeastOne = (lines) => (lines.length ? lines : [newLine()]);

/** Take away one thing, and go to the end of what is before it, or to the start of what is after it. */
export function removeLine(page, id) {
  const index = page.lines.findIndex((line) => line.id === id);
  const lines = atLeastOne(page.lines.toSpliced(index, 1));
  const before = lines[index - 1];
  return done(page, lines, before ? at(before.id, lengthOf(before)) : at(lines[0].id));
}

/** Take away what is selected. What this editor doesn't know stays where it is. */
export function remove(page, selection) {
  const [from, to] = inOrder(page, selection);
  const [first, last] = [page.lines[from.index], page.lines[to.index]];
  if (from.index === to.index) {
    if (from.offset === to.offset || first.type === 'raw') return { page, selection: at(first.id, from.offset) };
    if (first.type === 'picture') return removeLine(page, first.id);
    const line = { ...first, ...splice(first, from.offset, to.offset, []) };
    return done(page, page.lines.with(from.index, line), at(first.id, from.offset));
  }
  // A picture at an edge stays when the selection only touches it.
  const isTouched = (line) => (line === first && from.offset === 1) || (line === last && to.offset === 0);
  const between = page.lines.slice(from.index, to.index + 1).filter((line) => line.type === 'raw' || (line.type === 'picture' && isTouched(line)));
  if (first.type === 'raw' && last.type === 'raw') return { page, selection: at(first.id) };
  const start = isText(first) ? cut(runsOf(first), 0, from.offset) : [];
  const end = isText(last) ? cut(runsOf(last), to.offset) : [];
  const line = withRuns(isText(first) ? first : isText(last) ? last : newLine(), [...start, ...end]);
  const lines = isText(first) ? [line, ...between] : [...between, line];
  return done(page, [...page.lines.slice(0, from.index), ...lines, ...page.lines.slice(to.index + 1)], at(line.id, isText(first) ? from.offset : 0));
}

/** Put text in the place of what is selected. */
export function insertText(page, selection, runs) {
  const { page: rest, selection: caret } = remove(page, selection);
  const index = rest.lines.findIndex(({ id }) => id === caret.focus.id);
  const line = rest.lines[index];
  if (!isText(line)) return { page: rest, selection: caret };
  const { offset } = caret.focus;
  const length = runs.reduce((sum, { text }) => sum + text.length, 0);
  return { page: { ...rest, lines: rest.lines.with(index, { ...line, ...splice(line, offset, offset, runs) }) }, selection: at(line.id, offset + length) };
}

/** Enter: a new line below. In an empty item or quote, it's the way out. */
export function split(page, selection) {
  const { page: rest, selection: caret } = remove(page, selection);
  const index = rest.lines.findIndex(({ id }) => id === caret.focus.id);
  const line = rest.lines[index];
  if (isEmpty(line) && (line.lists.length || line.quote)) return outdent(rest, caret);
  if (!isText(line)) {
    const below = newLine({}, line);
    return done(rest, rest.lines.toSpliced(index + (line.type === 'picture' && caret.focus.offset === 0 ? 0 : 1), 0, below), at(below.id));
  }
  const { offset } = caret.focus;
  const runs = runsOf(line);
  // At the start, the line that has the text keeps its ID, and an empty one comes above it.
  if (offset === 0 && line.text) {
    const above = newLine({}, line);
    return done(rest, rest.lines.toSpliced(index, 0, above), at(line.id));
  }
  const below = withRuns(newLine({}, line), cut(runs, offset));
  if (line.type === 'heading' && below.text) Object.assign(below, { type: 'heading', level: line.level });
  return done(rest, rest.lines.toSpliced(index, 1, withRuns(line, cut(runs, 0, offset)), below), at(below.id));
}

/** Backspace at the start of a line: it becomes ordinary text first, and then a part of the line before. */
export function joinBefore(page, id) {
  const index = page.lines.findIndex((line) => line.id === id);
  const line = page.lines[index];
  if (line.lists.length || line.quote || line.type === 'heading') return outdent(page, at(id));
  return index ? join(page, index - 1) : { page, selection: at(id) };
}

/** Delete at the end of a line. */
export function joinAfter(page, id) {
  const index = page.lines.findIndex((line) => line.id === id);
  return index + 1 < page.lines.length ? join(page, index) : { page, selection: at(id, page.lines[index].text.length) };
}

function join(page, index) {
  const [one, other] = page.lines.slice(index, index + 2);
  if (!isText(one) || !isText(other)) {
    // Next to something that isn't text, only an empty line can go. A picture is chosen, and goes with the next press.
    const [empty, stays] = isText(one) ? [one, other] : [other, one];
    if (stays.type === 'picture' && !isEmpty(empty)) return { page, selection: at(stays.id) };
    if (!isEmpty(empty)) return { page, selection: at(empty.id, isText(one) ? empty.text.length : 0) };
    return done(page, page.lines.filter((line) => line !== empty), at(stays.id));
  }
  // An empty line leaves nothing behind, so the one with text stays as it is.
  if (isEmpty(one)) return done(page, page.lines.toSpliced(index, 1), at(other.id));
  return done(page, page.lines.toSpliced(index, 2, withRuns(one, [...runsOf(one), ...runsOf(other)])), at(one.id, one.text.length));
}

/** Text or a heading. Either comes out of a list, and a heading out of a quote too. */
export function setStyle(page, selection, level) {
  const update = (line) => ({ ...line, type: level ? 'heading' : 'paragraph', level: level || undefined, lists: [], quote: level ? null : line.quote });
  return done(page, change(page, selection, update), selection);
}

/** A list of the chosen lines, or ordinary text again when they are one already. */
export function toggleList(page, selection, ordered) {
  const lines = chosen(page, selection).filter(isText);
  if (!lines.length) return { page, selection };
  if (lines.every(({ lists }) => lists.length)) {
    // The other kind of list, or no list.
    const inside = new Set(lines.map(({ lists }) => lists.at(-1)));
    if ([...inside].some((id) => Boolean(page.ordered[id]) !== ordered)) {
      return done(page, page.lines, selection, Object.fromEntries([...inside].map((id) => [id, ordered])));
    }
    return done(page, change(page, selection, (line) => ({ ...line, type: 'paragraph', lists: [] })), selection);
  }
  // Next to a list of the same kind, it goes on.
  const first = page.lines.indexOf(lines[0]);
  const last = page.lines.indexOf(lines.at(-1));
  const beside = [page.lines[first - 1], page.lines[last + 1]]
    .find((line) => line?.lists.length && line.quote === lines[0].quote && Boolean(page.ordered[line.lists[0]]) === ordered);
  const id = beside?.lists[0] ?? newId();
  const update = (line) => (line.lists.length ? line : { ...line, type: 'item', level: undefined, quote: lines[0].quote, lists: [id] });
  return done(page, change(page, selection, update), selection, { [id]: ordered });
}

export function toggleQuote(page, selection) {
  const lines = chosen(page, selection).filter(isText);
  if (!lines.length) return { page, selection };
  if (lines.every(({ quote }) => quote)) return done(page, change(page, selection, (line) => ({ ...line, quote: null })), selection);
  const first = page.lines.indexOf(lines[0]);
  const last = page.lines.indexOf(lines.at(-1));
  const id = page.lines[first - 1]?.quote ?? page.lines[last + 1]?.quote ?? newId();
  const update = (line) => (line.type === 'heading' ? { ...line, type: 'paragraph', level: undefined, quote: id } : { ...line, quote: id });
  return done(page, change(page, selection, update), selection);
}

/** One level further in, under the item before. */
export function indent(page, selection) {
  const ids = new Set(chosen(page, selection).map(({ id }) => id));
  const lines = [];
  const ordered = {};
  for (const line of page.lines) {
    const before = lines.at(-1);
    const level = line.lists.length;
    const fits = ids.has(line.id) && level && level < DEEPEST && before?.quote === line.quote && before.lists.length >= level
      && sameList(before.lists.slice(0, level), line.lists);
    if (!fits) {
      lines.push(line);
      continue;
    }
    const under = before.lists[level] ?? newId();
    if (!(under in page.ordered)) ordered[under] = ordered[under] ?? page.ordered[line.lists.at(-1)];
    lines.push({ ...line, lists: [...line.lists, under] });
  }
  return done(page, lines, selection, ordered);
}

/** One level out: of the list inside a list, of the list, and then of the quote. A heading becomes text. */
export function outdent(page, selection) {
  const update = (line) => {
    if (line.lists.length > 1) return { ...line, lists: line.lists.slice(0, -1) };
    if (line.lists.length) return { ...line, type: 'paragraph', lists: [] };
    if (line.type === 'heading') return { ...line, type: 'paragraph', level: undefined };
    return { ...line, quote: null };
  };
  return done(page, change(page, selection, update), selection);
}

export const canIndent = (page, selection) => indent(page, selection).page.lines.some((line, index) => line.lists.length > page.lines[index].lists.length);

/** Past the thing before or after it, in the same place. An item takes along what is under it. */
export function move(page, selection, down) {
  const { lines } = page;
  const own = chosen(page, selection);
  const first = lines.indexOf(own[0]);
  const { quote, lists } = own.reduce((least, line) => (line.lists.length < least.lists.length ? line : least));
  const level = lists.length;
  const isHere = (line) => line && line.quote === quote && line.lists.length >= level && sameList(line.lists.slice(0, level), lists);
  const isUnder = (line) => isHere(line) && level > 0 && line.lists.length > level;
  let end = lines.indexOf(own.at(-1)) + 1;
  while (isUnder(lines[end])) end += 1;
  // Whole things only: a list or a quote that isn't this one is passed as one.
  const outer = (line) => (quote === null && line.quote) || (level === 0 && line.lists[0]) || null;
  const passable = (line) => line && (level ? isHere(line) : quote === null || line.quote === quote);
  let to;
  if (down) {
    if (!passable(lines[end])) return { page, selection };
    to = end + 1;
    while (lines[to] && (isUnder(lines[to]) || (outer(lines[to]) && outer(lines[to]) === outer(lines[end])))) to += 1;
    return done(page, [...lines.slice(0, first), ...lines.slice(end, to), ...lines.slice(first, end), ...lines.slice(to)], selection);
  }
  if (!passable(lines[first - 1])) return { page, selection };
  to = first - 1;
  while (isUnder(lines[to]) || (lines[to - 1] && outer(lines[to]) && outer(lines[to]) === outer(lines[to - 1]))) to -= 1;
  return done(page, [...lines.slice(0, to), ...lines.slice(first, end), ...lines.slice(to, first), ...lines.slice(end)], selection);
}

/** The runs in the selection, and a way to change them. */
const mapRuns = (page, selection, update) => {
  const [from, to] = inOrder(page, selection);
  return page.lines.map((line, index) => {
    if (index < from.index || index > to.index || !isText(line)) return line;
    const [start, end] = [index === from.index ? from.offset : 0, index === to.index ? to.offset : line.text.length];
    const runs = runsOf(line);
    return withRuns(line, [...cut(runs, 0, start), ...cut(runs, start, end).map(update), ...cut(runs, end)]);
  });
};

export function selectedRuns(page, selection) {
  const found = [];
  mapRuns(page, selection, (run) => {
    found.push(run);
    return run;
  });
  return found;
}

/** Bold or italics on everything selected, or off when all of it has it. */
export function toggleMark(page, selection, type) {
  const on = !selectedRuns(page, selection).every((run) => run[type]);
  return { page: { ...page, lines: mapRuns(page, selection, (run) => ({ ...run, [type]: on || undefined })) }, selection };
}

/** The link around a position, as a selection of all of it. */
export function linkAround(page, { focus }) {
  const line = page.lines.find(({ id }) => id === focus.id);
  const link = line?.marks.find((mark) => mark.type === 'link' && mark.from <= focus.offset && mark.to >= focus.offset);
  return link && { href: link.href, selection: { anchor: { id: line.id, offset: link.from }, focus: { id: line.id, offset: link.to } } };
}

export function setLink(page, selection, href) {
  return { page: { ...page, lines: mapRuns(page, selection, (run) => ({ ...run, href: href || undefined })) }, selection };
}

/** Put a piece of a page in the place of what is selected. `piece.moved` has the IDs that were cut out here. */
export function insertPage(page, selection, piece) {
  const { page: rest, selection: caret } = remove(page, selection);
  const used = new Set(rest.lines.map(({ id }) => id));
  const own = (line) => (used.has(line.id) ? { ...line, id: newId() } : line);
  const added = piece.lines.filter(({ type }) => type !== 'raw').map(own);
  if (!added.length) return { page: rest, selection: caret };
  const index = rest.lines.findIndex(({ id }) => id === caret.focus.id);
  const line = rest.lines[index];
  const { offset } = caret.focus;
  const [first] = added;
  const isMoved = piece.moved?.has(first.id) && isEmpty(line);
  if (added.length === 1 && first.type === 'paragraph' && !first.quote && isText(line) && !isMoved) return insertText(rest, caret, runsOf(first));

  // In a list or a quote, what comes in goes on in it.
  const placed = added.map((next) => {
    if (!isText(next)) return next;
    if (line.lists.length && next.type !== 'heading') return { ...next, type: 'item', quote: line.quote, lists: [...line.lists, ...next.lists.slice(1).filter((id) => !line.lists.includes(id))].slice(0, DEEPEST) };
    return line.quote && next.type !== 'heading' ? { ...next, quote: line.quote } : next;
  });
  if (!isText(line)) {
    const last = placed.at(-1);
    return done(rest, rest.lines.toSpliced(index + 1, 0, ...placed), at(last.id, last.text.length), piece.ordered);
  }
  const runs = runsOf(line);
  const [before, after] = [cut(runs, 0, offset), cut(runs, offset)];
  // The line that was here keeps its ID, also when the new text begins in it. A picture is never a part of it.
  if (!isText(first)) {
    if (before.length) placed.unshift(withRuns(line, before));
  } else if (!before.length) placed[0] = { ...placed[0], id: isMoved ? first.id : line.id };
  else if (first.type === 'paragraph') placed[0] = withRuns(line, [...before, ...runsOf(first)]);
  else placed.unshift(withRuns(line, before));
  if (after.length && !isText(placed.at(-1))) placed.push({ ...line, ...((before.length || isText(first)) && { id: newId() }), text: '', marks: [] });
  const last = placed.at(-1);
  const end = last.text.length;
  if (after.length) placed[placed.length - 1] = withRuns(last, [...runsOf(last), ...after]);
  return done(rest, rest.lines.toSpliced(index, 1, ...placed), at(last.id, end), piece.ordered);
}

/** Put pictures below the line with the cursor. A list or a quote stays whole, so they go below all of it. */
export function addPictures(page, selection, pictures) {
  const { lines } = page;
  let index = lines.findIndex(({ id }) => id === selection.focus.id);
  const line = lines[index];
  const outer = (one) => one?.quote ?? one?.lists[0];
  while (outer(line) && outer(lines[index + 1]) === outer(line)) index += 1;
  // An empty line was only there for something to come.
  const isFree = isEmpty(line) && !outer(line);
  return done(page, lines.toSpliced(index + (isFree ? 0 : 1), isFree ? 1 : 0, ...pictures), at(pictures.at(-1).id));
}

/** Put pictures before a line, or last. The same for one that is on the page already, which moves there. */
export function placePictures(page, selection, pictures, before) {
  const moved = new Set(pictures.map(({ id }) => id));
  const lines = page.lines.filter(({ id }) => !moved.has(id));
  const index = before === null ? lines.length : lines.findIndex(({ id }) => id === before);
  return done(page, lines.toSpliced(index, 0, ...pictures), at(pictures.at(-1).id));
}

/** Other things to say about a picture. */
export function describe(page, selection, id, settings) {
  const lines = page.lines.map((line) => (line.id === id ? { ...line, settings: { ...line.settings, ...settings } } : line));
  return { page: { ...page, lines }, selection };
}

/** What is selected, as a page of its own, to copy. */
export function copyOf(page, selection) {
  const [from, to] = inOrder(page, selection);
  const lines = [];
  for (let index = from.index; index <= to.index; index += 1) {
    const line = page.lines[index];
    const [start, end] = [index === from.index ? from.offset : 0, index === to.index ? to.offset : lengthOf(line)];
    if (!isText(line)) {
      if (line.type === 'raw' || start < end) lines.push(line);
      continue;
    }
    const part = withRuns(line, cut(runsOf(line), start, end));
    // A part of a line is only its text.
    const isPart = from.index === to.index && part.text !== line.text;
    lines.push(isPart ? { ...part, type: 'paragraph', level: undefined, lists: [], quote: null, id: newId() } : part);
  }
  return { lines, ordered: page.ordered };
}

