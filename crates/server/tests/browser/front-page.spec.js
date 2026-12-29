// A page becomes the front page of the site: where it's built, in the list of pages and in the settings (record 0017).
import { api, element, go, on } from './building.js';
import { frontPort } from './servers.js';
import { check, expect, heading, join, notice, PHONE, press, test } from './support.js';

const root = [element('heading', { text: 'Bread from Bergen', level: 1 }), element('paragraph', { text: 'We bake every morning.' })];
const publish = async (page, id) => api(page, 'POST', `/entries/${id}/publish`, { version: (await api(page, 'GET', `/entries/${id}`)).version });
const settings = (page) => page.locator('.build-page');
const row = (page, title) => page.getByRole('row').filter({ hasText: title });
const more = async (page, title, name) => {
  await page.getByRole('button', { name: `More for ${title}` }).click();
  await page.locator('.menu:popover-open').getByText(name, { exact: true }).click();
};
const seen = (page, path = '/') => page.evaluate(async (path) => {
  const answer = await fetch(path);
  return { path: new URL(answer.url).pathname, text: await answer.text() };
}, path);

// The site goes from no page to several, so these go one after another.
test.use({ baseURL: async ({}, use, info) => use(`http://localhost:${frontPort(info)}`) });
test.describe.configure({ mode: 'serial' });

test('the first page that is published is offered as the front page, and one press makes it that', async ({ page, browserName }, info) => {
  await join(page, browserName, 'administrator', 'Kari Baker', frontPort(info));
  const { id } = await api(page, 'POST', '/content/page', { title: '', content: { root } });
  await go(page, id);
  const it = on(page, id);
  const offer = page.locator('.front-offer');
  await expect(offer).toHaveCount(0);
  await expect(settings(page)).toContainText('Once it’s published, you can use it as the front page.');
  // First what is missing, and then the offer.
  await page.locator('[data-do="publish"]').click();
  await expect(page.locator('c-toasts')).toContainText('It needs a title');
  await expect(offer).toHaveCount(0);
  await expect(page.locator('.build-title')).toBeFocused();
  await page.keyboard.type('Welcome');
  await page.locator('[data-do="publish"]').click();
  await expect(offer).toContainText('Should “Welcome” be the front page?');
  await check(page, 'front-offer');
  await page.setViewportSize({ width: 1440, height: 900 });
  // What is written meanwhile stays: the page isn't loaded again.
  await page.evaluate(() => { window.isTheSame = true; });
  await offer.getByRole('button', { name: 'Use as the front page' }).click();
  await expect(page.locator('c-toasts')).toContainText('This is the front page now.');
  await expect(offer).toHaveCount(0);
  await expect(settings(page)).toContainText('This is the front page');
  expect(await page.evaluate(() => window.isTheSame)).toBe(true);
  expect((await seen(page)).text).toContain('Bread from Bergen');
  const { slug } = await api(page, 'GET', `/entries/${it.id}`);
  expect((await seen(page, `/${slug}`)).path).toBe('/');
  await check(page, 'front-builder', { widths: [1440] });

  await page.setViewportSize(PHONE);
  await page.locator('.build-bar').getByRole('button', { name: 'Settings' }).click();
  await expect(settings(page).getByRole('button', { name: 'Show the newest posts instead' })).toBeVisible();
  await check(page, 'front-builder', { widths: [PHONE.width] });
  // And back, and once more, from here.
  await settings(page).getByRole('button', { name: 'Show the newest posts instead' }).click();
  await expect(settings(page).getByRole('button', { name: 'Use as the front page' })).toBeVisible();
  expect((await seen(page)).text).not.toContain('Bread from Bergen');
  await settings(page).getByRole('button', { name: 'Use as the front page' }).press('Enter');
  await expect(settings(page).getByRole('button', { name: 'Show the newest posts instead' })).toBeVisible();
});

test('the list of pages shows which one it is, and nobody takes it away without knowing', async ({ page, browserName }, info) => {
  await join(page, browserName, 'administrator', 'Kari Baker', frontPort(info));
  const about = await api(page, 'POST', '/content/page', { title: 'About us', content: { root } });
  await publish(page, about.id);
  await page.goto('/dashboard/content/page');
  await expect(row(page, 'Welcome').locator('.front-tag')).toBeVisible();
  await expect(row(page, 'About us').locator('.front-tag')).toHaveCount(0);
  await page.getByRole('button', { name: 'More for About us' }).click();
  await expect(page.locator('.menu:popover-open')).toContainText('Use as the front page');
  await check(page, 'front-list');
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto('/dashboard/content/page');
  await more(page, 'About us', 'Use as the front page');
  await notice(page).toContainText('This is the front page now.');
  await expect(row(page, 'About us').locator('.front-tag')).toBeVisible();
  await expect(row(page, 'Welcome').locator('.front-tag')).toHaveCount(0);

  await more(page, 'About us', 'Move to trash');
  await heading(page, 'Move the front page to the trash?');
  await expect(page.locator('main')).toContainText('Visitors will see the newest posts');
  await check(page, 'front-ask');
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.getByRole('link', { name: 'Cancel' }).click();
  await expect(row(page, 'About us').locator('.front-tag')).toBeVisible();
  // The same where it's built.
  await go(page, about.id);
  await on(page, about.id).saved();
  await page.getByRole('button', { name: 'More about the page' }).click();
  await page.locator('.menu:popover-open').getByText('Take off the site', { exact: true }).click();
  await heading(page, 'Take the front page off the site?');
  await press(page, 'Take off the site');
  await expect(page.locator('c-builder[data-ready]')).toBeAttached();
  await expect(settings(page)).toContainText('The front page isn’t published');
  expect((await seen(page)).text).not.toContain('Bread from Bergen');
});

test('the settings say what the front page shows, by keyboard and without scripts', async ({ page, browser, browserName, baseURL }, info) => {
  await join(page, browserName, 'administrator', 'Kari Baker', frontPort(info));
  const post = await api(page, 'POST', '/content/post', { title: 'Rye' });
  await publish(page, post.id);
  await page.goto('/dashboard/settings/front-page');
  await notice(page).toHaveCount(0);
  await expect(page.locator('main')).toContainText('The front page isn’t published');
  await page.getByLabel('Choose a page').selectOption({ label: 'Welcome' });
  await page.getByRole('button', { name: 'Save' }).press('Enter');
  await notice(page).toContainText('This is the front page now.');
  await expect(page.getByRole('radio', { name: 'A page' })).toBeChecked();
  await expect(page.locator('main')).toContainText('/post');
  await check(page, 'front-settings');
  const list = await seen(page, '/post');
  expect([list.path, list.text.includes('Rye')]).toEqual(['/post', true]);

  const plain = await browser.newContext({ baseURL, javaScriptEnabled: false, storageState: await page.context().storageState() });
  const quiet = await plain.newPage();
  await quiet.goto('/dashboard/settings/front-page');
  await quiet.getByRole('radio', { name: /^The newest posts/ }).check();
  await press(quiet, 'Save');
  await notice(quiet).toContainText('The front page shows the newest posts now.');
  await quiet.goto('/');
  await expect(quiet.locator('main')).toContainText('Rye');
  await plain.close();
});
