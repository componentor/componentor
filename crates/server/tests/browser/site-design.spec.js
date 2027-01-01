// The design of the whole site, changed from the page that somebody builds, and the looks that the site gives a name. Only what
// the site has afterwards counts, and what visitors see.
import { contrast, ownLook, shortFor, together } from '../../resources/dashboard/builder/looks.js';
import { MOD, api, build, element, go, publish, visitor } from './building.js';
import { photo, put } from './pictures.js';
import { designPort } from './servers.js';
import { check, expect, PHONE, test } from './support.js';

const text = (words, style) => element('paragraph', { text: words }, undefined, style);
const button = (words, style) => element('button', { text: words, link: '/order' }, undefined, style);
const section = (...inside) => element('section', { width: 'wide' }, inside);
const design = (page) => api(page, 'GET', '/design');
const colorOf = (locator, name = 'color') => locator.evaluate((one, name) => getComputedStyle(one)[name], name);
const again = async (page) => {
  await page.reload();
  await expect(page.locator('c-builder[data-ready]')).toBeAttached();
};
/** The site is as it was for the next test. */
const reset = async (page) => {
  const { version, changed } = await design(page);
  const change = Object.fromEntries(Object.entries(changed).map(([group, all]) => [group, Object.fromEntries(Object.keys(all).map((name) => [name, null]))]));
  if (Object.keys(change).length) await api(page, 'POST', '/design', { version, change });
};

// They change what is on every page of a site, so they have one of their own, and wait for each other.
test.use({ baseURL: async ({}, use, info) => use(`http://localhost:${designPort(info)}`) });
test.describe.configure({ mode: 'default' });

test('looks are put together as they are seen, and short names are never the same', () => {
  expect(ownLook({ called: 'A', named: 'b', base: { gap: '1px', hidden: true }, phone: { hidden: true } })).toEqual({ base: { gap: '1px' } });
  const named = { base: { gap: '1px', columns: 3 }, phone: { gap: '2px', columns: 1, color: 'color.text' } };
  // What is chosen for a wide screen counts on the narrow ones, except for columns.
  expect(together(named, { base: { gap: '9px', columns: 4 } })).toEqual({ base: { gap: '9px', columns: 4 }, phone: { columns: 1, color: 'color.text' } });
  expect(together({}, { phone: { gap: '1px' } })).toEqual({ phone: { gap: '1px' } });
  expect(['Rød knapp!', 'Rød knapp', '日本', 'x'.repeat(60)].map((name) => shortFor(name, ['rod-knapp']))).toEqual(['rod-knapp-2', 'rod-knapp-2', 'style', 'x'.repeat(26)]);
  expect(contrast('#ffffff', '#000000')).toBeCloseTo(21);
});

