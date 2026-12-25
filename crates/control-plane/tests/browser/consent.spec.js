// ga.js: Google Analytics runs only for visitors who say yes, and stops when they change their mind.
import { ACCOUNTS } from './accounts.js';
import { expect, PAGES, sent, test } from './support.js';

const notice = (page) => page.locator('#cookies');
const answer = (page, value) => notice(page).locator(`[data-answer=${value}]`);
const settings = (page) => page.locator('[data-cookie-settings]');
const googleCookies = async (page) =>
  (await page.context().cookies()).map(({ name }) => name).filter((name) => name.startsWith('_ga'));
const tagRuns = (page) => expect(page.locator('html[data-tag=runs]')).toBeAttached();

/** What the page asked of Google: which addresses, and which events. */
const paths = (outside) => outside.map(({ pathname }) => pathname);

test('nothing is asked of Google, and no cookie is set, before an answer', async ({ page, outside }) => {
  for (const path of PAGES) {
    await page.goto(path);
    await expect(notice(page)).toBeVisible();
    await expect(notice(page)).toContainText('Google Analytics');
  }
  expect(outside).toEqual([]);
  expect(await page.context().cookies()).toEqual([]);
});

test('the notice says who asks, how long the cookies last, and where the answer can be changed', async ({ page }) => {
  await page.goto('/');
  for (const text of ['Siglar Development AS', 'Google Analytics', 'up to 2 years', 'Cookie settings']) {
    await expect(notice(page)).toContainText(text);
  }
  await expect(settings(page)).toHaveText('Cookie settings');
});

test('declining is as easy as accepting', async ({ page }) => {
  await page.goto('/');
  const [no, yes] = [await answer(page, 'no').boundingBox(), await answer(page, 'yes').boundingBox()];
  expect(Math.abs(no.width - yes.width)).toBeLessThan(1);
  expect(no.height).toBe(yes.height);
  const look = (button) => button.evaluate((element) => {
    const { color, backgroundColor, borderColor, fontSize, fontWeight } = getComputedStyle(element);
    return { color, backgroundColor, borderColor, fontSize, fontWeight };
  });
  expect(await look(answer(page, 'no'))).toEqual(await look(answer(page, 'yes')));
});

test('after no, nothing is asked of Google, and the question stays away', async ({ page, outside }) => {
  await page.goto('/');
  await answer(page, 'no').press('Enter');
  await expect(notice(page)).toBeHidden();
  for (const path of ['/', '/download']) {
    await page.goto(path);
    await expect(notice(page)).toBeHidden();
  }
  expect(outside).toEqual([]);
  expect(await googleCookies(page)).toEqual([]);
});

test('after yes, visits are counted without anything for advertising', async ({ page, outside }) => {
  await page.goto('/');
  await answer(page, 'yes').click();
  await tagRuns(page);
  await expect(notice(page)).toBeHidden();
  const id = await page.locator('script[data-ga-id]').getAttribute('data-ga-id');
  expect(outside[0].href).toBe(`https://www.googletagmanager.com/gtag/js?id=${id}`);
  const config = await page.evaluate(() => Array.from(dataLayer.find(([command]) => command === 'config')));
  expect(config).toEqual(['config', id, {
    allow_google_signals: false,
    allow_ad_personalization_signals: false,
  }]);

  await page.goto('/download');
  await tagRuns(page);
  await expect(notice(page)).toBeHidden();
});

test('yes can be changed to no, which removes the cookies and stops a running tag', async ({ page, outside }) => {
  await page.goto('/');
  await answer(page, 'yes').click();
  await tagRuns(page);
  await expect.poll(() => paths(outside)).toContain('/g/collect');
  expect(await googleCookies(page)).toEqual(['_ga', '_ga_TEST']);
  expect(await sent(page)).toEqual(['?en=page_view']);
  outside.length = 0;

  await settings(page).click();
  await expect(notice(page)).toBeFocused();
  // The page starts over, which would make the tag send what it saved up.
  await Promise.all([page.waitForEvent('load'), answer(page, 'no').click()]);

  await expect(page.locator('html[data-tag]')).not.toBeAttached();
  await page.goto('/download');
  await expect(notice(page)).toBeHidden();
  expect(outside).toEqual([]);
  expect(await sent(page), 'nothing more').toEqual(['?en=page_view']);
  expect(await googleCookies(page)).toEqual([]);
});

