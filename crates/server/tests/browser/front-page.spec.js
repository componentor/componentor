// A page becomes the front page of the site: where it's built, in the list of pages and in the settings (record 0017).
import { api, element, go, letters, on } from './building.js';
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
  const { id } = await api(page, 'POST', '/content/page', { title: '', content: { root: [element('paragraph', { text: 'Bread from Bergen' })] } });
  await go(page, id);
  const it = on(page, id);
  const offer = page.locator('.front-offer');
  await expect(offer).toHaveCount(0);
  await expect(settings(page)).toContainText('You can choose it already.');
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
  // Its address is that of the site, so there's none to write.
  await expect(settings(page).locator('.front-address')).toHaveText(`localhost:${frontPort(info)}`);
  await expect(settings(page).getByRole('textbox', { name: 'Address' })).toBeHidden();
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
  // It has one of its own again, made from its title.
  await expect(settings(page).getByRole('textbox', { name: 'Address' })).toHaveValue('welcome');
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

test('a page is chosen before it’s published, and nobody writes an address', async ({ page, browserName }, info) => {
  await join(page, browserName, 'administrator', 'Kari Baker', frontPort(info));
  const { version } = await api(page, 'GET', '/front-page');
  await api(page, 'POST', '/front-page', { version, page: null });
  await page.goto('/dashboard/content/page');
  await letters(page);
  await press(page, 'New page');
  await expect(page.locator('c-builder[data-ready]')).toBeAttached();
  const id = page.url().split('/').at(-2);
  const it = on(page, id);
  const [title, address] = [settings(page).getByLabel('Title', { exact: true }), settings(page).getByRole('textbox', { name: 'Address' })];
  await title.fill('Harbour bread');
  await expect(address).toBeVisible();
  await settings(page).getByRole('button', { name: 'Use as the front page' }).click();
  await expect(page.locator('c-toasts')).toContainText('This will be the front page when it’s published.');
  await expect(settings(page)).toContainText('Visitors see the newest posts until this page is published.');
  await expect(settings(page).locator('.front-address')).toHaveText(`localhost:${frontPort(info)}`);
  await expect(address).toBeHidden();
  await expect(page.locator('[data-found-address]')).toHaveText(`localhost:${frontPort(info)}`);
  await check(page, 'front-draft', { widths: [PHONE.width, 1440] });
  await it.saved();
  expect((await seen(page)).text).not.toContain('Harbour bread');
  await page.goto('/dashboard/content/page');
  await expect(row(page, 'Harbour bread').locator('.front-tag')).toBeVisible();
  await go(page, id);
  await page.locator('[data-do="publish"]').click();
  await expect(page.locator('c-toasts')).toContainText('It’s published');
  await expect(settings(page)).toContainText('This is the front page');
  await expect(page.locator('.front-offer')).toHaveCount(0);
  expect((await seen(page)).text).toContain('<title>Harbour bread');
  expect((await api(page, 'GET', `/entries/${id}`)).slug).toBe('harbour-bread');

  // Another draft would take it from visitors, and that is asked first, also here.
  const next = await api(page, 'POST', '/content/page', { title: 'Next year', content: { root } });
  await go(page, next.id);
  await settings(page).getByRole('button', { name: 'Use as the front page' }).click();
  await heading(page, 'Change the front page?');
  await expect(page.locator('main')).toContainText('until “Next year” is published there');
  await check(page, 'front-change', { widths: [PHONE.width, 1440] });
  await page.getByRole('link', { name: 'Cancel' }).click();
  await expect(page.locator('c-builder[data-ready]')).toBeAttached();
  expect((await seen(page)).text).toContain('<title>Harbour bread');
  await settings(page).getByRole('button', { name: 'Use as the front page' }).click();
  await press(page, 'Use as the front page');
  await expect(page.locator('c-builder[data-ready]')).toBeAttached();
  await expect(settings(page)).toContainText('The front page isn’t published');
  expect((await seen(page)).text).not.toContain('<title>Harbour bread');
});

