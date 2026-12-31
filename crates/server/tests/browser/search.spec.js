// What search engines are told about a post, a page and the whole site, and how it's shown to those who write it (record 0016).
import { api, build, element, go, on } from './building.js';
import { photo, put } from './pictures.js';
import { designPort } from './servers.js';
import { check, expect, join, PHONE, test } from './support.js';

const text = (words) => element('paragraph', { text: words });
const more = async (page, name) => {
  await page.getByRole('button', { name: 'More about the page' }).click();
  await page.getByRole('menuitem', { name, exact: true }).click();
};
/** The group of settings, and how the page can look in a search engine. */
const group = (page) => page.locator('.for-search');
const found = (page, part) => group(page).locator(`[data-found-${part}]`);
const publish = async (page, id) => api(page, 'POST', `/entries/${id}/publish`, { version: (await api(page, 'GET', `/entries/${id}`)).version });
const headOf = (page, path) => page.evaluate(async (path) => {
  const answer = await fetch(path);
  const seen = new DOMParser().parseFromString(await answer.text(), 'text/html');
  const meta = (name) => seen.querySelector(`meta[name="${name}"], meta[property="${name}"]`)?.content ?? null;
  return { title: seen.title, description: meta('description'), robots: meta('robots'), picture: meta('og:image:alt') };
}, path);

test('a post says in its own words what search engines show, and sees it while writing', async ({ page, browserName }) => {
  await join(page, browserName, 'editor', 'Kari Writer');
  const mine = crypto.randomUUID();
  const loaf = await put(page, photo(`loaf-${mine}.png`));
  const post = await api(page, 'POST', '/content/post', { title: 'Rye bread', slug: `rye-${mine}`, content: { root: [text('We bake every morning.')] } });
  await page.goto(`/dashboard/entries/${post.id}`);
  await expect(page.locator('c-editor[data-ready]')).toBeAttached();
  const saved = () => expect(page.locator('[data-save]')).toHaveText('Saved');
  // It's there for those who look for it, by keyboard too.
  await expect(found(page, 'title')).toBeHidden();
  await group(page).locator('summary').focus();
  await page.keyboard.press('Enter');
  // What it says by itself follows what is written.
  await expect(found(page, 'title')).toHaveText('Rye bread · Harbour Workshop');
  await expect(found(page, 'text')).toHaveText('We bake every morning.');
  await expect(found(page, 'address')).toHaveText(new RegExp(`/post/rye-${mine}$`));
  await page.getByRole('textbox', { name: 'Title', exact: true }).fill('Dark bread');
  await expect(found(page, 'title')).toHaveText('Dark bread · Harbour Workshop');
  await page.getByRole('textbox', { name: 'Content' }).getByText('We bake every morning.').click();
  await page.keyboard.press(process.platform === 'darwin' ? 'Meta+ArrowRight' : 'End');
  await page.keyboard.type(' Come by!');
  await expect(found(page, 'text')).toHaveText('We bake every morning. Come by!');

  await group(page).getByLabel('Title in search engines').fill('Dark rye bread in Bergen');
  await group(page).getByLabel('Description in search engines').fill('Baked <b>every</b> day.');
  await expect(found(page, 'title')).toHaveText('Dark rye bread in Bergen');
  await expect(found(page, 'text')).toHaveText('Baked <b>every</b> day.');
  await group(page).getByRole('button', { name: 'From the library' }).click();
  const picker = page.getByRole('dialog', { name: 'Choose a picture' });
  await picker.getByRole('searchbox').fill(`loaf-${mine}`);
  await expect(picker.getByRole('radio')).toHaveCount(1);
  await picker.getByRole('radio').press(' ');
  await picker.getByRole('button', { name: 'Use it' }).click();
  await expect.poll(async () => (await api(page, 'GET', `/entries/${post.id}`)).fields.search_picture?.picture).toBe(loaf.id);
  await saved();
  await check(page, 'search-writing');
  await page.setViewportSize({ width: 1440, height: 900 });
  await publish(page, post.id);
  expect(await headOf(page, `/post/rye-${mine}`)).toMatchObject({ title: 'Dark rye bread in Bergen', description: 'Baked <b>every</b> day.', robots: null });

  // Out of search engines, and it says so. The page first gets a line about when it was published, which moves the rest.
  await expect(page.locator('[data-live="status"]')).toContainText('Visitors see it.');
  await expect(page.locator('[data-live="status"] time')).toBeVisible();
  await expect(group(page).getByText('Search engines are asked to leave this out.')).toBeHidden();
  await group(page).getByLabel('Keep this out of search engines').check();
  await expect(group(page).getByText('Search engines are asked to leave this out.')).toBeVisible();
  await expect.poll(async () => (await api(page, 'GET', `/entries/${post.id}`)).fields.search_hidden).toBe(true);
  await saved();
  await publish(page, post.id);
  expect((await headOf(page, `/post/rye-${mine}`)).robots).toBe('noindex');
  // Without its own words, it's as before.
  await group(page).getByLabel('Title in search engines').fill('');
  await expect(found(page, 'title')).toHaveText('Dark bread · Harbour Workshop');
});

