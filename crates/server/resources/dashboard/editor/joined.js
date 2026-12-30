// The one place where what several windows or people made of the same entry becomes one. Whoever puts things together here gets
// the entry, and with it everything that isn't in it although somebody wrote it. So nobody can leave something out without
// knowing.
import { at, isRow, merge, now as placeNow, same, withValue } from './rows.js';
import { changedParts, elementsOf, partOf } from './stood.js';

export { same };

/** `entry` with another value of a part that is there already. */
export const withPart = (entry, name, value) => (name.startsWith('field ')
  ? { ...entry, fields: withValue(entry.fields, placeNow(entry.fields, name.slice(6)) ?? name.slice(6), value) }
  : { ...entry, [name]: value });

/** What two made of the same entry. For the same part, mine is kept. `apart` gets what of mine isn't where it was put: a list of
 * `{ mine, leftOut, elsewhere }`, with the page that it was on and the ids of elements. */
export function mergeEntries(base, mine, theirs, model, apart) {
  const entry = { ...theirs, page: model.merge(base.page, mine.page, theirs.page, apart), fields: merge(base.fields, mine.fields, theirs.fields) };
  for (const name of ['title', 'slug', 'parent']) if (!same(mine[name], base[name])) entry[name] = mine[name];
  return entry;
}

const WORDS = ['text', 'marks'];

/** A page without the elements that `isGone` says. */
const without = (list, isGone) => list.filter(({ id }) => !isGone(id)).map(({ slots, ...element }) => (
  slots ? { ...element, slots: Object.fromEntries(Object.entries(slots).map(([name, inside]) => [name, without(inside, isGone)])) } : element));

/**
 * The layer that lets what this window has count, over what `closed` made of `base` in a window that is closed now. `was` is the
 * entry that this one stands on, `others` is that entry without anything that this window has made, and `here` is what it has: also
 * what it has stored already, which no layer says otherwise. What somebody else has stored doesn't count for this window.
 *
 * A text that was taken away here, and has words in the closed one, comes back.
 */
export function hereFirst({ base, closed, was, others, here }, model) {
  const both = mergeEntries(base, closed, was, model);
  const [before, now, there] = [others, here, both].map(({ page }) => elementsOf(model, page));
  const isGone = (id) => before.has(id) && !now.has(id) && there.has(id);
  const page = model.stored(others.page);
  const start = [...before.keys()].some(isGone) ? { ...others, page: model.from({ ...page, root: without(page.root, isGone) }) } : others;
  return { base: both, mine: mergeEntries(start, here, both, model) };
}

/** Whether what somebody else had, as the site says it was written over, is in the `entry` after all. */
export function isKeptIn({ part, field, block, what, theirs }, entry, model) {
  if (part !== 'block') return same(theirs, partOf(entry, field ? `${part} ${field}` : part));
  const element = elementsOf(model, entry.page).get(block)?.element;
  if (!element || typeof what !== 'string') return false;
  if (what === 'text') return Boolean(theirs) && element.props?.text === theirs.text;
  if (what.startsWith('setting:')) return same(theirs, element.props?.[what.slice(8)]);
  return what.startsWith('style:') && same(theirs, looksOf(element.style)[what.slice(6)]);
}

/** The parts of a look, as `phone.columns` for one that is about a width. */
const looksOf = (style = {}) => Object.fromEntries(Object.entries(style).flatMap(([name, value]) => (
  value && typeof value === 'object' && !Array.isArray(value) ? Object.entries(value).map(([part, one]) => [`${name}.${part}`, one]) : [[name, value]])));

/** What somebody changed from `base` to `mine` that `entry` doesn't have, as the site says what was written over. */
function missing(base, mine, entry, model, gone) {
  const found = [];
  const lost = (place, theirs, yours) => found.push({ ...place, theirs: theirs ?? null, yours: yours ?? null });
  for (const { name, value, one } of changedParts(base, mine)) {
    const now = partOf(entry, name);
    // Where a row is says nothing. A new one that is there can say more by now.
    if (same(value, now) || one?.isOrder || one?.from || (one && now && isRow(one.place) && !at(base.fields, one.place))) continue;
    lost(name.startsWith('field ') ? { part: 'field', field: name.slice(6) } : { part: name }, value, now);
  }
  const [was, is, now] = [base, mine, entry].map(({ page }) => elementsOf(model, page));
  for (const [id, { element }] of is) {
    const [before, after] = [was, now].map((page) => page.get(id)?.element);
    if (same(element, before) || same(element, after) || gone.has(id)) continue;
    const place = { part: 'block', block: id };
    const [had, has, got] = [before, element, after].map((one) => one?.props ?? {});
    const words = ({ text, marks }) => ({ text: text ?? '', marks: marks ?? [] });
    if (typeof has.text === 'string' && !same(words(has), words(had)) && !same(words(has), words(got))) {
      // Words that are all there, with more around them, aren't lost.
      const isThere = after && has.text !== got.text && (got.text ?? '').includes(has.text.trim());
      if (!isThere) lost({ ...place, what: 'text' }, words(has), after && words(got));
    }
    if (!after) {
      // Something without words of its own.
      if (typeof has.text !== 'string') lost({ ...place, what: before ? 'removed' : 'added' }, element, null);
      continue;
    }
    for (const name of new Set([...Object.keys(had), ...Object.keys(has)])) {
      if (!WORDS.includes(name) && !same(has[name], had[name]) && !same(has[name], got[name])) lost({ ...place, what: `setting:${name}` }, has[name], got[name]);
    }
    const [wore, wears, worn] = [before, element, after].map((one) => looksOf(one?.style));
    for (const name of new Set([...Object.keys(wore), ...Object.keys(wears)])) {
      if (!same(wears[name], wore[name]) && !same(wears[name], worn[name])) lost({ ...place, what: `style:${name}` }, wears[name], worn[name]);
    }
  }
  return found;
}

/**
 * What the site has, with everything on top of it that isn't there yet.
 *
 * `layers` are what windows made of it, each as `{ base, mine }`: the entry that it began as, and what it is. For the same part the
 * last one counts. `from` is what it began as before some of it was stored, when that is so. Gives `{ entry, over, apart }`: `over` is
 * what is in a layer and not in the entry, each with the `page` that it was on. The site never had that. What the last layer has is always
 * there, but for what is in `apart`: elements that have no place any more, or another one, each named once.
 */
export function joined(site, layers, model) {
  const all = [];
  const entry = layers.reduce((below, { base, mine }) => mergeEntries(base, mine, below, model, all), site);
  // What one layer had no place for can be there with the next one, or be named by both.
  const there = elementsOf(model, entry.page);
  const gone = new Set();
  const moved = new Set();
  const news = (ids, known) => ids.filter((id) => !known.has(id) && known.add(id));
  // One that somebody else has put back is there with their words. Of the layers before the last one, `missing` finds that.
  const isLost = (mine, id) => !there.has(id)
    || (mine === layers.at(-1).mine.page && !same(elementsOf(model, mine).get(id)?.element.props, there.get(id).element.props));
  const apart = all.map(({ mine, leftOut, elsewhere }) => ({
    mine, leftOut: news(leftOut.filter((id) => isLost(mine, id)), gone), elsewhere: news(elsewhere, moved),
  }));
  const over = layers.slice(0, -1).flatMap(({ base, from = base, mine }) => missing(from, mine, entry, model, gone).map((clash) => ({ clash: { ...clash, isUnsaved: true }, page: mine.page })));
  return { entry, over, apart };
}
