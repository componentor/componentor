// CSS as it's shown and written in the fields for it: its colors, and what can come next. This never says whether CSS is right. The
// core reads it for that, with a real parser.

const AT_RULES = ['media', 'supports', 'container', 'keyframes', 'layer', 'property', 'scope', 'starting-style'];
/** Those that are made of others, which a browser doesn't list. */
const SHORT = ['animation', 'background', 'border', 'border-block', 'border-bottom', 'border-color', 'border-inline', 'border-left', 'border-radius', 'border-right', 'border-style', 'border-top', 'border-width', 'column-rule', 'columns', 'container', 'flex', 'flex-flow', 'font', 'gap', 'grid', 'grid-area', 'grid-column', 'grid-row', 'grid-template', 'inset', 'inset-block', 'inset-inline', 'list-style', 'margin', 'margin-block', 'margin-inline', 'mask', 'outline', 'overflow', 'padding', 'padding-block', 'padding-inline', 'place-content', 'place-items', 'place-self', 'text-decoration', 'transition'];

/** The end of what begins at `at`: a comment, a string, something in brackets, or one character. */
function past(text, at) {
  if (text.startsWith('/*', at)) {
    const end = text.indexOf('*/', at + 2);
    return end < 0 ? text.length : end + 2;
  }
  const sign = text[at];
  if (sign === '\\') return Math.min(at + 2, text.length);
  if (sign === '"' || sign === "'") {
    let end = at + 1;
    while (end < text.length && text[end] !== sign && text[end] !== '\n') end += text[end] === '\\' ? 2 : 1;
    return Math.min(end + 1, text.length);
  }
  return at + 1;
}

/** Where the statement that begins at `at` ends, and with what: `{`, `;`, `}` or nothing. */
function statement(text, at) {
  let depth = 0;
  let end = at;
  while (end < text.length) {
    const sign = text[end];
    if ('(['.includes(sign)) depth += 1;
    else if (')]'.includes(sign)) depth = Math.max(0, depth - 1);
    else if (sign === '}' || (!depth && '{;'.includes(sign))) return [end, sign];
    end = past(text, end);
  }
  return [end, ''];
}

/** `text` as parts of one kind, with the comments in it as they are. */
function* withComments(text, kind) {
  let from = 0;
  let at = 0;
  while (at < text.length) {
    const end = past(text, at);
    if (text.startsWith('/*', at)) {
      if (from < at) yield [kind, text.slice(from, at)];
      yield ['mark', text.slice(at, end)];
      from = end;
    }
    at = end;
  }
  if (from < text.length) yield [kind, text.slice(from)];
}

/** Where `:` ends the name of a property, or -1. */
function colonIn(text) {
  let at = 0;
  while (at < text.length) {
    if (text[at] === ':') return at;
    at = past(text, at);
  }
  return -1;
}

/** The parts of CSS, one after another: a kind and the words. */
export function* cssParts(text) {
  let at = 0;
  while (at < text.length) {
    const [space] = /^\s+/.exec(text.slice(at, at + 200)) ?? [];
    if (space) {
      yield ['', space];
      at += space.length;
      continue;
    }
    if (text.startsWith('/*', at)) {
      const end = past(text, at);
      yield ['mark', text.slice(at, end)];
      at = end;
      continue;
    }
    if ('};'.includes(text[at])) {
      yield ['mark', text[at]];
      at += 1;
      continue;
    }
    const [end, sign] = statement(text, at);
    const words = text.slice(at, end);
    const colon = sign === '{' ? -1 : colonIn(words);
    if (words.startsWith('@')) {
      const [name] = /^@[\w-]*/.exec(words);
      yield ['key', name];
      yield* withComments(words.slice(name.length), 'value');
    } else if (sign === '{') yield* withComments(words, 'name');
    else if (colon < 0) yield* withComments(words, 'key');
    else {
      yield* withComments(words.slice(0, colon), 'key');
      yield ['mark', ':'];
      yield* withComments(words.slice(colon + 1), 'value');
    }
    if (sign === '{') yield ['mark', '{'];
    at = end + Number(sign === '{');
  }
}

let known;
/** Every property that this browser knows. */
const properties = () => {
  known ??= [...new Set([...getComputedStyle(document.documentElement), ...SHORT])].filter((name) => !name.startsWith('-')).sort();
  return known;
};

/** The values of the site as variables, each with what it's called. */
const variables = (catalog) => Object.values(catalog.tokens).flat().filter(({ name }) => !/^(pages|strength|speed|delay)\./.test(name))
  .map(({ name, value }) => ({ word: `--${name.replace('.', '-')}`, says: typeof value === 'object' ? value.light ?? '' : String(value) }));

/** What fits at the end of `before`: what was `typed` of it already, and all that it can be. Null when there's nothing to offer.
 * `isInside` when all of it is for one element, so that properties can stand by themselves. */
export function cssNext(before, catalog, isInside = false) {
  // From where the statement begins that the cursor is in.
  let at = 0;
  let from = 0;
  let depth = 0;
  while (at < before.length) {
    const end = past(before, at);
    // In a comment or a string that isn't at its end.
    if (end === before.length && end - at > 1 && !/(\*\/|["'])$/.test(before)) return null;
    if ('{};'.includes(before[at])) {
      from = end;
      if (before[at] === '{') depth += 1;
      if (before[at] === '}') depth -= 1;
    } else if (before.startsWith('/*', at)) from = from === at ? end : from;
    at = end;
  }
  const words = before.slice(from).trimStart();
  const rule = /^@([\w-]*)$/.exec(words);
  if (rule) return { typed: rule[1], all: AT_RULES.map((word) => ({ word, put: `${word} ` })) };
  const variable = /(?:var\(\s*|(?<=[\s,(:]))(--[\w-]*)$/.exec(words);
  if (variable) {
    const isIn = variable[0].startsWith('var(');
    return { typed: variable[1], all: variables(catalog).map(({ word, says }) => ({ word, says, put: isIn ? word : `var(${word})` })) };
  }
  if (depth <= 0 && !isInside) return null;
  const colon = colonIn(words);
  if (colon < 0) {
    if (!/^[a-z-]*$/.test(words)) return null;
    return { typed: words, all: words ? properties().map((word) => ({ word, put: `${word}: `, isMore: ['font-family', 'color'].includes(word) })) : [] };
  }
  if (!['font-family', 'font'].includes(words.slice(0, colon).trim())) {
    // Whoever writes a value sees the site's own values of that kind first.
    if (!/color$|^background$/.test(words.slice(0, colon).trim()) || !/^\s*$/.test(words.slice(colon + 1))) return null;
    return { typed: '', all: variables(catalog).filter(({ word }) => word.startsWith('--color-')).map(({ word, says }) => ({ word, says, put: `var(${word})` })) };
  }
  const [typed] = /[^\s,"']*$/.exec(words.slice(colon + 1));
  return { typed, all: variables(catalog).filter(({ word }) => word.startsWith('--font-')).map(({ word, says }) => ({ word, says: catalog.fontName(word.slice(7)) ?? says, put: `var(${word})` })) };
}
