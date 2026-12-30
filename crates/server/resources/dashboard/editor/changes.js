// What to send to the API: the changes that turn one page into another, and what two people's changes make
// together. Everything works from what a page says, never from what was pressed, so nothing depends on order.
import { editsOf, textsIn } from './built.js';
import {
  changedSettings, finished, fromStoredPage, isEmpty, isText, sameKind, sameLine, sameMarks, samePage, samePlace, sameSettings, sameText, tidy, toStoredElement, treeOf,
} from './page.js';
import { growing } from './rows.js';
import { together, toStored } from './text.js';

/** The edits that turn `from` into `to`, for the API. Each step leaves a page that is right, and what stays keeps its
 * ID. Edits that belong together are in one group. */
function groups(from, to) {
  const [old, next] = [treeOf(from), treeOf(to)];
  const edits = [];
  const does = (...group) => edits.push(group);
  const others = (id) => old.has(id) && old.get(id).type !== next.get(id)?.type;
  const becomes = (id) => next.has(id) && others(id);
  // Where everything is now, while the edits are made.
  const parent = new Map([...old].map(([id, node]) => [id, node.parent]));

  // An element can't become another type, so it's taken away and put back with the same ID. The lists in it wait
  // on the page itself, and find their place below or go away.
  for (const id of old.keys()) {
    if (id === null || !becomes(id)) continue;
    for (const list of old.get(id).inside) {
      does({ do: 'move', block: list, at: { end_of: null } });
      parent.set(list, null);
    }
  }
  const place = (owner) => {
    const { inside } = next.get(owner);
    const here = inside.filter((id) => old.has(id) && old.get(id).parent === owner && parent.get(id) === owner && !others(id));
    const order = new Map(old.get(owner)?.inside.map((id, index) => [id, index]));
    const still = growing(here.map((id) => order.get(id)));
    const kept = new Set(here.filter((_, index) => still.has(index)));
    return inside.flatMap((id, index) => {
      const group = [];
      if (!kept.has(id)) {
        const to = index ? { after: inside[index - 1] } : { start_of: owner };
        const insert = { do: 'insert', block: toStoredElement(next.get(id)), at: to };
        if (!old.has(id)) group.push(insert);
        else if (others(id)) group.push({ do: 'remove', block: id }, insert);
        else group.push({ do: 'move', block: id, at: to });
        parent.set(id, owner);
      }
      const rest = place(id);
      // A new list or quote comes with the first thing in it, so there is never an empty one.
      if (!old.has(id) && !next.get(id).line) group.push(...rest.shift());
      return group.length ? [group, ...rest] : rest;
    });
  };
  edits.push(...place(null));
  const gone = [...old.keys()].filter((id) => id !== null && !next.has(id));
  const isGone = new Set(gone);
  for (const id of gone) if (!isGone.has(parent.get(id))) does({ do: 'remove', block: id });

  for (const [id, node] of next) {
    const was = old.get(id);
    if (!was || id === null || others(id)) continue;
    if (node.type === 'raw') {
      // The words are all that is written of it here.
      for (const edit of editsOf(node.line.raw, node.line.settings, was.line.settings)) does(edit);
      continue;
    }
    if (node.type === 'list' && node.ordered !== was.ordered) does({ do: 'set', block: id, settings: { ordered: node.ordered } });
    if (node.type === 'heading' && node.line.level !== was.line.level) does({ do: 'set', block: id, settings: { level: node.line.level } });
    if (!node.line) continue;
    if (!isText(node.line)) {
      const settings = changedSettings(node.line, was.line);
      if (Object.keys(settings).length) does({ do: 'set', block: id, settings });
      continue;
    }
    if (node.line.text !== was.line.text) does({ do: 'replace_text', block: id, text: node.line.text, marks: toStored(node.line) });
    else if (!sameMarks(node.line.marks, was.line.marks)) does({ do: 'set_marks', block: id, marks: toStored(node.line) });
  }
  return edits;
}

/** The first edits that turn `from` into `to`, at most `most`, and the page after them. */
export function plan(from, to, most = Infinity) {
  const all = groups(from, to);
  const edits = all.flat();
  if (edits.length <= most) return { edits, page: to };
  let count = 0;
  let size = 0;
  while (size + all[count].length <= most) size += all[count++].length;
  // Not where everything has left a list and the list is still there.
  for (let end = count; end > 0; end -= 1) {
    const some = all.slice(0, end).flat();
    const { page, isWhole } = apply(from, some);
    if (isWhole || end === 1) return { edits: some, page };
  }
  return { edits: all[0], page: apply(from, all[0]).page };
}

