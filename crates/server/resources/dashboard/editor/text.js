// Text with marks: bold, italic and links on ranges of characters.
//
// Here, positions count as JavaScript does. The page format counts whole characters, so `toStored` and
// `fromStored` are the only two ways out and in. Changes are made on runs: pieces of text that look the same.

/** What can't be in a text: control characters, except line breaks and tabs. */
const CONTROL = /[\u0000-\u0008\u000b-\u001f\u007f-\u009f]/g;

/** `text` as the page format takes it. */
export function clean(text) {
  const kept = text.replace(/\r\n?|[\u2028\u2029]/g, '\n').replace(CONTROL, '');
  // Half a character, which some programs leave behind.
  return kept.toWellFormed ? kept.toWellFormed() : kept;
}

/** The pieces of a text, each with `text`, `bold`, `italic` and `href`. */
export function runsOf({ text, marks }) {
  if (!marks.length) return text ? [{ text }] : [];
  const edges = [...new Set([0, text.length, ...marks.flatMap(({ from, to }) => [from, to])])].sort((a, b) => a - b);
  return edges.slice(1).map((to, index) => {
    const from = edges[index];
    const run = { text: text.slice(from, to) };
    for (const mark of marks) {
      if (mark.from <= from && mark.to >= to) run[mark.type === 'link' ? 'href' : mark.type] = mark.href ?? true;
    }
    return run;
  });
}

/** The order of marks on the same text, as the page format has it. */
const KINDS = ['link', 'bold', 'italic'];

/** One text from pieces. Marks that touch and are equal become one. */
export function fromRuns(runs) {
  let text = '';
  const marks = [];
  const open = {};
  for (const run of runs) {
    if (!run.text) continue;
    const from = text.length;
    text += run.text;
    for (const [type, value] of [['link', run.href], ['bold', run.bold], ['italic', run.italic]]) {
      if (open[type] && open[type].value === value) {
        open[type].mark.to = text.length;
      } else if (value) {
        const mark = { type, from, to: text.length };
        if (type === 'link') mark.href = value;
        marks.push(mark);
        open[type] = { mark, value };
      } else {
        delete open[type];
      }
    }
  }
  return { text, marks: marks.sort((one, other) => one.from - other.from || one.to - other.to || KINDS.indexOf(one.type) - KINDS.indexOf(other.type)) };
}

/** The pieces between two positions. */
export function cut(runs, from, to = Infinity) {
  const found = [];
  let at = 0;
  for (const run of runs) {
    const text = run.text.slice(Math.max(from - at, 0), Math.max(to - at, 0));
    if (text) found.push({ ...run, text });
    at += run.text.length;
  }
  return found;
}

/** How text looks that is typed at a position: like the character before it. A link only goes on inside itself. */
export function lookAt(line, position) {
  const runs = runsOf(line);
  const [before] = cut(runs, position - 1, position);
  const [after] = cut(runs, position, position + 1);
  const { bold, italic } = (position ? before : after) ?? {};
  return { bold, italic, href: before?.href === after?.href ? before?.href : undefined };
}

/** A text where the characters between two positions are replaced by `runs`. */
export function splice(line, from, to, runs) {
  const all = runsOf(line);
  return fromRuns([...cut(all, 0, from), ...runs, ...cut(all, to)]);
}

const PAIR = /[\ud800-\udbff][\udc00-\udfff]/;

/** The marks as the page format counts, in whole characters. */
export function toStored({ text, marks }) {
  if (!marks.length || !PAIR.test(text)) return marks;
  const count = (position) => [...text.slice(0, position)].length;
  return marks.map((mark) => ({ ...mark, from: count(mark.from), to: count(mark.to) }));
}

/** And back. */
export function fromStored(text, marks = []) {
  if (!marks.length || !PAIR.test(text)) return marks;
  const starts = [0];
  for (const character of text) starts.push(starts.at(-1) + character.length);
  return marks.map((mark) => ({ ...mark, from: starts[mark.from], to: starts[mark.to] }));
}

