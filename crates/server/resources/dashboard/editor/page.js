// A page as it is written: lines from top to bottom.
//
// The page format is a tree, with items in lists in quotes. For writing, a flat list of lines is simpler: it can
// be split, joined and moved anywhere, and `tidy` makes sure that a valid tree comes out. A line is never changed.
// Every change makes new ones, so an older page can be kept and compared.
//
//   { id, type: 'paragraph' | 'heading' | 'item' | 'picture' | 'raw', level, text, marks, quote, lists }
//
// `quote` is the ID of the quote that it's in, or null. `lists` are the IDs of the lists that it's in, from the
// outside. A `raw` line is an element that this editor doesn't know, or one that others are in. It's kept as it is, in
// `raw`, and `settings` has the texts in it, by the ID of the element that each is in. A `picture` line
// has what is said about the picture in `settings`. While there is no picture in it yet, because it's on its way or not
// chosen, `settings.picture` is null. Such a line is only here, and never sent to the site.
import { shapeOf, withWords, wordsIn } from './built.js';
import { fromRuns, fromStored, runsOf, toStored } from './text.js';

const LETTERS = 'abcdefghijklmnopqrstuvwxyz0123456789';
/** The most lists inside each other, here. The page format has room for a few more. */
export const DEEPEST = 8;
const MOST = { elements: 2000, characters: 50_000, marks: 2000, bytes: 2 * 1024 * 1024 };

/** What is said about a picture when nobody has said anything. */
export const PLAIN = { picture: null, description: '', decorative: false, caption: '', width: 'text' };

/** An ID for a new element: ten letters and digits, and a letter first. */
export function newId() {
  const bytes = crypto.getRandomValues(new Uint8Array(10));
  return [...bytes].map((byte, index) => LETTERS[byte % (index ? 36 : 26)]).join('');
}

export const isId = (text) => /^[a-z][a-z0-9]{9}$/.test(text);

/** A new line, in the same place as `like` when there is one. */
export function newLine(content = {}, like) {
  const place = like ? { quote: like.quote, lists: like.lists } : { quote: null, lists: [] };
  const line = { id: newId(), type: place.lists.length ? 'item' : 'paragraph', text: '', marks: [], ...place, ...content };
  return line;
}

/** A new picture. It's never in a list or a quote. */
export const newPicture = (settings = {}) => ({ id: newId(), type: 'picture', text: '', marks: [], quote: null, lists: [], settings: { ...PLAIN, ...settings } });

/** Whether someone can write in it. Everything else is one thing, which is chosen, moved and removed as a whole. */
export const isText = ({ type }) => type !== 'raw' && type !== 'picture';
/** How many positions there are after the first one. A picture has one before it, and one after it. */
export const lengthOf = (line) => (line.type === 'picture' ? 1 : line.text.length);
/** Whether there is no picture in it yet. */
export const isUnfinished = ({ type, settings }) => type === 'picture' && !settings.picture;
/** The page without them. */
export const finished = (page) => (page.lines.some(isUnfinished) ? tidy({ ...page, lines: page.lines.filter((line) => !isUnfinished(line)) }) : page);

export const isEmpty = (line) => isText(line) && !line.text;
export const sameList = (one, other) => one.length === other.length && one.every((id, index) => id === other[index]);
export const sameMarks = (one, other) =>
  one.length === other.length && one.every((mark, index) => ['type', 'from', 'to', 'href'].every((key) => mark[key] === other[index][key]));
export const sameText = (one, other) => one.text === other.text && sameMarks(one.marks, other.marks);
/** What is said about a picture that differs from `other`. */
export const changedSettings = (one, other) => Object.fromEntries(Object.entries(one.settings ?? {}).filter(([name, value]) => value !== other.settings?.[name]));
export const sameSettings = (one, other) => !Object.keys(changedSettings(one, other)).length;
export const sameKind = (one, other) => one.type === other.type && one.level === other.level;
export const samePlace = (one, other) => one.quote === other.quote && sameList(one.lists, other.lists);
/** Whether two parts that aren't written here are the same, apart from their texts. */
const sameShape = ({ raw: one }, { raw: other }) => one === other || Boolean(one && other && shapeOf(one) === shapeOf(other));
export const sameLine = (one, other) => one === other || (sameKind(one, other) && sameShape(one, other) && samePlace(one, other) && sameText(one, other) && sameSettings(one, other));