/** What the API makes of `edits`. It's for the part of a long list, and for the tests, which compare it with what the
 * server does. `isWhole` is whether no list or quote is empty. */
export function apply(page, edits) {
  const tree = treeOf(page);
  const build = (id) => structuredClone(toStoredElement(tree.get(id), []));
  const nodes = new Map([...tree].map(([id, { inside }]) => [id, { element: id && build(id), inside: [...inside] }]));
  const ownerOf = (id) => [...nodes].find(([, { inside }]) => inside.includes(id))[0];
  const detach = (id) => {
    const { inside } = nodes.get(ownerOf(id));
    inside.splice(inside.indexOf(id), 1);
  };
  const put = (id, at) => {
    const [[how, to]] = Object.entries(at);
    if (how === 'start_of') nodes.get(to).inside.unshift(id);
    else if (how === 'end_of') nodes.get(to).inside.push(id);
    else {
      const { inside } = nodes.get(ownerOf(to));
      inside.splice(inside.indexOf(to) + (how === 'after' ? 1 : 0), 0, id);
    }
  };
  const forget = (id) => {
    nodes.get(id).inside.forEach(forget);
    nodes.delete(id);
  };
  // Those that a part has in it are found there.
  const elementOf = (id) => nodes.get(id)?.element ?? [...nodes.values()].filter(({ element }) => element).flatMap(({ element }) => textsIn(element)).find((one) => one.id === id);
  for (const edit of edits) {
    const props = elementOf(edit.block)?.props;
    if (edit.do === 'insert') {
      nodes.set(edit.block.id, { element: structuredClone(edit.block), inside: [] });
      put(edit.block.id, edit.at);
    } else if (edit.do === 'move') {
      detach(edit.block);
      put(edit.block, edit.at);
    } else if (edit.do === 'remove') {
      detach(edit.block);
      forget(edit.block);
    } else if (edit.do === 'set') {
      Object.assign(props, edit.settings);
    } else {
      if (edit.do === 'replace_text') props.text = edit.text;
      if (edit.marks) props.marks = edit.marks;
    }
  }
  const store = (id) => {
    const { element, inside } = nodes.get(id);
    return inside.length ? { ...element, slots: { default: inside.map(store) } } : element;
  };
  const isWhole = [...nodes.values()].every(({ element, inside }) => inside.length || !/list$|quote$/.test(element?.type));
  return { page: fromStoredPage({ root: nodes.get(null).inside.map(store) }), isWhole };
}

const byId = ({ lines }) => new Map(lines.map((line) => [line.id, line]));

/** What `mine` and `theirs` make together, when both began as `base`. For the same thing, mine is kept: the API does
 * the same, and answers with what was written over. */
export function merge(base, mine, theirs) {
  if (samePage(base, theirs)) return mine;
  if (samePage(base, mine)) return theirs;
  const [was, my, their] = [byId(base), byId(mine), byId(theirs)];
  const pick = (id, same) => {
    const [before, here, there] = [was.get(id), my.get(id), their.get(id)];
    return !there || !before || !same(here, before) ? here : there;
  };
  // Lines that I didn't move, by their order. Everything else of mine goes after the line it follows here.
  const common = mine.lines.filter(({ id }) => was.has(id));
  const order = new Map(base.lines.map(({ id }, index) => [id, index]));
  const still = growing(common.map(({ id }) => order.get(id)));
  const placed = new Set(common.filter((_, index) => still.has(index)).map(({ id }) => id));

  const ids = theirs.lines.map(({ id }) => id).filter((id) => {
    if (my.has(id)) return !was.has(id) ? false : placed.has(id);
    // Gone here: either I took it away, or it's new there.
    return !was.has(id);
  });
  let before = null;
  for (const line of mine.lines) {
    const { id } = line;
    if (!ids.includes(id)) {
      const goneThere = was.has(id) && !their.has(id);
      const unchanged = goneThere && sameLine(line, was.get(id));
      if (unchanged) continue;
      ids.splice(before === null ? 0 : ids.indexOf(before) + 1, 0, id);
    }
    before = id;
  }
  const lines = ids.map((id) => {
    if (!my.has(id)) return their.get(id);
    // What others made of a part, with the words that I wrote in it.
    if (my.get(id).type === 'raw' && their.get(id)?.type === 'raw') {
      const [here, there] = [my.get(id), their.get(id)];
      const mine = Object.entries(changedSettings(here, was.get(id) ?? here)).filter(([text]) => text in there.settings);
      const place = pick(id, samePlace);
      return { ...there, quote: place.quote, lists: place.lists, settings: { ...there.settings, ...Object.fromEntries(mine) } };
    }
    const [kind, place, text] = [pick(id, sameKind), pick(id, samePlace), pick(id, sameText)];
    const settings = kind.type === 'picture' && place.settings && settingsOf(was.get(id), my.get(id), their.get(id));
    if (kind === place && place === text && !settings) return kind;
    const type = typeIn(kind, place);
    return { ...kind, type, level: type === 'heading' ? kind.level : undefined, quote: place.quote, lists: place.lists, text: text.text, marks: text.marks, ...(settings && { settings }) };
  });
  const ordered = { ...base.ordered, ...theirs.ordered };
  for (const [id, value] of Object.entries(mine.ordered)) if (value !== base.ordered[id]) ordered[id] = value;
  return tidy({ lines, ordered });
}

