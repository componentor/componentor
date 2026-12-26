// A short round of `slow-drawings.js`: whatever our scale accepts must be on the screen of every browser in time (record
// 0009, "As built"). The drawings are the same each time, so that a change of ours fails here and not somebody else's.
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { test as plain, expect } from '@playwright/test';
import { made, SLOW, timed } from './slow-drawings.js';

const FIRST = 1;
const COUNT = 300;
/** Each browser shows this many, however busy the computer is. */
const LEAST = 30;
/** Then it goes on for as long as this from the start. */
const TIME = 45_000;
/** Long enough for each of those to be slow each time it's tried, so that a drawing fails here and never the clock. */
const LONGEST = TIME + LEAST * 4 * SLOW;
/** The first one builds the program that makes them. */
const BUILD = 10 * 60_000;

const test = plain.extend({
  drawings: [async ({}, use) => {
    const drawings = made(FIRST, COUNT);
    await use(drawings);
    if (drawings.length) rmSync(dirname(drawings[0].file), { recursive: true });
  }, { scope: 'worker', timeout: BUILD }],
});

test('random drawings that are accepted are drawn in time', async ({ drawings, playwright, browserName }) => {
  test.setTimeout(LONGEST);
  expect(drawings.length).toBeGreaterThan(COUNT / 2);
  const results = await timed(() => playwright[browserName].launch(), drawings, { least: LEAST, until: performance.now() + TIME });
  expect(results.length).toBeGreaterThanOrEqual(LEAST);
  const slow = results.filter(({ time }) => time === Infinity).map(({ seed, share, empty }) => `npm run slow-drawings -- ${seed} 1 ${browserName}   (${share} of what one may be, and an empty one took ${Math.round(empty)} ms)`);
  expect(slow).toEqual([]);
});

// It's far more than our scale accepts, and nothing of it is seen in the end. A computer with other work only takes longer.
test('a drawing that takes long is found, also when its picture is plain', async ({ playwright, browserName }) => {
  // Only for the browser to come up, twice.
  test.setTimeout(LONGEST);
  const folder = mkdtempSync(join(tmpdir(), 'componentor-heavy-'));
  try {
    const colors = Array.from({ length: 32 }, (_, at) => `<stop offset="${at / 32}" stop-color="hsl(${at * 77} 90% 50% / .8)"/>`).join('');
    const file = join(folder, 'heavy.svg');
    writeFileSync(file, `<svg xmlns="http://www.w3.org/2000/svg" width="900" height="900" viewBox="0 0 900 900">
      <radialGradient id="a" spreadMethod="repeat" gradientTransform="scale(.2) rotate(9)">${colors}</radialGradient>
      ${'<rect width="900" height="900" fill="url(#a)"/>'.repeat(100)}<rect width="900" height="900"/></svg>`);
    const [{ time }] = await timed(() => playwright[browserName].launch(), [{ seed: 'heavy', file }], { slow: 1_000, tries: 1 });
    expect(time).toBe(Infinity);
  } finally {
    rmSync(folder, { recursive: true });
  }
});