/** Whether a link may go there. The same rules as `check_href` in the core, which has the last word. */
export function isAddress(href) {
  // Spaces, control characters and backslashes: browsers drop some of them and turn others into slashes.
  if (!href || new TextEncoder().encode(href).length > 2000 || /[\s\u0000-\u001f\u007f-\u009f\\]/.test(href)) return false;
  if (href.startsWith('//')) return false;
  if (/^[/#]/.test(href)) return true;
  const [, scheme, rest] = href.match(/^([^:]*):(.*)$/s) ?? [];
  if (/^https?$/i.test(scheme)) {
    const host = rest.startsWith('//') && rest.slice(2).split(/[/?#]/)[0];
    return Boolean(host) && !host.startsWith(':') && !host.includes('@');
  }
  return /^(mailto|tel)$/i.test(scheme) && Boolean(rest);
}

/** What someone typed as a link, as an address. `null` when it can't be one. */
export function toAddress(typed) {
  const text = typed.trim();
  if (isAddress(text)) return text;
  if (/^[^\s@/:]+@[^\s@/:]+\.[^\s@/:]+$/.test(text)) return `mailto:${text}`;
  if (/^[^\s@/:]+\.[^\s@/:]{2,}([/?#]\S*)?$/.test(text) && isAddress(`https://${text}`)) return `https://${text}`;
  return null;
}

// What two people wrote in the same text, put together: the same as `together.rs` in the core, which says how. The tests of both
// read `together.json`.

/** Above this many pairs of words, everything between the first and the last that differ counts as changed. */
const MAX_PAIRS = 4_000_000;
const IN_WORD = /[\p{Alphabetic}\p{N}\u0300-\u036f'’]/u;
const inWord = (letter) => letter !== undefined && IN_WORD.test(letter.text);
const says = (one, other) => one.length === other.length && one.every(({ text }, index) => text === other[index].text);
const sameLook = (one, other) => ['href', 'bold', 'italic'].every((name) => one[name] === other[name]);

/** A text in words: its letters, each with how it looks, and where each piece begins. What isn't in a word is a piece by itself. */
function piecesOf(line) {
  const letters = runsOf(line).flatMap(({ text, ...look }) => [...text].map((letter) => ({ ...look, text: letter })));
  const words = letters.map(inWord);
  const starts = [...letters.keys()].filter((at) => !at || !words[at] || !words[at - 1]);
  starts.push(letters.length);
  return { count: starts.length - 1, between: (from, to) => letters.slice(starts[from], starts[to]), isWord: (at) => words[starts[at]] };
}

/** What differs between two texts: the pieces `from` up to `to` of the first became `start` up to `end` of the second. */
function hunksOf(was, now) {
  const [one, other] = [was, now].map((side) => Array.from({ length: side.count }, (_, at) => side.between(at, at + 1).map(({ text }) => text).join('')));
  const most = Math.min(one.length, other.length);
  let first = 0;
  while (first < most && one[first] === other[first]) first += 1;
  let last = 0;
  while (last < most - first && one.at(-1 - last) === other.at(-1 - last)) last += 1;
  const [rows, columns] = [one.length - first - last, other.length - first - last];
  const found = [];
  const differs = (from, to, start, end) => {
    if (from === to && start === end) return;
    const before = found.at(-1);
    // Two changes with nothing but a space or a comma between them are one.
    if (before && Array.from({ length: from - before.to }, (_, at) => before.to + at).every((at) => !was.isWord(at))) Object.assign(before, { to, end });
    else found.push({ from, to, start, end });
  };
  if (!rows || !columns || rows * columns > MAX_PAIRS) {
    differs(first, first + rows, first, first + columns);
    return found;
  }
  // How many pieces both have from here to the end.
  const width = columns + 1;
  const common = new Uint32Array((rows + 1) * width);
  for (let i = rows - 1; i >= 0; i -= 1) {
    for (let j = columns - 1; j >= 0; j -= 1) {
      common[i * width + j] = one[first + i] === other[first + j] ? common[(i + 1) * width + j + 1] + 1 : Math.max(common[(i + 1) * width + j], common[i * width + j + 1]);
    }
  }
  let [i, j, from, start] = [0, 0, 0, 0];
  while (i < rows && j < columns) {
    if (one[first + i] === other[first + j]) {
      differs(first + from, first + i, first + start, first + j);
      i += 1;
      j += 1;
      [from, start] = [i, j];
    } else if (common[(i + 1) * width + j] >= common[i * width + j + 1]) i += 1;
    else j += 1;
  }
  differs(first + from, first + rows, first + start, first + columns);
  return found;
}

/** What two people wrote in the same place where nothing was before. */
function bothIn(mine, theirs) {
  // The same words, or the beginning of them, such as what another window of the same person had saved. When both began with a
  // space, one is enough.
  for (const [part, all] of [[mine, theirs], [theirs, mine]]) {
    const isCut = inWord(part.at(-1)) && inWord(all[part.length]);
    if (!isCut && says(part, all.slice(0, part.length))) return all;
  }
  // A comma belongs to the word before it.
  const isAfter = ([first]) => /^\p{White_Space}/u.test(first.text);
  const [one, other] = isAfter(mine) && !isAfter(theirs) ? [theirs, mine] : [mine, theirs];
  return [...one, ...(inWord(one.at(-1)) && inWord(other[0]) ? [{ text: ' ' }] : []), ...other];
}

/** Whether `now` is `was` with more after it. */
const goesOn = (was, now) => now.length >= was.length && says(was, now.slice(0, was.length));

/** The texts `mine` and `theirs`, which both were `base`, as one: each is `{ text, marks }`. Null when both changed the same words. */
export function together(base, mine, theirs) {
  const [was, here, there] = [base, mine, theirs].map(piecesOf);
  const [my, their] = [hunksOf(was, here), hunksOf(was, there)];
  // Somebody wrote another text in the place of all of it. What somebody else added belongs to the text that is gone.
  const isAnother = ([one, ...more], text) => {
    if (more.length || !was.count || one.from !== 0 || one.to !== was.count) return false;
    const now = text.between(one.start, one.end);
    return now.length > 0 && !goesOn(was.between(0, was.count), now);
  };
  // The same change twice is one change.
  const isSame = () => {
    const [one, other] = [here, there].map((text) => text.between(0, text.count));
    return says(one, other) && one.every((letter, index) => sameLook(letter, other[index]));
  };
  if (my.length && their.length && (isAnother(my, here) || isAnother(their, there)) && !isSame()) return null;
  const all = [];
  let [at, inMine, inTheirs] = [0, 0, 0];
  // Who wrote what stands last. The words of two people that meet would become one word.
  let wrote = null;
  for (;;) {
    const next = Math.min(my[0]?.from ?? was.count, their[0]?.from ?? was.count);
    const many = next - at;
    // What nobody wrote in. How it looks can have changed.
    const [one, other] = [here.between(inMine, inMine + many), there.between(inTheirs, inTheirs + many)];
    for (const [index, before] of was.between(at, next).entries()) {
      const look = { text: before.text };
      for (const name of ['href', 'bold', 'italic']) {
        const [is, now] = [one[index][name], other[index][name]];
        if (is !== before[name] && now !== before[name] && is !== now) return null;
        look[name] = is === before[name] ? now : is;
      }
      all.push(look);
      wrote = null;
    }
    [at, inMine, inTheirs] = [next, inMine + many, inTheirs + many];
    const [[mineNow], [theirsNow]] = [my, their];
    if (!mineNow && !theirsNow) break;
    if (mineNow && theirsNow) {
      const [is, now] = [here.between(mineNow.start, mineNow.end), there.between(theirsNow.start, theirsNow.end)];
      const isPlace = mineNow.from === mineNow.to;
      if (mineNow.from === theirsNow.from && mineNow.to === theirsNow.to && (isPlace || (says(is, now) && is.every((letter, index) => sameLook(letter, now[index]))))) {
        all.push(...(isPlace ? bothIn(is, now) : is));
        wrote = null;
        [at, inMine, inTheirs] = [mineNow.to, mineNow.end, theirsNow.end];
        my.shift();
        their.shift();
        continue;
      }
      if (mineNow.from < theirsNow.to && theirsNow.from < mineNow.to) return null;
      // Words that go on after some that somebody else has taken away meanwhile. A word that got longer is still there.
      const before = was.between(theirsNow.from, theirsNow.to);
      if (isPlace && before.length && mineNow.from === theirsNow.to && !goesOn(before, now)) return null;
    }
    // The one that is first. At the same place, that is the one that has only added something.
    const isMine = Boolean(mineNow) && (!theirsNow || mineNow.from < theirsNow.from || (mineNow.from === theirsNow.from && mineNow.to < theirsNow.to));
    const hunk = isMine ? my.shift() : their.shift();
    if (hunk.from !== at) return null;
    const size = hunk.to - hunk.from;
    // Somebody made it bold, and somebody else wrote something else there.
    const rest = isMine ? there.between(inTheirs, inTheirs + size) : here.between(inMine, inMine + size);
    if (!was.between(hunk.from, hunk.to).every((letter, index) => sameLook(letter, rest[index]))) return null;
    const made = (isMine ? here : there).between(hunk.start, hunk.end);
    if (wrote === !isMine && inWord(all.at(-1)) && inWord(made[0])) return null;
    all.push(...made);
    if (made.length) wrote = isMine;
    at = hunk.to;
    [inMine, inTheirs] = isMine ? [hunk.end, inTheirs + size] : [inMine + size, hunk.end];
  }
  return fromRuns(all);
}

/** Where a position in `before` is in `after`, when someone else has changed the text around it. */
export function carry(before, after, position) {
  if (before === after) return position;
  const most = Math.min(before.length, after.length);
  let start = 0;
  while (start < most && before[start] === after[start]) start += 1;
  if (position <= start) return position;
  let end = 0;
  while (end < most - start && before[before.length - 1 - end] === after[after.length - 1 - end]) end += 1;
  if (position >= before.length - end) return position + after.length - before.length;
  // Changed on both sides. The words just before it say where it is.
  for (const many of [24, 12, 6, 3]) {
    const words = before.slice(Math.max(0, position - many), position);
    const found = words.length === many ? after.indexOf(words, Math.max(0, start - many)) : -1;
    if (found >= 0) return found + many;
  }
  return start;
}

export const isInWord = (letter) => /[\p{L}\p{N}\p{M}]/u.test(letter ?? '');

/** Whether the word after a cursor that is `at` now was put there by somebody else, where the text ended before with a space or nothing.
 * What is typed there is another word than theirs. */
export function isBesideWord(before, after, position, at) {
  return position === before.length && !isInWord(before.at(-1)) && !isInWord(after[at - 1]) && isInWord(after[at]);
}

/** Whether a word that ends at `at` runs into the next one. */
export const isGlued = (text, at) => isInWord(text[at - 1]) && isInWord(text[at]);

/** The same for a cursor. At the end of a word that somebody else is still writing it stays at the end of the word, wherever in the
 * text that is, so that nobody's words come in the middle of it. The frame of the builder does the same, in `canvas/writing.js`. */
export function carryCursor(before, after, position) {
  const at = carry(before, after, position);
  if (!isInWord(before[position - 1]) || isInWord(before[position]) || !isInWord(after[at - 1])) return at;
  return at + after.slice(at).match(/^[\p{L}\p{N}\p{M}]*/u)[0].length;
}

/** What is chosen in a field, `from` one position `to` another: a cursor when they're the same. */
export const carryPart = (before, after, from, to) => [from, to].map((at) => (from === to ? carryCursor : carry)(before, after, at));
