// Values that are inside others: in a group, or in the rows of a repeater, flexible content or a gallery. Every row has an id
// and keeps it wherever it goes, so what two people do in different places of the same field is kept. The core has the same in
// `schema/rows.rs`, and `rows.spec.js` compares the two.
//
// A place is a field with what is inside it, such as `address.street` or `ingredients.#k3v9x2m7qa.grams`. Nothing here changes
// what it's given.

import { merge as mergePages, standsOn } from './changes.js';
import { fromStoredText, TEXT, toStoredText } from './page.js';

/** What a row says its id under. No field can be called that. */
export const ID = '_id';

/** The same value with what is in it in one order, whoever wrote it down: the site, the core in the browser, or a database. */
export const sorted = (value) => {
  if (Array.isArray(value)) return value.map(sorted);
  return value && typeof value === 'object' ? Object.fromEntries(Object.keys(value).sort().map((key) => [key, sorted(value[key])])) : value;
};
export const same = (one, other) => one === other || JSON.stringify(sorted(one ?? null)) === JSON.stringify(sorted(other ?? null));

const isObject = (value) => Boolean(value) && typeof value === 'object' && !Array.isArray(value);
const LETTERS = 'abcdefghijklmnopqrstuvwxyz0123456789';
/** A new id, as the site makes one. */
export const newId = () => [...crypto.getRandomValues(new Uint8Array(10))].map((byte, index) => LETTERS[byte % (index ? 36 : 26)]).join('');

/** Whether an object is one thing: a text with formatting, a link, or a picture with what is said about it. */
function isWhole(value) {
  if (Array.isArray(value[TEXT])) return true;
  const only = (...known) => Object.keys(value).every((key) => key === ID || known.includes(key));
  return (/^[\da-f]{8}(-[\da-f]{4}){3}-[\da-f]{12}$/i.test(value.picture) && only('picture', 'description', 'decorative', 'only_shared'))
    || (typeof value.url === 'string' && only('url', 'text', 'new_tab'));
}
const isGroup = (value) => value == null || (isObject(value) && !isWhole(value));
const isRows = (value) => value == null || (Array.isArray(value) && value.length > 0 && value.every((row) => typeof row?.[ID] === 'string'));

export const split = (place) => {
  const at = place.lastIndexOf('.');
  return at < 0 ? ['', place] : [place.slice(0, at), place.slice(at + 1)];
};
const step = (value, name) => (name.startsWith('#') ? (Array.isArray(value) ? value.find((row) => row?.[ID] === name.slice(1)) : undefined)
  : isObject(value) ? value[name] : undefined);
/** The value at a place. */
export const at = (fields, place) => place.split('.').reduce(step, fields);
export const isRow = (place) => split(place)[1].startsWith('#');

function* rowsIn(value, place) {
  if (Array.isArray(value)) {
    for (const row of value) {
      if (typeof row?.[ID] !== 'string') continue;
      const own = `${place}.#${row[ID]}`;
      yield [row[ID], own];
      yield* rowsIn(row, own);
    }
  } else if (isObject(value)) for (const [name, inside] of Object.entries(value)) yield* rowsIn(inside, place ? `${place}.${name}` : name);
}

/** A place as it is now: a row that is somewhere else in the same field by now is found there. Undefined when it's gone. */
export function now(fields, place) {
  let found = '';
  for (const name of place.split('.')) {
    const next = found ? `${found}.${name}` : name;
    if (!name.startsWith('#') || at(fields, next)) {
      found = next;
      continue;
    }
    const [field] = place.split('.');
    const all = [...rowsIn(fields[field], field)].filter(([id]) => id === name.slice(1));
    if (all.length !== 1) return undefined;
    [[, found]] = all;
  }
  return found;
}

const isEmpty = (value) => value == null || (Array.isArray(value) ? !value.length : isObject(value) && !Object.keys(value).length);

/** `value` with `inside` at the end of `path`, or without anything there. What becomes empty goes, but a row stays. */
function put(value, [name, ...rest], inside) {
  if (name === undefined) return inside;
  if (name.startsWith('#')) {
    if (!Array.isArray(value)) return value;
    return value.flatMap((row) => {
      if (row[ID] !== name.slice(1)) return [row];
      const next = put(row, rest, inside);
      return next == null ? [] : [next];
    });
  }
  const { [name]: was, ...others } = isObject(value) ? value : {};
  const next = put(was, rest, inside);
  return isEmpty(next) ? others : { ...value, [name]: next };
}

/** `fields` with another value at a place. Nothing changes when the row that it's in is gone. */
export const withValue = (fields, place, value) => put(fields, place.split('.'), value ?? null);

