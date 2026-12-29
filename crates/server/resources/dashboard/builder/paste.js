// What somebody copied in another program, as elements of the page: headings, lists, quotes, links, bold and italic stay. The HTML
// is read as in the writing editor (see `editor/paste.js`), so nothing in it runs or is loaded.
import { newId, toStoredPage } from '../editor/page.js';
import { fromHtml, fromText } from '../editor/paste.js';
import { cut, fromRuns, fromStored, runsOf, toStored } from '../editor/text.js';

const [TEXT, HEADING, LIST, POINT, QUOTE] = ['core/paragraph', 'core/heading', 'core/list', 'core/list-item', 'core/quote'];
const inside = (block) => block.slots?.default ?? [];

/** The same elements again are other ones. */
const renewed = ({ slots, ...block }) => ({ ...block, id: newId(), ...(slots && { slots: { default: inside({ slots }).map(renewed) } }) });

/** What was copied, as elements, and how many pictures were `left` out, because they're on another website. */
export function blocksFrom({ html = '', text = '' }) {
  const rich = html && fromHtml(html);
  const piece = rich && (rich.lines.length || rich.left) ? rich : fromText(text);
  return { blocks: toStoredPage(piece).root.map(renewed), left: piece.left ?? 0 };
}

const runsIn = ({ props: { text = '', marks } = {} }) => runsOf({ text, marks: fromStored(text, marks) });
function words(runs) {
  const { text, marks } = fromRuns(runs);
  const stored = toStored({ text, marks });
  return { text, ...(stored.length && { marks: stored }) };
}
const lengthOf = (block) => (block.props?.text ?? '').length;
const isText = ({ type }) => [TEXT, HEADING, POINT].includes(type);

/** As points in a list, and what can't be in one. */
function asPoints(blocks) {
  const [points, others] = [[], []];
  for (const block of blocks) {
    if (block.type === LIST) points.push(...inside(block));
    else if (block.type === QUOTE) points.push(...asPoints(inside(block)).points);
    else if (isText(block)) {
      const { text, marks } = block.props;
      points.push({ id: block.id, type: POINT, props: { text, ...(marks && { marks }) } });
    } else others.push(block);
  }
  return { points, others };
}

/** The edits that put `blocks` in a text of the page, instead of what is between `from` and `to`. They go where the cursor is: the
 * first text goes on in the one that is there, and what was after the cursor comes after the last one. Gives them, with the element to
 * go on writing in and `at` how many letters. `held` are the words that stand there and aren't on the page, when that is so. `placeFor` finds where what can't be there goes. */
export function pasteEdits(book, { id, from, to, held }, blocks, placeFor) {
  const found = book.find(id);
  const element = held ? { ...found, props: { ...found.props, ...held } } : found;
  const all = runsIn(element);
  const [before, after] = [cut(all, 0, from), cut(all, to)];
  const isPoint = element.type === POINT;
  const { points, others } = isPoint ? asPoints(blocks) : { points: blocks, others: [] };
  const news = [...points];
  const [first] = news;
  const isOnly = news.length === 1 && isText(first) && !inside(first).length;
  const isEmpty = !before.length && !after.length && !inside(element).length;
  const edits = [];
  // A heading or a list that is pasted where nothing is written yet is what it was.
  if (isEmpty && !isPoint && first && first.type !== TEXT) edits.push({ do: 'remove', block: id });
  else if (first && (isOnly || first.type === TEXT || first.type === POINT) && !inside(first).length) {
    news.shift();
    const middle = runsIn(first);
    const isLast = !news.length;
    edits.push({ do: 'replace_text', block: id, marks: [], ...words([...before, ...middle, ...(isLast ? after : [])]) });
    if (isLast) return { edits: [...edits, ...insertsOf(others, id, placeFor)], id, at: before.concat(middle).reduce((sum, { text }) => sum + text.length, 0) };
  } else if (after.length || to > from) edits.push({ do: 'replace_text', block: id, marks: [], ...words(before) });
  let last = news.at(-1);
  let at = last && lengthOf(last);
  if (after.length) {
    if (last && isText(last)) news[news.length - 1] = last = { ...last, props: { ...last.props, marks: undefined, ...words([...runsIn(last), ...after]) } };
    else {
      last = { id: newId(), type: isPoint ? POINT : TEXT, props: words(after) };
      at = 0;
      news.push(last);
    }
  }
  const puts = insertsOf([...news, ...others], id, placeFor);
  // What is empty goes last: until then it says where the others go.
  const [gone, texts] = [edits.filter((one) => one.do === 'remove'), edits.filter((one) => one.do !== 'remove')];
  while (last && !isText(last) && inside(last).length) {
    last = inside(last).at(-1);
    at = lengthOf(last);
  }
  return { edits: [...texts, ...puts, ...gone], id: last?.id ?? id, at: last && isText(last) ? at : null };
}

/** Each comes after the one before it. What can't be in the same place goes after what that is in, and the rest comes after it. */
function insertsOf(blocks, id, placeFor) {
  const edits = [];
  let beside = id;
  let place = id;
  for (const block of blocks) {
    const [out] = Object.values(placeFor(block.type, { after: place }) ?? {});
    if (!out) continue;
    if (out !== place) place = beside = out;
    edits.push({ do: 'insert', block, at: { after: beside } });
    beside = block.id;
  }
  return edits;
}
