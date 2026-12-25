// Someone who writes at random, for the tests of the editor. The same number gives the same pages every time.
import * as actions from '../../resources/dashboard/editor/actions.js';
import { isText, lengthOf, newLine, newPicture } from '../../resources/dashboard/editor/page.js';

/** Random numbers that are the same in every run. `pictures` are the IDs of those that the pages can have. */
export function dice(seed, pictures = ['0193e2b4-0000-7000-8000-000000000001', '0193e2b4-0000-7000-8000-000000000002']) {
  let state = seed;
  const next = () => {
    state = (state + 0x6d2b79f5) | 0;
    let mixed = Math.imul(state ^ (state >>> 15), 1 | state);
    mixed = (mixed + Math.imul(mixed ^ (mixed >>> 7), 61 | mixed)) ^ mixed;
    return ((mixed ^ (mixed >>> 14)) >>> 0) / 2 ** 32;
  };
  return { pictures, below: (count) => Math.floor(next() * count), pick: (list) => list[Math.floor(next() * list.length)] };
}

/** A random picture, or a place for one that nobody has chosen yet. */
const picture = ({ below, pick, pictures }) => newPicture({
  picture: pick([...pictures, null]), description: pick(['', 'A loaf', 'Ost & kjeks']), decorative: !below(4), caption: pick(['', 'Baked today']), width: pick(['text', 'wide']),
});

const WORDS = ['rye ', 'bread', 'øl', '\n', '👩‍🍳 ', 'a', 'Ost & kjeks ', '漢字'];

/** Some lines of every kind, as if pasted. */
function piece(random) {
  const { below, pick } = random;
  const [quote, one, two] = [below(3) ? null : newLine().id, newLine().id, newLine().id];
  const lines = [...Array(1 + below(4))].map(() => {
    const type = pick(['paragraph', 'heading', 'item', 'item', 'picture']);
    if (type === 'picture') return picture(random);
    const lists = type === 'item' ? pick([[one], [one, two]]) : [];
    return { ...newLine({ text: pick(WORDS) + pick(WORDS) }), type, lists, level: type === 'heading' ? 2 + below(3) : undefined, quote: type === 'heading' ? null : quote };
  });
  return { lines, ordered: { [one]: below(2) === 1, [two]: below(2) === 1 } };
}

/** One random thing that someone does to a page. */
export function step(page, random) {
  const { below, pick } = random;
  const place = () => {
    const line = pick(page.lines);
    const offset = pick([0, lengthOf(line), below(lengthOf(line) + 1)]);
    // Never in the middle of a character, as in a browser.
    return { id: line.id, offset: /[\udc00-\udfff]/.test(line.text[offset] ?? '') ? offset - 1 : offset };
  };
  const [anchor, focus] = [place(), place()];
  const caret = { anchor, focus: anchor };
  const selection = below(3) ? caret : { anchor, focus };
  return pick([
    () => actions.insertText(page, caret, [{ text: pick(WORDS), bold: below(3) === 0 || undefined }]),
    () => actions.insertText(page, selection, [{ text: pick(WORDS) }]),
    () => actions.split(page, selection),
    () => actions.split(page, caret),
    () => actions.remove(page, selection),
    () => actions.joinBefore(page, anchor.id),
    () => actions.joinAfter(page, anchor.id),
    () => actions.setStyle(page, selection, pick([0, 2, 3])),
    () => actions.toggleList(page, selection, below(2) === 1),
    () => actions.toggleQuote(page, selection),
    () => actions.indent(page, selection),
    () => actions.outdent(page, selection),
    () => actions.move(page, selection, true),
    () => actions.move(page, selection, false),
    () => actions.toggleMark(page, { anchor, focus }, pick(['bold', 'italic'])),
    () => actions.setLink(page, { anchor, focus }, pick(['https://example.com/', '/about', null])),
    () => actions.insertPage(page, selection, piece(random)),
    () => actions.insertPage(page, selection, { ...actions.copyOf(page, { anchor: place(), focus: place() }) }),
    () => actions.addPictures(page, caret, [picture(random), picture(random)]),
    () => actions.placePictures(page, caret, [pick([picture(random), ...page.lines.filter((line) => line.type === 'picture')])], pick([null, ...page.lines.filter((line) => isText(line) && !line.lists.length && !line.quote)])?.id ?? null),
    () => actions.describe(page, caret, page.lines.find((line) => line.type === 'picture')?.id, pick([{ description: pick(WORDS) }, { caption: 'New' }, { width: 'wide' }, { decorative: true }])),
  ])();
}

export const blank = () => ({ lines: [newLine()], ordered: {} });