/** Whether the rows that a place is in are there. */
const canHold = (fields, place) => {
  const around = place.split('.').slice(0, -1);
  const row = around.findLastIndex((name) => name.startsWith('#'));
  return row < 0 || Boolean(at(fields, around.slice(0, row + 1).join('.')));
};

/** `fields` with a row in the list at `list`, after the row with the id `after`, or first. */
export function withRow(fields, list, row, after = null) {
  if (!canHold(fields, `${list}.#`)) return fields;
  const rows = [...(at(fields, list) ?? [])];
  rows.splice(rows.findIndex((one) => one[ID] === after) + 1, 0, row);
  return withValue(fields, list, rows);
}

const idsAt = (fields, place) => (at(fields, place) ?? []).map((row) => row[ID]);
/** The row in `list` that comes before the one with this `id`, of those that are in `here` too. */
const before = (list, id, here) => list.slice(0, list.indexOf(id)).findLast((one) => here.includes(one)) ?? null;
const common = (one, other) => one.filter((id) => other.includes(id));

/** A value without the rows in it that `isElsewhere` says. */
const without = (value, isElsewhere) => {
  if (Array.isArray(value)) return isRows(value) ? value.filter((row) => !isElsewhere(row[ID])).map((row) => without(row, isElsewhere)) : value;
  if (!isObject(value) || isWhole(value)) return value;
  return Object.fromEntries(Object.entries(value).map(([name, inside]) => [name, without(inside, isElsewhere)]).filter(([name, inside]) => inside === value[name] || !isEmpty(inside)));
};

/** Every row in `fields` by its id: itself, its `place`, the `list` that it's in, and that same list as `holder`: the id of the row around
 * it and the way from there, which stays the same when that one moves. `owner` is the id of that row, or empty. */
function index(fields) {
  const all = new Map();
  const walk = (value, place, owner, way) => {
    if (isRows(value)) {
      for (const row of value ?? []) {
        const own = `${place}.#${row[ID]}`;
        all.set(row[ID], { row, place: own, list: place, owner, holder: `${owner}:${way}` });
        walk(row, own, row[ID], '');
      }
    } else if (isObject(value) && !isWhole(value)) {
      const under = (around, name) => (around ? `${around}.${name}` : name);
      for (const [name, inside] of Object.entries(value)) walk(inside, under(place, name), owner, under(way, name));
    }
  };
  walk(fields, '', '', '');
  return all;
}

/** Everything that differs between two versions, each at the innermost place that both have: `{ place }`, `{ place, isOrder }` for the
 * order of rows, and `{ place, from }` for a row that was somewhere else in the same field. The places are those of the second
 * version, but for what is only in the first. In this order each of them can be done after the ones before it. */
export function differences(was, now) {
  const [had, has] = [index(was), index(now)];
  const [placed, inside, orders] = [[], [], []];
  const inRow = (row, place) => {
    const old = had.get(row[ID]);
    if (!old || old.place.split('.')[0] !== place.split('.')[0]) {
      placed.push({ place });
      rowsInside(row, place);
      return;
    }
    if (old.holder !== has.get(row[ID]).holder) placed.push({ place, from: old.place });
    if (old.row.layout === row.layout && !isWhole(old.row) && !isWhole(row)) inObjects(old.row, row, place);
    else if (!same(old.row, row)) inside.push({ place });
  };
  // In a new row, only what was there before is something by itself.
  const rowsInside = (row, place) => {
    for (const [name, value] of Object.entries(row)) {
      const own = `${place}.${name}`;
      if (isObject(value) && !isWhole(value)) rowsInside(value, own);
      else if (Array.isArray(value) && isRows(value)) for (const one of value) had.has(one[ID]) ? inRow(one, `${own}.#${one[ID]}`) : rowsInside(one, `${own}.#${one[ID]}`);
    }
  };
  const inObjects = (one, other, place) => {
    for (const name of new Set([...Object.keys(one ?? {}), ...Object.keys(other ?? {})])) {
      if (name === ID) continue;
      const [old, next, own] = [one?.[name], other?.[name], place ? `${place}.${name}` : name];
      if (isRows(old) && isRows(next)) {
        for (const row of next ?? []) inRow(row, `${own}.#${row[ID]}`);
        const [first, second] = [old, next].map((rows) => (rows ?? []).map((row) => row[ID]));
        if (!same(common(first, second), common(second, first))) orders.push({ place: own, isOrder: true });
      } else if (same(old, next)) continue;
      else if (isGroup(old) && isGroup(next)) inObjects(old, next, own);
      else inside.push({ place: own });
    }
  };
  inObjects(was, now, '');
  const removed = [...had].filter(([id, { owner }]) => !has.has(id) && (!owner || has.has(owner))).map(([, { place }]) => ({ place }));
  return [...placed, ...inside, ...removed, ...orders];
}

