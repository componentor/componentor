// A short round of `slow-drawings.js`: whatever our scale accepts must be on the screen of every browser in time (record
// 0009, "As built"). The drawings are the same each time, so that a change of ours fails here and not somebody else's.
import { rmSync } from 'node:fs';
import { dirname } from 'node:path';
import { test as plain, expect } from '@playwright/test';
import { made, timed } from './slow-drawings.js';

const FIRST = 1;
const COUNT = 300;
/** Each browser shows as many as it can in this time. */
const TIME = 45_000;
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
  test.setTimeout(4 * TIME);
  expect(drawings.length).toBeGreaterThan(COUNT / 2);
  const results = await timed(() => playwright[browserName].launch(), drawings, { until: performance.now() + TIME });
  expect(results.length).toBeGreaterThan(20);
  const slow = results.filter(({ time }) => time === Infinity).map(({ seed, share }) => `npm run slow-drawings -- ${seed} 1 ${browserName}   (${share} of what one may be)`);
  expect(slow).toEqual([]);
});