test('somebody tries out the design of the site, saves it for every page, and takes it back', async ({ page, browser, browserName, baseURL }, info) => {
  const it = await build(page, browserName, { port: designPort(info), root: [section(text('We bake', { base: { color: 'color.accent' } }))] });
  await reset(page);
  await again(page);
  const { slug } = (await api(page, 'POST', `/entries/${it.id}/publish`, { version: (await api(page, 'GET', `/entries/${it.id}`)).version }));
  const words = it.canvas.locator('p[data-block]');
  const before = await colorOf(words);
  await page.getByRole('tab', { name: 'Design' }).click();
  await page.getByLabel('Accent: On light pages', { exact: true }).fill('#b3261e');
  await expect.poll(() => colorOf(words)).toBe('rgb(179, 38, 30)');
  // Nobody else sees it, and it's never called saved.
  await expect(page.locator('[data-save]')).toHaveText('Not all of it is saved');
  expect((await design(page)).changed).toEqual({});
  await page.getByLabel('Accent: On light pages', { exact: true }).fill('#ffee55');
  await expect(page.getByText('On the accent on Accent can be hard to read on light pages.')).toBeVisible();
  await page.getByLabel('Accent: On light pages', { exact: true }).fill('#b3261e');
  await expect(page.locator('#build-design .build-reminder')).toHaveCount(0);
  // A length that isn't one stays in its field, and changes nothing.
  const corners = page.locator('[data-token="radius.m"] input');
  await corners.fill('soft');
  await corners.press('Tab');
  await expect(corners).toHaveAttribute('aria-invalid', 'true');
  await corners.fill('0,5rem');
  await corners.press('Tab');
  await expect(corners).toHaveValue('.5rem');
  await check(page, 'builder-design', { widths: [1440] });
  await page.emulateMedia({ colorScheme: 'light', reducedMotion: 'reduce' });
  await page.getByRole('button', { name: 'Save for the whole site' }).filter({ visible: true }).click();
  await expect(page.getByText('The whole site has the new design.')).toBeVisible();
  await it.saved();
  expect((await design(page)).changed).toEqual({ color: { accent: { light: '#b3261e', dark: '#f2f4f5' } }, radius: { m: '.5rem' } });
  const visitor = await (await browser.newContext({ baseURL, colorScheme: 'light' })).newPage();
  await visitor.goto(`/${slug}`);
  expect(await colorOf(visitor.getByText('We bake'))).toBe('rgb(179, 38, 30)');
  await page.getByRole('button', { name: 'Undo' }).filter({ hasText: 'Undo' }).click();
  await expect.poll(async () => (await design(page)).changed).toEqual({});
  await expect.poll(() => colorOf(words)).toBe(before);
  await visitor.reload();
  expect(await colorOf(visitor.getByText('We bake'))).toBe(before);
  await visitor.context().close();
});

test('a design that somebody tries out is kept when the window closes, and two people are never in each other’s way', async ({ page, browserName }, info) => {
  const it = await build(page, browserName, { port: designPort(info), root: [section(text('We bake'))] });
  await reset(page);
  await again(page);
  await page.getByRole('tab', { name: 'Design' }).click();
  await page.getByLabel('Text', { exact: true }).and(page.locator('select')).selectOption('serif');
  await expect.poll(() => colorOf(it.canvas.locator('p[data-block]'), 'fontFamily')).toContain('Charter');
  page.on('dialog', (dialog) => dialog.accept());
  await again(page);
  await expect(page.locator('[data-waits="design"]')).toContainText('You’re trying out another design');
  await expect.poll(() => colorOf(it.canvas.locator('p[data-block]'), 'fontFamily')).toContain('Charter');
  // Somebody changes something else on the site, and both are there afterwards.
  await api(page, 'POST', '/design', { version: (await design(page)).version, change: { radius: { l: '1rem' } } });
  await page.locator('[data-waits="design"]').getByRole('button', { name: 'Save for the whole site' }).click();
  await expect.poll(async () => (await design(page)).changed).toEqual({ font: { text: 'serif' }, radius: { l: '1rem' } });
  await expect(page.locator('[data-waits="design"]')).toHaveCount(0);
  // The same thing is another matter: whoever tries it out is told, and saves when they have looked at it.
  await page.getByRole('tab', { name: 'Design' }).click();
  const corners = page.locator('[data-token="radius.l"] input');
  await corners.fill('2rem');
  await corners.press('Tab');
  await api(page, 'POST', '/design', { version: (await design(page)).version, change: { radius: { l: '5px' } } });
  await expect(page.getByText('Somebody else has just changed the same thing.')).toBeVisible();
  await expect(corners).toHaveValue('2rem');
  await page.getByRole('button', { name: 'Back to how it was' }).filter({ visible: true }).click();
  await expect(corners).toHaveValue('5px');
  await reset(page);
  await expect.poll(() => colorOf(it.canvas.locator('p[data-block]'), 'fontFamily')).not.toContain('Charter');
});