/** What `fields` says about something that can differ. */
export const saysOf = (fields, { place, isOrder }) => (isOrder ? idsAt(fields, place) : at(fields, place) ?? null);

/** `fields` with one of the `differences` as `other` has it. */
export function taking(fields, { place, isOrder, from }, other) {
  const there = now(fields, place) ?? place;
  if (isOrder) {
    const wanted = common(idsAt(other, place), idsAt(fields, there));
    const rows = at(fields, there) ?? [];
    const byId = new Map(rows.map((row) => [row[ID], row]));
    const next = wanted.values();
    return withValue(fields, there, rows.map((row) => (wanted.includes(row[ID]) ? byId.get(next.next().value) : row)));
  }
  const theirs = at(other, place);
  if (!from && (!isRow(place) || theirs === undefined || at(fields, there))) return withValue(fields, there, theirs);
  const [list, name] = split(place);
  // One that is moved keeps what is in it here. In a new one, the rows that are here already come when they are moved.
  const known = from ? null : index(fields);
  const row = from ? at(fields, there) : without(theirs, (id) => known.has(id));
  if (!row) return fields;
  const rest = from ? withValue(fields, there, null) : fields;
  const to = now(rest, list) ?? list;
  return withRow(rest, to, row, before(idsAt(other, list), name.slice(1), idsAt(rest, to)));
}

/** What a row, or the entry, says itself, by its places: without the rows in it. */
function ownOf(value) {
  if (isWhole(value)) return { '': value };
  const own = {};
  const walk = (inside, place) => {
    if (inside == null || (Array.isArray(inside) && isRows(inside))) return;
    if (isObject(inside) && !isWhole(inside) && !isEmpty(inside)) for (const [name, one] of Object.entries(inside)) walk(one, `${place}${place && '.'}${name}`);
    else if (place) own[place] = inside;
  };
  walk(value, '');
  return own;
}

/**
 * What two made of the same fields. For the same place, mine is kept. A row is where whoever moved it put it, with what both wrote
 * in it. When one took a row away and the other wrote in it, or in a row inside it, it's there with everything that was in it.
 */
export function merge(base, mine, theirs) {
  const [had, here, there] = [base, mine, theirs].map(index);
  const isNews = (id, one) => !had.has(id) || !same(ownOf(one.get(id).row), ownOf(had.get(id).row));

  /** The rows that stay, each with the version that says where it is. */
  const stays = new Map();
  for (const id of new Set([...there.keys(), ...here.keys()])) {
    if (here.has(id) && there.has(id)) stays.set(id, here.get(id).holder === had.get(id)?.holder ? there : here);
  }
  // It comes back with the outermost one around it that was taken away.
  const bringBack = (id, version, other) => {
    let outermost = id;
    for (let around = id; around; around = version.get(around).owner) if (!other.has(around) && had.has(around)) outermost = around;
    const { place } = version.get(outermost);
    for (const [one, { place: own }] of version) if ((own === place || own.startsWith(`${place}.`)) && !stays.has(one)) stays.set(one, version);
  };
  for (const [version, other] of [[here, there], [there, here]]) {
    for (const id of version.keys()) if (!other.has(id) && isNews(id, version)) bringBack(id, version, other);
  }
  // Each has to be in something that is there, and nothing can be in itself.
  for (let isSettled = false; !isSettled;) {
    isSettled = true;
    for (const [id, version] of stays) {
      const { owner } = version.get(id);
      if (owner && !stays.has(owner)) {
        bringBack(owner, version, version === here ? there : here);
        isSettled = false;
      }
      const around = [id];
      for (let one = owner; one && !around.includes(one); one = stays.get(one)?.get(one).owner) around.push(one);
      const last = around.at(-1);
      const isRound = stays.get(last)?.get(last).owner && around.includes(stays.get(last).get(last).owner);
      if (!isRound) continue;
      for (const one of around.slice(around.indexOf(stays.get(last).get(last).owner))) if (there.has(one)) stays.set(one, there);
      isSettled = false;
    }
  }

  const together = (was, one, other) => {
    if (!one || !other) return ownOf(one ?? other);
    const [old, my, their] = [was ?? {}, one, other].map(ownOf);
    if ('' in my || '' in their || my.layout !== old.layout) return same(my, old) ? their : my;
    const all = { ...their };
    for (const place of new Set([...Object.keys(old), ...Object.keys(my)])) {
      if (same(old[place], my[place])) continue;
      const [is, theirs] = [my[place], their[place]];
      if (is?.[TEXT] && theirs?.[TEXT] && !same(old[place], theirs)) all[place] = textsTogether(old[place], is, theirs);
      else if (place in my) all[place] = is;
      else delete all[place];
    }
    return all;
  };
  const lists = new Map();
  for (const [id, version] of stays) {
    const { holder } = version.get(id);
    if (!lists.has(holder)) lists.set(holder, new Set());
    lists.get(holder).add(id);
  }
  const listIn = (version, holder) => [...version].filter(([, one]) => one.holder === holder).map(([id]) => id);
  const inOrder = (holder, ids) => {
    const [first, my, their] = [had, here, there].map((version) => listIn(version, holder));
    let all = their.filter((id) => ids.has(id));
    if (!same(common(first, my), common(my, first))) {
      const wanted = common(my, all).values();
      all = all.map((id) => (my.includes(id) ? wanted.next().value : id));
    }
    for (const id of my) {
      if (!ids.has(id) || all.includes(id)) continue;
      const after = before(my, id, all);
      all.splice(after === null ? 0 : all.indexOf(after) + 1, 0, id);
    }
    return all;
  };
  const build = (id, own) => {
    if ('' in own) return own[''];
    const value = {};
    const set = (place, inside) => {
      const names = place.split('.');
      const holder = names.slice(0, -1).reduce((around, name) => (around[name] = isObject(around[name]) ? around[name] : {}), value);
      holder[names.at(-1)] = inside;
    };
    for (const [place, inside] of Object.entries(own)) set(place, inside);
    for (const [holder, ids] of lists) {
      if (holder.slice(0, holder.indexOf(':')) !== id) continue;
      set(holder.slice(holder.indexOf(':') + 1), inOrder(holder, ids).map((one) => build(one, together(had.get(one)?.row, here.get(one)?.row, there.get(one)?.row))));
    }
    return value;
  };
  return build('', together(base, mine, theirs));
}

