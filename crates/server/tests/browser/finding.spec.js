// What a page is made of gets names, is hidden and found again, and looks as something else. And what somebody can do is found by
// writing it.
import { MOD, api, build, element } from './building.js';
import { check, expect, test } from './support.js';

const text = (words, style) => element('paragraph', { text: words }, undefined, style);
const heading = (words, style) => element('heading', { level: 2, text: words }, undefined, style);
const section = (...inside) => element('section', { width: 'wide' }, inside);
const ROOT = [section(heading('Opening hours'), text('Every day from 8')), section(text('Where we are'))];

const structure = async (page) => {
  await page.getByRole('tab', { name: 'Structure' }).click();
  return page.getByRole('treeitem');
};

test('an element gets a name in the tree and in the panel, and visitors never see it', async ({ page, browserName }) => {
  const it = await build(page, browserName, { root: ROOT });
  const rows = await structure(page);
  await rows.first().click();
  await page.keyboard.press('F2');
  await page.getByLabel('Name of: Section').fill('Hours');
  // The arrows and Delete are for the name, and not for the page.
  await page.keyboard.press('ArrowLeft');
  await page.keyboard.press('Enter');
  await expect(rows.first()).toBeFocused();
  await expect(rows.first()).toContainText('Hours');
  await expect(rows.first()).toContainText('Section');
  await expect(it.panel.getByRole('heading', { name: 'Hours' })).toBeVisible();
  await expect.poll(it.stored).toEqual([['section', null, { called: 'Hours' }, ['heading', 'Opening hours'], ['paragraph', 'Every day from 8']], ['section', null, ['paragraph', 'Where we are']]]);
  // Escape leaves it as it was, and an empty name takes it away.
  await rows.nth(1).dblclick();
  await page.getByLabel('Name of: Heading').fill('Nothing');
  await page.keyboard.press('Escape');
  await expect(rows.nth(1)).toContainText('Heading');
  await rows.first().click();
  await it.panel.getByRole('button', { name: 'Rename', exact: true }).click();
  await it.panel.getByLabel('Name of: Section').fill('');
  await page.keyboard.press('Enter');
  await expect(it.panel.getByRole('heading', { name: 'Section' })).toBeVisible();
  await expect.poll(async () => (await it.stored())[0][2]).toEqual(['heading', 'Opening hours']);
  // It's a step like any other.
  await rows.first().focus();
  await page.keyboard.press(`${MOD}+z`);
  await expect(rows.first()).toContainText('Hours');
  const html = await page.evaluate(async (id) => (await fetch(`/dashboard/entries/${id}/preview`)).text(), it.id);
  expect(html).toContain('Opening hours');
  expect(html).not.toContain('Hours<');
});

test('something is hidden from the tree, says so, and is shown again', async ({ page, browserName }) => {
  const it = await build(page, browserName, { root: ROOT });
  const rows = await structure(page);
  const words = it.canvas.getByText('Every day from 8');
  await rows.nth(2).hover();
  await rows.nth(2).locator('[data-does="hide"]').click();
  await expect(words).toBeHidden();
  await expect(rows.nth(2)).toContainText('Hidden');
  await rows.nth(2).click();
  await expect(it.panel.getByText('Hidden on every screen.')).toBeVisible();
  // Nothing is drawn around what isn't there.
  await expect(it.canvas.locator('.chosen')).toBeHidden();
  await check(page, 'builder-hidden', { widths: [1440] });
  await expect.poll(async () => (await it.stored())[0][3]).toEqual(['paragraph', 'Every day from 8', { base: { hidden: true } }]);
  await rows.nth(2).focus();
  await page.keyboard.press('h');
  await expect(words).toBeVisible();
  // Only on phones, and then it's said where.
  await it.panel.getByRole('tab', { name: 'Advanced' }).click();
  await it.panel.getByRole('radio', { name: 'Phone', exact: true }).check();
  await it.panel.getByRole('switch', { name: /^Hid/ }).check();
  await expect(it.panel.getByText('Hidden on: Phone.')).toBeVisible();
  await expect(words).toBeVisible();
  await it.panel.getByRole('button', { name: 'Show', exact: true }).click();
  await expect.poll(async () => (await it.stored())[0][3]).toEqual(['paragraph', 'Every day from 8']);
});