/** Whether two pages say the same. */
export function samePage(one, other) {
  const lists = (page) => new Set(page.lines.flatMap(({ lists }) => lists));
  return one.lines.length === other.lines.length
    && one.lines.every((line, index) => line.id === other.lines[index].id && sameLine(line, other.lines[index]))
    && [...lists(one)].every((id) => Boolean(one.ordered[id]) === Boolean(other.ordered[id]));
}

/** Read a page from the API. */
export function fromStoredPage({ root = [] } = {}) {
  const lines = [];
  const ordered = {};
  const inside = (element) => element.slots?.default ?? [];
  const known = (element, type) => element.type === type && element.version === 1;
  const simple = (element) => Object.keys(element.slots ?? {}).every((name) => name === 'default');
  // A list that holds something which lines can't say is kept whole. An empty one is nothing to see.
  const isList = (element) => known(element, 'core/list') && simple(element) 
    && inside(element).every((item) => known(item, 'core/list-item') && simple(item) && inside(item).every(isList));
  const words = ({ id, props, style }) => ({ id, text: props.text ?? '', marks: fromStored(props.text ?? '', props.marks), ...(style && { style }) });
  const raw = (element, quote) => lines.push({ id: element.id, type: 'raw', text: '', marks: [], quote, lists: [], raw: element, settings: wordsIn(element) });
  const list = (element, quote, lists) => {
    ordered[element.id] = Boolean(element.props.ordered);
    for (const item of inside(element)) {
      lines.push({ type: 'item', quote, lists: [...lists, element.id], ...words(item) });
      for (const next of inside(item)) list(next, quote, [...lists, element.id]);
    }
  };
  const read = (element, quote) => {
    if (known(element, 'core/paragraph')) lines.push({ type: 'paragraph', quote, lists: [], ...words(element) });
    else if (isList(element)) list(element, quote, []);
    else if (quote === null && known(element, 'core/heading')) lines.push({ type: 'heading', level: element.props.level, quote, lists: [], ...words(element) });
    else if (quote === null && known(element, 'core/picture') && !element.slots) {
      const { picture, ...said } = element.props;
      lines.push({ ...newPicture({ ...said, picture }), id: element.id, ...(element.style && { style: element.style }) });
    } else if (quote === null && known(element, 'core/quote') && simple(element)) for (const child of inside(element)) read(child, element.id);
    else raw(element, quote);
  };
  for (const element of root) read(element, null);
  return { lines, ordered };
}

/** The page where every line is somewhere it can be. A list or a quote that was cut in two gets another ID for
 * the second part, and an item is at most one level deeper than the one before it. */
export function tidy({ lines, ordered }) {
  const closed = new Set();
  const others = new Map();
  const lists = { ...ordered };
  const now = (id) => {
    while (others.has(id)) id = others.get(id);
    return id;
  };
  // Begin a list or a quote, under another ID when an earlier part has its own.
  const begin = (id) => {
    const last = now(id);
    if (!closed.has(last)) return last;
    others.set(last, newId());
    lists[now(last)] = lists[last];
    return now(last);
  };
  let before = { quote: null, lists: [] };
  const tidied = lines.map((line) => {
    let quote = ['heading', 'picture'].includes(line.type) ? null : line.quote;
    if (now(quote) !== before.quote) {
      for (const id of [before.quote, ...before.lists]) closed.add(id);
      quote = quote && begin(quote);
      before = { quote, lists: [] };
    }
    const path = line.type === 'item' ? line.lists : [];
    let same = 0;
    while (same < path.length && same < before.lists.length && now(path[same]) === before.lists[same]) same += 1;
    for (const id of before.lists.slice(same)) closed.add(id);
    const kept = before.lists.slice(0, same);
    before = { quote: before.quote, lists: path.length > same ? [...kept, begin(path.at(-1))] : kept };
    const type = line.type === 'item' && !path.length ? 'paragraph' : line.type;
    const tidy = { ...line, type, ...before };
    return line.type === type && samePlace(line, tidy) ? line : tidy;
  });
  const used = new Set(tidied.flatMap((line) => line.lists));
  return { lines: tidied, ordered: Object.fromEntries([...used].map((id) => [id, Boolean(lists[id])])) };
}

/** The tree, as a map from each ID to its element: `{ id, type, parent, inside, line, ordered }`. The page
 * itself has the ID null. */