test('a look gets a name, is used on another page, and is changed for both at once', async ({ page, browserName }, info) => {
  const other = { root: [section(button('Taste'))] };
  const it = await build(page, browserName, { port: designPort(info), root: [section(button('Order', { base: { radius: 'radius.full' } }), button('Ask'))] });
  await reset(page);
  await again(page);
  const { id } = await api(page, 'POST', '/content/page', { title: 'Tasting', content: other });
  const [first, second] = [it.canvas.locator('a[data-block]').nth(0), it.canvas.locator('a[data-block]').nth(1)];
  await first.click();
  const { panel } = it;
  await panel.getByRole('tab', { name: 'Style' }).click();
  const named = panel.getByRole('group', { name: 'Named style' });
  await named.getByRole('button', { name: 'Make a new one' }).click();
  const dialog = page.getByRole('dialog', { name: 'What should this look be called?' });
  await dialog.getByLabel('Name').fill('Main button');
  await check(page, 'builder-named', { widths: [1440] });
  await dialog.getByRole('button', { name: 'Make it' }).click();
  await expect(named.getByRole('combobox')).toHaveValue('main-button');
  await expect.poll(it.stored).toEqual([['section', null, ['button', 'Order', { named: 'main-button' }], ['button', 'Ask']]]);
  await second.click();
  // The panel is about the second one now, and that one follows nothing.
  await expect(named.getByRole('combobox')).toHaveValue('');
  await named.getByRole('combobox').selectOption({ label: 'Main button' });
  await expect.poll(() => colorOf(second, 'borderRadius')).toBe('999px');
  // The field says where the look comes from.
  await expect(panel.locator('[data-setting="radius"] .build-from')).toHaveText('Main button');

  await go(page, id);
  const taste = it.canvas.locator('a[data-block]');
  await taste.click();
  await panel.getByRole('tab', { name: 'Style' }).click();
  await named.getByRole('combobox').selectOption({ label: 'Main button' });
  await panel.getByLabel('Corners', { exact: true }).selectOption('radius.s');
  await named.getByRole('button', { name: 'Update “Main button” with this' }).click();
  await page.getByRole('button', { name: 'Change it everywhere' }).click();
  await expect(page.getByText('“Main button” is changed on every page.')).toBeVisible();
  await expect.poll(async () => (await design(page)).styles['main-button'].style).toEqual({ base: { radius: 'radius.s' } });
  await expect.poll(async () => (await api(page, 'GET', `/entries/${id}`)).content.root[0].slots.default[0].style).toEqual({ named: 'main-button' });
  await go(page, it.id);
  await expect.poll(() => colorOf(first, 'borderRadius')).toBe('3px');

  // Another name, and gone. Whatever had it looks as it does without it.
  await first.click();
  await panel.getByRole('tab', { name: 'Style' }).click();
  await named.getByRole('button', { name: 'Rename' }).click();
  await page.getByRole('dialog').getByLabel('Name').fill('Way in');
  await page.keyboard.press('Enter');
  await expect(named.getByRole('combobox').locator('option:checked')).toHaveText('Way in');
  await named.getByRole('button', { name: 'Delete' }).click();
  await page.getByRole('dialog', { name: 'Delete “Way in”?' }).getByRole('button', { name: 'Delete' }).click();
  await expect.poll(() => colorOf(first, 'borderRadius')).not.toBe('3px');
  await it.saved();
  await page.getByRole('button', { name: 'Undo' }).filter({ hasText: 'Undo' }).click();
  await expect.poll(() => colorOf(first, 'borderRadius')).toBe('3px');
  await reset(page);
});

test('a press in the panel counts, also when somebody else saves another design in the middle of it', async ({ page, browserName }, info) => {
  const it = await build(page, browserName, { port: designPort(info), root: [section(button('Order'))] });
  await it.canvas.getByText('Order').click();
  await it.panel.getByRole('tab', { name: 'Style' }).click();
  const start = it.panel.locator('.build-segments button').first();
  const l = `${7 + info.repeatEachIndex}px`;
  await start.hover();
  await page.mouse.down();
  await api(page, 'POST', '/design', { version: (await design(page)).version, change: { radius: { l } } });
  // The page has it already, and the panel waits for the press.
  await expect.poll(() => it.canvas.locator('html').evaluate((root) => getComputedStyle(root).getPropertyValue('--radius-l').trim())).toBe(l);
  await page.mouse.up();
  await expect(start).toHaveAttribute('aria-pressed', 'true');
});