/** What two wrote in the same text with formatting. */
function textsTogether(was, mine, theirs) {
  return toStoredText(mergePages(...[was, mine, theirs].map(fromStoredText)));
}

/** What was `seen` of a field that somebody has changed from `base` to `mine`. A text with formatting is one value and has many paragraphs,
 * so each of them is by itself, as those of a page are. Without this, what others wrote in the next one would look like theirs. */
export function seenOf(seen, base, mine) {
  const all = [seen, base, mine];
  return all.some((value) => value?.[TEXT]) && all.every((value) => value == null || value[TEXT]) ? toStoredText(standsOn(...all.map(fromStoredText))) : seen;
}

/** The places in `list` that form the longest run of growing numbers: what can stay where it is. */
export function growing(list) {
  const ends = [];
  const earlier = [];
  list.forEach((number, index) => {
    let end = ends.findIndex((one) => list[one] >= number);
    if (end < 0) end = ends.length;
    earlier[index] = ends[end - 1];
    ends[end] = index;
  });
  const found = new Set();
  for (let index = ends.at(-1); index !== undefined; index = earlier[index]) found.add(index);
  return found;
}

/** The edits for the API that make one of the `differences` so, in `base`. */
export function editsOf(base, one, next) {
  const { place, isOrder, from } = one;
  if (isOrder) {
    const [was, is] = [idsAt(base, now(base, place)), idsAt(taking(base, one, next), now(base, place))];
    const still = growing(is.map((id) => was.indexOf(id)));
    return is.flatMap((id, index) => (still.has(index) ? [] : [{ do: 'move_row', row: `${place}.#${id}`, at: index ? { after: `${place}.#${is[index - 1]}` } : { start_of: place } }]));
  }
  const value = at(next, place);
  if (!from && (!isRow(place) || (at(base, place) && value))) return [{ do: 'set_field', field: place, value: value ?? null }];
  if (!value) return [{ do: 'remove_row', row: place }];
  const [list, name] = split(place);
  const after = before(idsAt(next, list), name.slice(1), idsAt(base, now(base, list) ?? list));
  const to = after ? { after: `${list}.#${after}` } : { start_of: list };
  if (from) return [{ do: 'move_row', row: from, at: to }];
  const known = index(base);
  return [{ do: 'add_row', row: without(value, (id) => known.has(id)), at: to }];
}

/** A copy of a row, with ids of its own in it. */
export function copyOf(value, isInside = false) {
  if (Array.isArray(value)) return value.map((one) => copyOf(one, true));
  if (!isObject(value)) return value;
  const copy = Object.fromEntries(Object.entries(value).map(([name, inside]) => [name, copyOf(inside, true)]));
  return ID in value || !isInside ? { ...copy, [ID]: newId() } : copy;
}