test('the settings say what the front page shows, by keyboard and without scripts', async ({ page, browser, browserName, baseURL }, info) => {
  await join(page, browserName, 'administrator', 'Kari Baker', frontPort(info));
  const post = await api(page, 'POST', '/content/post', { title: 'Rye' });
  await publish(page, post.id);
  await page.goto('/dashboard/settings/front-page');
  await notice(page).toHaveCount(0);
  await expect(page.locator('main')).toContainText('The front page isn’t published');
  await expect(page.getByRole('option', { name: 'Next year (not published)' })).toBeAttached();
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

test('the front page needs no title either, and is called what the site is', async ({ page, browserName }, info) => {
  await join(page, browserName, 'administrator', 'Kari Baker', frontPort(info));
  const { id } = await api(page, 'POST', '/content/page', { title: '', content: { root: [element('paragraph', { text: 'Only words' })] } });
  const { version } = await api(page, 'GET', '/front-page');
  await api(page, 'POST', '/front-page', { version, page: id });
  await go(page, id);
  const site = await page.locator('title').getAttribute('data-site');
  await expect(page.locator('.build-title')).toHaveAttribute('placeholder', site);
  await expect(page.locator('[data-found-title]')).toHaveText(site);
  await page.locator('[data-do="publish"]').click();
  await expect(page.locator('c-toasts')).toContainText('It’s published');
  const { text } = await seen(page);
  expect(text).toContain('Only words');
  expect(text).toContain(`<title>${site}</title>`);
  expect(text).toContain(`"name":"${site}"`);
  expect(text).not.toContain('"name":""');
  // When it isn't in front any more, it's called what the heading says that it doesn't have.
  await settings(page).getByRole('button', { name: 'Show the newest posts instead' }).click();
  await expect(page.locator('c-toasts')).toContainText('The front page shows the newest posts now.');
  await expect(page.locator('.build-title')).toHaveAttribute('placeholder', 'Give the page a title');
  await api(page, 'POST', `/entries/${id}/trash`, {});
});

test('a press counts when the news from the site moves the button in the middle of it', async ({ page, browserName }, info) => {
  await join(page, browserName, 'administrator', 'Kari Baker', frontPort(info));
  const { id } = await api(page, 'POST', '/content/page', { title: 'Bread', content: { root } });
  const { version } = await api(page, 'GET', '/front-page');
  await api(page, 'POST', '/front-page', { version, page: id });
  await go(page, id);
  // What the page asks for once it's published waits on its way until the button is pressed.
  let letGo;
  const held = new Promise((done) => { letGo = done; });
  let arrived;
  const news = new Promise((done) => { arrived = done; });
  await page.route((url) => /build$/.test(url.pathname), async (route) => {
    if (!route.request().headers()['x-by-itself']) return route.continue();
    const response = await route.fetch();
    await held;
    await route.fulfill({ response });
    arrived();
  });
  await page.locator('[data-do="publish"]').click();
  await expect(page.locator('c-toasts')).toContainText('It’s published');
  const button = settings(page).getByRole('button', { name: 'Show the newest posts instead' });
  await button.hover();
  // A button that is pressed is a little smaller, and what it stands in isn't.
  const row = button.locator('..');
  const before = await row.boundingBox();
  await page.mouse.down();
  letGo();
  await news;
  // Enough for the page to put it in, if it did.
  await page.evaluate(() => new Promise((done) => { requestAnimationFrame(() => setTimeout(done, 200)); }));
  expect(await row.boundingBox()).toEqual(before);
  await page.mouse.up();
  await expect(page.locator('c-toasts')).toContainText('The front page shows the newest posts now.');
  await expect(settings(page)).not.toContainText('This is the front page');
  await page.unrouteAll({ behavior: 'wait' });
  await api(page, 'POST', `/entries/${id}/trash`, {});
});