// Shows that the stand-in tag would have sent something above, had it not been stopped.
test('a tag that was not stopped sends what it saved up', async ({ page }) => {
  await page.goto('/');
  await answer(page, 'yes').click();
  await tagRuns(page);
  await page.goto('/download');
  expect(await sent(page)).toEqual(expect.arrayContaining(['?en=user_engagement', '?en=scroll']));
});

test('no can be changed to yes, and the focus returns to where it was', async ({ page, outside }) => {
  await page.goto('/');
  await answer(page, 'no').click();
  await settings(page).click();
  await answer(page, 'yes').click();
  await tagRuns(page);
  await expect(settings(page)).toBeFocused();
  expect(paths(outside)).toContain('/gtag/js');
});

test.describe('an answer counts for 12 months', () => {
  const DAY = 24 * 60 * 60 * 1000;
  const NOW = new Date('2027-01-10T12:00:00Z').getTime();
  /** An answer as this browser would have it, given some days ago. */
  const remember = (page, value) =>
    page.addInitScript((stored) => localStorage.setItem('analytics-consent', stored), value);
  test.beforeEach(({ page }) => page.clock.setFixedTime(NOW));

  test('and then the question comes back', async ({ page }) => {
    await page.goto('/');
    await answer(page, 'no').click();
    await page.clock.setFixedTime(NOW + 364 * DAY);
    await page.reload();
    await expect(settings(page)).toBeVisible();
    await expect(notice(page)).toBeHidden();
    await page.clock.setFixedTime(NOW + 366 * DAY);
    await page.reload();
    await expect(notice(page)).toBeVisible();
  });

  test('a yes that is still good starts Google Analytics', async ({ page }) => {
    await remember(page, `yes ${NOW - 364 * DAY}`);
    await page.goto('/');
    await tagRuns(page);
    await expect(notice(page)).toBeHidden();
  });

  for (const [what, stored] of [
    ['too old', `yes ${NOW - 366 * DAY}`],
    ['from before we kept the time', 'yes'],
    ['from the future', `yes ${NOW + DAY}`],
    ['something else', `maybe ${NOW}`],
  ]) {
    test(`a yes that is ${what} counts as no answer`, async ({ page, context, baseURL, outside }) => {
      await remember(page, stored);
      await context.addCookies([{ name: '_ga', value: 'GA1.1.1.1', url: baseURL }]);
      await page.goto('/');
      await expect(notice(page)).toBeVisible();
      expect(outside).toEqual([]);
      expect(await googleCookies(page), 'left from last time').toEqual([]);
    });
  }
});

test('an answer in one tab counts in the others', async ({ context, page }) => {
  const other = await context.newPage();
  await page.goto('/');
  await other.goto('/download');

  await answer(page, 'yes').click();
  await tagRuns(other);
  await expect(notice(other)).toBeHidden();

  await settings(page).click();
  await answer(page, 'no').click();
  await expect(other.locator('html[data-tag]')).not.toBeAttached();
  await expect(notice(other)).toBeHidden();
  await expect.poll(() => googleCookies(page)).toEqual([]);
});

test.describe('with Global Privacy Control', () => {
  test.beforeEach(({ context }) => context.addInitScript(() => {
    Object.defineProperty(Navigator.prototype, 'globalPrivacyControl', { get: () => true, configurable: true });
  }));

  test('the browser has already said no, whatever was answered before', async ({ page, outside }) => {
    await page.addInitScript(() => localStorage.setItem('analytics-consent', `yes ${Date.now()}`));
    await page.goto('/');
    await expect(settings(page)).toBeVisible();
    await expect(notice(page)).toBeHidden();

    await settings(page).click();
    await expect(notice(page)).toContainText('Global Privacy Control');
    await expect(answer(page, 'yes')).toBeHidden();
    await answer(page, 'close').click();
    await expect(notice(page)).toBeHidden();
    expect(outside).toEqual([]);
  });
});

test.describe('without an ID for Google Analytics', () => {
  test.use(ACCOUNTS);

  test('nothing is asked and nothing is sent, also after an earlier yes', async ({ page, outside }) => {
    await page.addInitScript(() => localStorage.setItem('analytics-consent', `yes ${Date.now()}`));
    for (const path of PAGES) {
      await page.goto(path, { waitUntil: 'networkidle' });
      await expect(notice(page)).toHaveCount(0);
      await expect(settings(page)).toHaveCount(0);
      expect(await page.evaluate(() => 'gtag' in window || 'dataLayer' in window)).toBe(false);
    }
    expect(outside).toEqual([]);
    expect(await googleCookies(page)).toEqual([]);
  });
});
