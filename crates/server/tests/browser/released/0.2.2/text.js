// As it was released in 0.2.2. The test "whatever 0.2.2 kept is read as it was" lets it keep pages. Never change it.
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
