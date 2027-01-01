// The colors of the code. A text becomes lines, and each line is parts: a kind and the words.
import { cssParts } from './css-words.js';

const IN_TAG = /(\/?>)|("[^"]*"?|=\s*[^\s">/]+)|([^\s=>/"]+)|(\s+|[=/])/y;

/** The parts of a text, one after another. */
function* parts(text) {
  let at = 0;
  while (at < text.length) {
    const tag = /<\/?[a-z][^\s>/"=]*/iy;
    tag.lastIndex = at;
    const [begin] = tag.exec(text) ?? [];
    if (!begin) {
      const next = text.indexOf('<', at + 1);
      const end = next < 0 ? text.length : next;
      yield ['', text.slice(at, end)];
      at = end;
      continue;
    }
    const name = begin.replace(/^<\/?/, '');
    yield ['mark', begin.slice(0, begin.length - name.length)];
    yield ['name', name];
    at += begin.length;
    while (at < text.length) {
      IN_TAG.lastIndex = at;
      const found = IN_TAG.exec(text);
      if (!found) break;
      const [all, end, value, key] = found;
      yield [end ? 'mark' : value ? 'value' : key ? 'key' : '', all];
      at += all.length;
      if (end) break;
      if (text[at] === '<') break;
    }
    // What is between these two tags is CSS, up to where it ends.
    if (begin === '<css' && text[at - 1] === '>' && text[at - 2] !== '/') {
      const end = text.indexOf('</css', at);
      const css = text.slice(at, end < 0 ? text.length : end);
      yield* cssParts(css);
      at += css.length;
    }
  }
}

/** The lines of a text, each as its parts. */
export const linesOf = (text) => byLine(parts(text));

/** Parts of a text, by the line that they're on. */
export function byLine(all) {
  const lines = [[]];
  for (const [kind, words] of all) {
    words.split('\n').forEach((piece, index) => {
      if (index) lines.push([]);
      if (piece) lines.at(-1).push([kind, piece]);
    });
  }
  return lines;
}