test('what somebody writes at the top finds things to add, to do, on the page and on other pages', async ({ page, browserName }) => {
  const it = await build(page, browserName, { root: ROOT });
  const name = `Tasting ${crypto.randomUUID().slice(0, 8)}`;
  const { id } = await api(page, 'POST', '/content/page', { title: name, content: { root: [] } });
  await page.keyboard.press(`${MOD}+k`);
  const field = page.getByRole('searchbox', { name: 'Add, find or do something' });
  await expect(field).toBeFocused();
  await field.fill('where we');
  await page.keyboard.press('Enter');
  await expect(it.panel.getByRole('heading', { name: 'Text' })).toBeVisible();
  await page.keyboard.press(`${MOD}+k`);
  await field.fill('phone');
  await check(page, 'builder-find', { widths: [1440] });
  // The arrows go through what was found.
  await page.keyboard.press('ArrowDown');
  await expect(it.tile('Grid')).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');
  await expect(page.getByRole('radio', { name: 'Phone' }).first()).toBeChecked();
  await field.fill('from right');
  await page.keyboard.press('Enter');
  await expect.poll(() => it.canvas.locator('html').getAttribute('dir')).toBe('rtl');
  await field.fill('qwertyuiop');
  await expect(page.getByText('Nothing has that name.').first()).toBeVisible();
  await field.fill(name);
  await page.getByRole('link', { name }).click();
  await expect(page).toHaveURL(new RegExp(`${id}/build$`));
});

test('the page is shown from right to left with one press, and nothing of it is changed', async ({ page, browserName }) => {
  const it = await build(page, browserName, { root: ROOT });
  const turn = page.getByRole('button', { name: 'Show from right to left' }).first();
  await expect(turn).toHaveAttribute('aria-pressed', 'false');
  await turn.click();
  await expect(turn).toHaveAttribute('aria-pressed', 'true');
  const words = it.canvas.locator('h2');
  await expect.poll(() => words.evaluate((one) => getComputedStyle(one).direction)).toBe('rtl');
  await words.dblclick();
  await page.keyboard.press('End');
  await page.keyboard.type('!');
  await expect.poll(async () => (await it.stored())[0][2][1]).toContain('!');
  await turn.click();
  await expect(it.canvas.locator('html')).toHaveAttribute('dir', 'ltr');
});

test('only the look of something is copied, to another kind of element and with one step back', async ({ page, browserName }) => {
  const look = { base: { color: 'color.accent', textAlign: 'center' } };
  const it = await build(page, browserName, { root: [section(heading('Opening hours', { called: 'Top', ...look }), text('Every day from 8'))] });
  // Not every browser lets a page read what was copied. Then it's what was copied here.
  await page.evaluate(() => { Clipboard.prototype.readText = () => Promise.reject(new Error('no')); });
  await it.canvas.locator('h2').click();
  await page.keyboard.press(`${MOD}+c`);
  await it.canvas.locator('p[data-block]').click();
  await page.keyboard.press(`${MOD}+Shift+V`);
  await expect.poll(it.stored).toEqual([['section', null, ['heading', 'Opening hours', { called: 'Top', ...look }], ['paragraph', 'Every day from 8', look]]]);
  await page.keyboard.press(`${MOD}+z`);
  await expect.poll(async () => (await it.stored())[0][3]).toEqual(['paragraph', 'Every day from 8']);
  await it.panel.getByRole('tab', { name: 'Style' }).click();
  await it.panel.getByRole('button', { name: 'Use the look you copied' }).click();
  await expect.poll(async () => (await it.stored())[0][3]).toEqual(['paragraph', 'Every day from 8', look]);
});

test('what is wrong in the code is said in Norwegian to whoever works in Norwegian', async ({ page, browserName }) => {
  const it = await build(page, browserName, { root: ROOT });
  await page.goto('/dashboard/profile');
  await page.getByText('Norsk bokmål', { exact: true }).click();
  await page.locator('section', { has: page.locator('#look') }).getByRole('button').click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Profilen din');
  await page.goto(`/dashboard/entries/${it.id}/build`);
  await expect(page.locator('c-builder[data-ready]')).toBeAttached();
  await page.getByRole('button', { name: 'Kode', exact: true }).first().click();
  await page.getByLabel('Siden som kode').fill('<section>\n  <heading level="9">A</heading>\n</section>');
  const problem = page.locator('[data-problem]');
  await expect(problem).toContainText('må være et helt tall fra 1 til 6, ikke');
  await expect(problem.locator('[lang="nb"]')).toHaveCount(1);
});