test('a page in the builder has the same settings, on a phone too', async ({ page, browserName }) => {
  const it = await build(page, browserName, { role: 'editor', root: [text('Every day from 8')] });
  await group(page).locator('summary').click();
  await expect(found(page, 'title')).toHaveText('Our bakery · Harbour Workshop');
  await expect(found(page, 'text')).toHaveText('Every day from 8');
  await group(page).getByLabel('Title in search engines').fill('A bakery in Bergen');
  await expect(found(page, 'title')).toHaveText('A bakery in Bergen');
  await it.saved();
  await expect.poll(async () => (await api(page, 'GET', `/entries/${it.id}`)).fields.search_title).toBe('A bakery in Bergen');
  await group(page).scrollIntoViewIfNeeded();
  await check(page, 'search-builder', { widths: [1440] });
  await page.setViewportSize(PHONE);
  await go(page, it.id);
  await more(page, 'About this page');
  await group(page).locator('summary').click();
  await expect(found(page, 'title')).toHaveText('A bakery in Bergen');
  await expect(found(page, 'text')).toHaveText('Every day from 8');
  await group(page).getByLabel('Keep this out of search engines').check();
  await on(page, it.id).saved();
  await group(page).evaluate((one) => one.scrollIntoView());
  await check(page, 'search-builder', { widths: [PHONE.width] });
  expect((await api(page, 'GET', `/entries/${it.id}`)).fields.search_hidden).toBe(true);
});

test.describe('the whole site', () => {
  // It counts for every page, so it's a site that no other test looks for pages on.
  test.use({ baseURL: async ({}, use, info) => use(`http://localhost:${designPort(info)}`) });

  // The tests of plugins give this site Norwegian pages too, before this one or after it. Then each language has its own.
  const about = /^What the site is about(, in English)?$/;

  test('says what it is about, and can wait until it is ready, also without scripts', async ({ page, browser, browserName, baseURL }, info) => {
    await join(page, browserName, 'administrator', 'Kari Baker', designPort(info));
    // A site with nothing on it has another front page.
    const { id } = await api(page, 'POST', '/content/post', { title: 'Rye bread', content: { root: [text('We bake every morning.')] } });
    await publish(page, id);
    await page.goto('/dashboard/settings');
    await page.getByRole('link', { name: 'Search engines' }).click();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Search engines');
    await page.getByLabel(about).fill('Rye bread and cakes, baked in Bergen every morning.');
    await page.getByRole('button', { name: 'Save', exact: true }).click();
    await expect(page.locator('[data-found-text]')).toHaveText('Rye bread and cakes, baked in Bergen every morning.');
    await check(page, 'search-site');
    expect(await headOf(page, '/')).toMatchObject({ description: 'Rye bread and cakes, baked in Bergen every morning.', robots: null });

    // The tab beside it, where the whole site can be downloaded.
    await page.getByRole('link', { name: 'Your copy' }).click();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Your copy');
    await check(page, 'whole-site');

    const plain = await browser.newContext({ javaScriptEnabled: false, storageState: await page.context().storageState(), baseURL });
    const quiet = await plain.newPage();
    await quiet.goto('/dashboard/settings/search');
    await quiet.getByLabel('Keep the whole site out of search engines').check();
    await quiet.getByRole('button', { name: 'Save', exact: true }).click();
    await expect(quiet.getByText('The site is kept out of search engines')).toBeVisible();
    await expect(quiet.getByLabel('Keep the whole site out of search engines')).toBeChecked();
    expect((await headOf(page, '/')).robots).toBe('noindex');
    await quiet.getByLabel('Keep the whole site out of search engines').uncheck();
    await quiet.getByLabel(about).fill('');
    await quiet.getByRole('button', { name: 'Save', exact: true }).click();
    await expect(quiet.getByText('The site is kept out of search engines')).toHaveCount(0);
    expect((await headOf(page, '/')).robots).toBe(null);
    await plain.close();
  });
});
