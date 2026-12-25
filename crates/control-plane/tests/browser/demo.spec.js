// site.js: the demo at the top of the front page. The tests hold the clock, so they are exact and
// don't wait.
import { expect, test, WITH_MOTION } from './support.js';

test.use(WITH_MOTION);

const stage = (page) => page.locator('[data-stage]');
const play = (page) => page.locator('[data-play]');
const undo = (page) => page.locator('[data-undo]');

/** The steps that have happened, in the order they happen in. */
const STEPS = ['is-asked', 'is-opened', 'is-changed-hours', 'is-noticed', 'is-logged', 'is-pressing', 'is-undone'];
const WAITS = [900, 1600, 900, 1200, 1000, 3600, 900];
const DONE = STEPS.slice(0, 5);
const steps = (page) => stage(page).evaluate((element, all) => all.filter((name) => element.classList.contains(name)), STEPS);

async function open(page) {
  await page.clock.install({ time: new Date('2026-12-22T12:00:00') });
  await page.goto('/');
  await page.clock.pauseAt(new Date('2026-12-22T13:00:00'));
  // Wherever that left the demo, start from its first step.
  await stage(page).scrollIntoViewIfNeeded();
  await expect(stage(page)).toHaveClass(/is-near/);
  for (let i = 0; i < 70 && (await steps(page)).length > 0; i++) await page.clock.runFor(300);
  expect(await steps(page)).toEqual([]);
}

/** Longer than the whole demo takes, with the wait before it starts over. */
const LONG = 2 * WAITS.reduce((sum, wait) => sum + wait) + 1_000;

/** Run until the next step has just happened, at most `within` ago. No two steps are that close. */
async function nextStep(page, within = 300) {
  const before = await steps(page);
  for (let time = 0; time < 6_000; time += within) {
    await page.clock.runFor(within);
    if ((await steps(page)).length !== before.length) return;
  }
  throw new Error(`nothing happened after ${before.at(-1)}`);
}

test('it plays step by step, and starts over', async ({ page }) => {
  await open(page);
  for (const [index] of STEPS.entries()) {
    await nextStep(page);
    expect(await steps(page)).toEqual(STEPS.slice(0, index + 1));
  }
  await nextStep(page);
  expect(await steps(page)).toEqual([]);
});

test('pause holds it, and play goes on with the wait that was left', async ({ page }) => {
  await open(page);
  await nextStep(page, 100);
  await page.clock.runFor(WAITS[1] - 600);
  await play(page).press('Enter');
  await expect(page.locator('html')).toHaveClass(/is-paused/);
  await expect(play(page).getByText('Play')).toBeVisible();
  await page.clock.runFor(LONG);
  expect(await steps(page)).toEqual(['is-asked']);

  await play(page).press('Enter');
  await expect(page.locator('html')).not.toHaveClass(/is-paused/);
  await page.clock.runFor(300);
  expect(await steps(page), 'not yet').toEqual(['is-asked']);
  await page.clock.runFor(400);
  expect(await steps(page), 'not a whole wait again').toEqual(['is-asked', 'is-opened']);
});

test('undo takes the changes back, and again puts them back', async ({ page }) => {
  await open(page);
  const says = (text) => expect(stage(page).locator('[data-status]').getByText(text)).toBeVisible();
  await nextStep(page);
  await expect(stage(page).locator('[data-status]')).not.toHaveAttribute('aria-live');

  await undo(page).click();
  expect(await steps(page)).toEqual([...DONE, 'is-undone']);
  await expect(stage(page).locator('[data-status]')).toHaveAttribute('aria-live', 'polite');
  await page.clock.runFor(1_000);
  await says('Both changes undone');

  await undo(page).click();
  expect(await steps(page)).toEqual(DONE);
  await page.clock.runFor(1_000);
  await says('Two changes made');

  await page.clock.runFor(LONG);
  expect(await steps(page), 'the visitor is in charge now').toEqual(DONE);
  await play(page).click();
  await page.clock.runFor(700);
  expect(await steps(page), 'play goes on from there').toEqual([...DONE, 'is-pressing']);
});

test('it rests out of sight, and in a hidden tab', async ({ page }) => {
  await open(page);
  await nextStep(page);
  await page.evaluate(() => scrollTo({ top: document.documentElement.scrollHeight, behavior: 'instant' }));
  await expect(stage(page)).not.toHaveClass(/is-near/);
  await page.clock.runFor(LONG);
  expect(await steps(page)).toEqual(['is-asked']);

  await page.evaluate(() => scrollTo({ top: 0, behavior: 'instant' }));
  await expect(stage(page)).toHaveClass(/is-near/);
  await nextStep(page);
  expect(await steps(page)).toEqual(['is-asked', 'is-opened']);

  await page.evaluate(() => {
    Object.defineProperty(document, 'hidden', { get: () => true, configurable: true });
    document.dispatchEvent(new Event('visibilitychange'));
  });
  await page.clock.runFor(LONG);
  expect(await steps(page)).toEqual(['is-asked', 'is-opened']);
});

test('with reduced motion it stands still, finished, and undo still works', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.clock.install();
  await page.goto('/');
  await expect(stage(page)).toHaveClass(/is-near/);
  await page.clock.runFor(LONG);
  expect(await steps(page)).toEqual(DONE);
  await expect(play(page)).toBeHidden();
  await undo(page).click();
  expect(await steps(page)).toEqual([...DONE, 'is-undone']);
});

test('it stops when the visitor asks for reduced motion while it plays', async ({ page }) => {
  await open(page);
  await nextStep(page);
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await expect.poll(() => steps(page)).toEqual(DONE);
  await page.clock.runFor(LONG);
  expect(await steps(page)).toEqual(DONE);
});
