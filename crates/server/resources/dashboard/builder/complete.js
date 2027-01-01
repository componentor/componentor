// What can come next in the code: elements, settings, properties and values, all from what the core knows. So nobody has to
// remember any of it.
import { cssNext } from './css-words.js';

const short = (type) => (type.startsWith('core/') ? type.slice(5) : type.replace('/', ':'));
const long = (name) => (name.includes(':') ? name.replace(':', '/') : `core/${name}`);
const INLINE = new Set(['a', 'b', 'i', 'br', 'em', 'strong']);
const STYLES = ['style', 'style.tablet', 'style.phone'];

/** The elements that are open at the end of `text`, from the outside, without those that are only in a text. */
function openIn(text) {
  const open = [];
  for (const [, isEnd, name, , isAlone] of text.matchAll(/<(\/?)([a-z][^\s>/"=]*)((?:"[^"]*"|[^">])*?)(\/?)>/gi)) {
    if (INLINE.has(name)) continue;
    if (isEnd) open.splice(open.lastIndexOf(name) >>> 0);
    else if (!isAlone) open.push(name);
  }
  return open;
}

const fitting = (all, typed) => {
  const wanted = typed.toLowerCase();
  const begins = all.filter(({ word }) => word.toLowerCase().startsWith(wanted));
  const has = all.filter((one) => !begins.includes(one) && wanted.length > 1 && `${one.word} ${one.says ?? ''}`.toLowerCase().includes(wanted));
  return [...begins, ...has];
};

/** Those of `all` that fit what is `typed` before `at`, or null when there's nothing more to say. */
export const match = (all, typed, at) => {
  const items = fitting(all, typed).slice(0, 40);
  return items.length && !(items.length === 1 && items[0].put === typed) ? { from: at - typed.length, items } : null;
};

/** What fits at `at` in `text`: `{ from, items }`, where each item has the `word`, what it `says`, and what to `put` there, with
 * the cursor at `cursor` in it. */
export function complete(text, at, catalog) {
  const before = text.slice(0, at);
  const css = /<css(?:\s[^>]*)?>((?:(?!<\/css)[^])*)$/.exec(before);
  if (css) {
    const next = cssNext(css[1], catalog);
    return next && match(next.all, next.typed, at);
  }
  const start = before.lastIndexOf('<');
  if (start < 0) return null;
  const tag = before.slice(start);
  const quotes = tag.split('"').length - 1;
  if (quotes % 2 === 0 && /^<[^>]*>/.test(tag)) return null;
  const offer = (typed, all) => match(all, typed, at);

  const name = /^<\/?([^\s>/"=]*)$/.exec(tag);
  const open = openIn(before.slice(0, start));
  if (name) {
    if (tag.startsWith('</')) return open.length ? offer(name[1], [{ word: open.at(-1), put: `${open.at(-1)}>` }]) : null;
    const holder = open.length ? long(open.at(-1)) : null;
    const isInText = holder && catalog.textOf(holder)?.type === 'rich_text';
    const inline = isInText ? [['b', 'b>|</b>'], ['i', 'i>|</i>'], ['a', 'a href="|"></a>'], ['br', 'br>|']].map(([word, put]) => ({ word, put: put.replace('|', ''), cursor: put.indexOf('|') })) : [];
    // A tag that has its end already only gets another name.
    const isWhole = /^[^<>]*>/.test(text.slice(at));
    const line = before.slice(before.lastIndexOf('\n') + 1, start);
    const elements = catalog.elements.filter(({ type, is_off: isOff }) => !isOff && catalog.takes(holder, type))
      .map(({ type, label }) => ({ word: short(type), says: label, ...(isWhole ? { put: short(type) } : fresh(type, catalog, line)) }));
    return offer(name[1], [...inline, ...elements]);
  }

  const kind = catalog.kind(long(/^<([^\s>/"=]*)/.exec(tag)[1]));
  if (!kind) return null;
  if (quotes % 2 === 0) {
    const [typed] = /[^\s"=/]*$/.exec(tag);
    // The next setting begins after a space.
    if (!/\s/.test(tag.at(-1 - typed.length))) return null;
    const has = new Set([...tag.matchAll(/([^\s"=/]+)=/g)].map(([, one]) => one));
    const settings = kind.settings.filter(({ name: one, type }) => !has.has(one) && !(one === 'text' && catalog.textOf(kind.type)) && type !== 'image')
      .map(({ name: word, label, type }) => (type === 'true_false' ? { word, says: label, put: word } : { word, says: label, put: `${word}=""`, cursor: word.length + 2 }));
    const styles = STYLES.filter((word) => !has.has(word)).map((word, index) => ({ word, says: catalog.widths[index].label, put: `${word}=""`, cursor: word.length + 2 }));
    const offered = { called: true, class: true, css: catalog.mayWriteCss, named: catalog.namedFor(kind.type).length, motion: kind.motion?.length };
    const own = Object.keys(offered).filter((word) => !has.has(word) && offered[word])
      .map((word) => ({ word, says: catalog.says(word), put: `${word}=""`, cursor: word.length + 2 }));
    return offer(typed, [...settings, ...styles, ...own]);
  }

  const [, attribute, inside] = /([^\s"=/]+)\s*=\s*"([^"]*)$/.exec(tag) ?? [];
  if (!attribute) return null;
  if (attribute === 'named') return offer(inside, catalog.namedFor(kind.type).map(([word, { name: says }]) => ({ word, says, put: word })));
  const isMotion = attribute === 'motion';
  if (!STYLES.includes(attribute) && !isMotion) {
    const setting = kind.settings.find(({ name: one }) => one === attribute);
    const all = setting?.type === 'icon' ? [...catalog.icons.map(({ name: word, label }) => ({ word, says: label, put: word })), ...catalog.own.all().map(([word, says]) => ({ word: says, put: word }))]
      : (setting?.type === 'menu' ? catalog.menus : setting?.choices ?? []).map(({ value, label }) => ({ word: String(value), says: label, put: String(value) }));
    return offer(inside, all);
  }
  const properties = isMotion ? catalog.motionOf(kind) : kind.styles.flatMap((group) => catalog.styles.get(group).properties);
  const part = inside.slice(inside.lastIndexOf(';') + 1).trimStart();
  const colon = part.indexOf(':');
  if (colon < 0) return offer(part, properties.map(({ name: word, label }) => ({ word, says: label, put: `${word}: `, isMore: true })));
  const property = properties.find(({ name: one }) => one === part.slice(0, colon).trim());
  if (!property) return null;
  const tokens = (catalog.tokens[property.tokens] ?? []).map(({ name: word, value }) => ({ word, says: typeof value === 'object' ? value.light ?? '' : String(value), put: word }));
  const choices = (property.choices ?? []).map(({ value, label }) => ({ word: String(value), says: label, put: String(value) }));
  const yes = property.type === 'true_false' ? [{ word: 'true', put: 'true' }] : [];
  return offer(part.slice(colon + 1).trimStart(), [...tokens, ...choices, ...yes]);
}

/** A new element as somebody would write it: what to `put` after the `<`, and where the `cursor` goes. `line` is what stands
 * before it on its line. One from a plugin begins as it does when somebody drags it. */
function fresh(type, catalog, line) {
  const { as_text: text } = catalog.kind(type);
  if (text) return { put: text.slice(1).replaceAll('\n', `\n${/^\s*/.exec(line)[0]}`) };
  const put = empty(type, catalog);
  return { put: put.replace('|', ''), cursor: put.indexOf('|') };
}

/** One without anything in it, with `|` where the cursor goes. */
function empty(type, catalog) {
  const name = short(type);
  const { settings, holds } = catalog.kind(type);
  if (type === 'core/css') return `${name}>|</${name}>`;
  const first = type === 'core/heading' ? ' level="2"' : settings.filter(({ required }) => required).map((setting) => ` ${setting.name}="|"`)[0] ?? '';
  if (catalog.textOf(type)) return `${name}${first}>|</${name}>`;
  if (holds) return `${name}${first}>|</${name}>`;
  return `${name}${first}/>${first ? '' : '|'}`;
}
