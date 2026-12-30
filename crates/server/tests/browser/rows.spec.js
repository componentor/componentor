// What is said about places in the fields of an entry that hold others: `rows.js`, which has no page. The core does the edits of
// `rows.json` to what they're made on, so both mean the same by each of them. `UPDATE_ROWS=1` writes it again.
import { expect, test } from '@playwright/test';
import { readFileSync, writeFileSync } from 'node:fs';
import { differences, editsOf, merge, taking } from '../../resources/dashboard/editor/rows.js';

/** Numbers that are the same each time. */
function dice(seed) {
  let state = seed;
  return (below) => {
    state = (Math.imul(state, 1_103_515_245) + 12_345) >>> 0;
    return Math.floor((state / 2 ** 32) * below);
  };
}

const text = (roll) => 'abcd'[roll(4)].repeat(1 + roll(2));
const rowsOf = (roll, ids, deep) => Array.from({ length: roll(4) }, () => ({
  _id: ids(),
  ...(roll(2) && { name: text(roll) }),
  ...(deep && roll(2) && { rows: rowsOf(roll, ids, deep - 1) }),
})).map((row) => (row.rows?.length === 0 ? { _id: row._id } : row));

/** The lists of rows in these fields, the innermost too. */
const listsIn = (rows) => [rows, ...rows.flatMap((row) => (row.rows ? listsIn(row.rows) : []))];
const tidy = (rows) => rows.map(({ rows: inside, ...row }) => (inside?.length ? { ...row, rows: tidy(inside) } : row));

/** What somebody may do to rows: write, add, remove, sort, and move one from a list to another. */
function change(fields, roll, ids) {
  const next = structuredClone(fields);
  next.rows ??= [];
  for (let times = 1 + roll(3); times > 0; times -= 1) {
    const lists = listsIn(next.rows);
    const list = lists[roll(lists.length)];
    const row = list[roll(list.length || 1)];
    const does = roll(5);
    if (does === 0 || !row) list.splice(roll(list.length + 1), 0, { _id: ids(), name: text(roll) });
    else if (does === 1) row.name = text(roll);
    else if (does === 2) list.splice(list.indexOf(row), 1);
    else {
      list.splice(list.indexOf(row), 1);
      const others = does === 3 ? [list] : listsIn(next.rows);
      const to = others[roll(others.length)];
      to.splice(roll(to.length + 1), 0, row);
    }
  }
  const rows = tidy(next.rows);
  return rows.length ? { rows } : {};
}

test('what differs is all there is between two versions, and nobody’s change is lost', () => {
  for (let seed = 1; seed <= 1000; seed += 1) {
    const roll = dice(seed);
    let count = 0;
    const ids = () => `row${String(count += 1).padStart(7, '0')}`;
    const rows = rowsOf(roll, ids, 2);
    const base = rows.length ? { rows } : {};
    const [mine, theirs] = [change(base, roll, ids), change(base, roll, ids)];
    const about = JSON.stringify({ seed, base, mine, theirs });

    expect(merge(base, mine, base), about).toEqual(mine);
    expect(merge(base, base, theirs), about).toEqual(theirs);
    expect(differences(mine, structuredClone(mine)), about).toEqual([]);

    // No row is there twice, and each new one of both is there.
    const both = merge(base, mine, theirs);
    const idsIn = (fields) => listsIn(fields.rows ?? []).flat().map(({ _id }) => _id);
    const all = idsIn(both);
    expect(new Set(all).size, about).toBe(all.length);
    const had = idsIn(base);
    const removed = [mine, theirs].map((version) => had.filter((id) => !idsIn(version).includes(id)));
    for (const [version, gone] of [[mine, removed[1]], [theirs, removed[0]]]) {
      for (const id of idsIn(version)) if (!gone.length) expect(all, about).toContain(id);
    }
    // What either wrote in a row is there, unless the other one wrote there too.
    const named = (fields) => new Map(listsIn(fields.rows ?? []).flat().map((row) => [row._id, row.name]));
    const [first, second, third, last] = [base, mine, theirs, both].map(named);
    for (const [id, name] of second) if (first.has(id) && name !== first.get(id)) expect(last.get(id), about).toBe(name);
    for (const [id, name] of third) if (first.has(id) && last.has(id) && name !== first.get(id) && second.get(id) === first.get(id)) expect(last.get(id), about).toBe(name);
  }
});

const CASES = new URL('../../../core/src/schema/rows.json', import.meta.url);

test('the edits that are sent make one version into the other', () => {
  const cases = [];
  for (let seed = 1; seed <= 1500; seed += 1) {
    const roll = dice(seed);
    let count = 0;
    const ids = () => `row${String(count += 1).padStart(7, '0')}`;
    const rows = rowsOf(roll, ids, 2);
    const base = rows.length ? { rows } : {};
    const next = change(base, roll, ids);
    const about = JSON.stringify({ seed, base, next });

    // One after the other, as they are saved.
    let now = base;
    const edits = [];
    for (let left = 60; differences(now, next).length; left -= 1) {
      expect(left, about).toBeGreaterThan(0);
      const [one] = differences(now, next);
      edits.push(...editsOf(now, one, next));
      now = taking(now, one, next);
    }
    expect(now, about).toEqual(next);
    // And all of them at once.
    const atOnce = [];
    now = base;
    for (const one of differences(base, next)) {
      atOnce.push(...editsOf(now, one, next));
      now = taking(now, one, next);
    }
    expect(now, about).toEqual(next);
    if (seed <= 150) cases.push({ base, next, edits, atOnce });
  }
  const lines = `[\n${cases.map((one) => JSON.stringify(one)).join(',\n')}\n]\n`;
  if (process.env.UPDATE_ROWS) writeFileSync(CASES, lines);
  expect(readFileSync(CASES, 'utf8')).toBe(lines);
});