export function treeOf({ lines, ordered }) {
  const tree = new Map([[null, { id: null, inside: [] }]]);
  const add = (node) => {
    tree.set(node.id, node);
    tree.get(node.parent).inside.push(node.id);
  };
  // The last item at each level.
  let items = [];
  for (const line of lines) {
    if (line.quote && !tree.has(line.quote)) add({ id: line.quote, type: 'quote', parent: null, inside: [] });
    items = items.slice(0, Math.max(line.lists.length - 1, 0));
    line.lists.forEach((id, level) => {
      if (!tree.has(id)) add({ id, type: 'list', parent: level ? items[level - 1] : line.quote, inside: [], ordered: Boolean(ordered[id]) });
    });
    add({ id: line.id, type: line.type, parent: line.lists.at(-1) ?? line.quote, inside: [], line });
    if (line.type === 'item') items[line.lists.length - 1] = line.id;
  }
  return tree;
}

/** An element of the tree as the page format has it, with what is `inside` it. */
export function toStoredElement(node, inside = []) {
  if (node.type === 'raw') return withWords(node.line.raw, node.line.settings);
  const { type, line } = node;
  const element = { id: node.id, type: { item: 'core/list-item' }[type] ?? `core/${type}`, version: 1, props: {} };
  if (type === 'list') element.props.ordered = node.ordered;
  if (type === 'heading') element.props.level = line.level;
  if (type === 'picture') Object.assign(element.props, line.settings);
  else if (line) element.props.text = line.text;
  if (line?.marks.length) element.props.marks = toStored(line);
  if (line?.style) element.style = line.style;
  if (inside.length) element.slots = { default: inside };
  return element;
}

export function toStoredPage(page) {
  const tree = treeOf(page);
  const build = (id) => toStoredElement(tree.get(id), tree.get(id).inside.map(build));
  return { format: 1, root: tree.get(null).inside.map(build) };
}

/** What holds the elements of a text with formatting in a field. No field can be called that. */
export const TEXT = '_text';
export const fromStoredText = (value) => fromStoredPage({ root: value?.[TEXT] });
/** The value of a field with this text, or null when nothing is in it. */
export const toStoredText = (page) => (page.lines.length ? { [TEXT]: toStoredPage(page).root } : null);

/** Whether the page is more than the site takes. */
export function isTooLong(page) {
  return treeOf(page).size - 1 > MOST.elements
    || page.lines.some(({ text, marks }) => marks.length > MOST.marks || (text.length > MOST.characters && [...text].length > MOST.characters))
    || new TextEncoder().encode(JSON.stringify(toStoredPage(page))).length > MOST.bytes;
}

/** The page as HTML and as text, for other programs. `addressOf` gives where a picture is. */
export function toClipboard(page, addressOf = () => null) {
  const escape = (text) => text.replace(/[&<>"]/g, (character) => `&#${character.charCodeAt(0)};`);
  const words = (line) => runsOf(line).map(({ text, bold, italic, href }) => {
    let html = escape(text).replace(/\n/g, '<br>');
    if (italic) html = `<em>${html}</em>`;
    if (bold) html = `<strong>${html}</strong>`;
    return href ? `<a href="${escape(href)}">${html}</a>` : html;
  }).join('');
  const tree = treeOf(tidy(page));
  const html = (id) => {
    const { type, line, ordered, inside } = tree.get(id);
    if (type === 'raw' || (type === 'picture' && isUnfinished(line))) return '';
    if (type === 'picture') {
      const { picture, description, decorative, caption, width } = line.settings;
      const address = addressOf(picture);
      const image = address ? `<img src="${escape(address)}" alt="${decorative ? '' : escape(description)}">` : '';
      const said = escape(JSON.stringify({ picture, description, decorative, caption, width }));
      return `<figure data-id="${id}" data-picture="${said}">${image}${caption ? `<figcaption>${escape(caption)}</figcaption>` : ''}</figure>`;
    }
    const tag = { quote: 'blockquote', list: ordered ? 'ol' : 'ul', item: 'li', heading: `h${line?.level}`, paragraph: 'p' }[type];
    // Text that is cut and pasted here is still the same element.
    return `<${tag}${line ? ` data-id="${id}"` : ''}>${line ? words(line) : ''}${inside.map(html).join('')}</${tag}>`;
  };
  const numbers = {};
  const text = page.lines.filter((line) => isText(line) || line.settings?.caption).map((line) => {
    if (!isText(line)) return line.settings.caption;
    const list = line.lists.at(-1);
    if (!list) return line.text;
    numbers[list] = (numbers[list] ?? 0) + 1;
    return `${'  '.repeat(line.lists.length - 1)}${page.ordered[list] ? `${numbers[list]}.` : '-'} ${line.text}`;
  });
  return { html: tree.get(null).inside.map(html).join(''), text: text.join('\n') };
}

/** A line with this text. */
export const withRuns = (line, runs) => ({ ...line, ...fromRuns(runs) });