test('whoever writes uses the design, and those who run the site change it', async ({ page, browserName }, info) => {
  const it = await build(page, browserName, { port: designPort(info), root: [section(button('Order', { base: { radius: 'radius.full' } }))], role: 'editor' });
  await expect(page.getByRole('tab', { name: 'Design' })).toHaveCount(0);
  await it.canvas.locator('a[data-block]').click();
  await it.panel.getByRole('tab', { name: 'Style' }).click();
  await expect(it.panel.getByRole('button', { name: 'Make a new one' })).toBeHidden();
  await page.keyboard.press('Escape');
  await page.keyboard.press(`${MOD}+k`);
  await page.keyboard.type('design');
  await expect(page.getByRole('button', { name: 'Change the design of the site' })).toHaveCount(0);
});

test('the design is changed on a phone, in the dark too', async ({ page, browserName }, info) => {
  await page.setViewportSize(PHONE);
  const it = await build(page, browserName, { port: designPort(info), root: [section(text('We bake'))] });
  await reset(page);
  await again(page);
  await page.getByRole('button', { name: 'Add', exact: true }).filter({ visible: true }).click();
  await page.getByRole('tab', { name: 'Design' }).click();
  await page.getByLabel('The page: On dark pages').fill('#102030');
  await expect(page.getByRole('button', { name: 'Save for the whole site' }).filter({ visible: true })).toHaveCount(1);
  await check(page, 'builder-design-phone', { widths: [PHONE.width] });
  await page.getByRole('button', { name: 'Back to how it was' }).filter({ visible: true }).click();
  await it.saved();
});

test('somebody chooses what is seen between pages for the whole site, and the picture of a post grows into its page', async ({ page, browser, browserName }, info) => {
  const it = await build(page, browserName, { port: designPort(info), root: [section(text('Bread'))] });
  await reset(page);
  await go(page, it.id);
  const picture = await put(page, photo('bread.png'));
  const { id } = await api(page, 'POST', '/content/post', { title: 'Rye', slug: `rye-${crypto.randomUUID()}`, fields: { main_picture: picture.id } });
  const address = await publish(page, id, '/post');
  await page.getByRole('tab', { name: 'Design' }).click();
  await page.locator('details[data-group="motion"] > summary').click();
  await page.locator('[data-token="pages.change"] select').selectOption('grow');
  const calm = page.locator('[data-token="speed.calm"] input');
  await calm.fill('fast');
  await calm.press('Tab');
  await expect(calm).toHaveAttribute('aria-invalid', 'true');
  await calm.fill('300');
  await calm.press('Tab');
  await page.getByRole('button', { name: 'Save for the whole site' }).click();
  await expect.poll(async () => (await api(page, 'GET', '/design')).changed).toMatchObject({ pages: { change: 'grow' }, speed: { calm: 300 } });
  await it.saved();
  for (const reducedMotion of ['no-preference', 'reduce']) {
    const { page: site, context } = await visitor(browser, info, { baseURL: new URL(address).origin, reducedMotion });
    await site.addInitScript(() => addEventListener('pagereveal', ({ viewTransition }) => { window.changes = Boolean(viewTransition); }));
    await site.goto('/');
    const names = () => site.locator('.main-picture img').evaluateAll((all) => all.map((one) => getComputedStyle(one).viewTransitionName));
    expect(await names()).toContain(`v-${id}`);
    await site.getByRole('link', { name: 'Rye' }).first().click();
    await expect(site).toHaveURL(address);
    expect(await names()).toEqual([`v-${id}`]);
    const can = await site.evaluate(() => 'onpagereveal' in window && CSS.supports('view-transition-name: a') && [...document.styleSheets].some((sheet) => [...sheet.cssRules].some((rule) => rule.constructor.name === 'CSSMediaRule' && [...rule.cssRules].some((one) => one.constructor.name === 'CSSViewTransitionRule'))));
    if (can) expect(await site.evaluate(() => window.changes)).toBe(reducedMotion === 'no-preference');
    await expect(site.locator('script:not([type])')).toHaveCount(0);
    await context.close();
  }
  await reset(page);
});