/** What somebody had seen of a page that they have changed from `base` to `mine`. Of what they changed, that is what `seen` says. All the
 * rest is as in `base`: it's theirs as little as before, also when others changed it after it was `seen`. */
export function standsOn(seen, base, mine) {
  const [had, my] = [byId(seen), byId(mine)];
  const lines = base.lines.map((line) => {
    const [old, here] = [had.get(line.id), my.get(line.id)];
    if (!old || (here && sameLine(here, line))) return line;
    if (!here) return old;
    const pick = (same) => (same(here, line) ? line : old);
    const [kind, place, text] = [pick(sameKind), pick(samePlace), pick(sameText)];
    return { ...kind, type: typeIn(kind, place), quote: place.quote, lists: place.lists, text: text.text, marks: text.marks };
  });
  // Somebody else has taken it away, and it's still here because it was changed.
  seen.lines.forEach((line, index) => {
    if (!my.has(line.id) || lines.some(({ id }) => id === line.id)) return;
    const before = seen.lines.slice(0, index).findLast(({ id }) => lines.some((one) => one.id === id));
    lines.splice(before ? lines.findIndex(({ id }) => id === before.id) + 1 : 0, 0, line);
  });
  return tidy({ lines, ordered: { ...seen.ordered, ...base.ordered } });
}

/** The page `now` without the step that made `before` into `after`, which others can have changed since. In a text, only the words of
 * the step go. Null when somebody else has changed the same thing, so that nothing of theirs is taken away. */
export function without(before, after, now) {
  const [was, is, here] = [byId(before), byId(after), byId(now)];
  const texts = new Map();
  for (const id of new Set([...was.keys(), ...is.keys()])) {
    const [old, made, there] = [was.get(id), is.get(id), here.get(id)];
    if (old && made && sameLine(old, made)) continue;
    if (!old) {
      // The step made it, and it goes with everything in it.
      if (there && !(sameText(there, made) && sameSettings(there, made) && sameSettings(made, there))) return null;
      continue;
    }
    if (!made) {
      // The step took it away, and somebody has put it back already.
      if (there && !sameLine(there, old)) return null;
      continue;
    }
    if (!there) return null;
    const isOthers = (same) => !same(old, made) && !same(there, made) && !same(there, old);
    if (isOthers(sameKind) || isOthers(samePlace)) return null;
    const settings = Object.keys({ ...changedSettings(old, made), ...changedSettings(made, old) });
    if (settings.some((name) => ![old, made].some((one) => one.settings?.[name] === there.settings?.[name]))) return null;
    if (!isOthers(sameText)) continue;
    const text = together(made, old, there);
    if (!text) return null;
    texts.set(id, text);
  }
  const page = merge(after, before, now);
  return texts.size ? { ...page, lines: page.lines.map((line) => (texts.has(line.id) ? { ...line, ...texts.get(line.id) } : line)) } : page;
}

/** What two people say about the same picture. Each thing is by itself, as in the API. */
function settingsOf(before, mine, theirs) {
  return theirs?.settings ? { ...theirs.settings, ...changedSettings(mine, before ?? {}) } : mine.settings;
}

/** A line that one person made an item and the other a heading is what its place says. */
function typeIn(kind, place) {
  if (!isText(kind)) return kind.type;
  if (place.lists.length) return 'item';
  return kind.type === 'item' ? 'paragraph' : kind.type;
}

/** The page to save: without pictures that aren't there yet, and without the empty line that is only there to write in. */
export function worthSaving(written, base) {
  const page = finished(written);
  const [only] = page.lines;
  const known = only && base.lines.some(({ id }) => id === only.id);
  return page.lines.length === 1 && only.type === 'paragraph' && !only.quote && isEmpty(only) && !known ? { lines: [], ordered: {} } : page;
}
