// CSS that somebody writes for an element and for a page: in the builder as they write it, and for visitors. What is refused, and
// who may, is tested in Rust. That for the whole site is in `site-design.spec.js`.
import { MOD, api, build, element, go, publish, visitor } from './building.js';
import { photo, put } from './pictures.js';
import { check, expect, join, PHONE, test } from './support.js';

const text = (words, style) => element('paragraph', { text: words }, undefined, style);
const section = (...inside) => element('section', { width: 'wide' }, inside);
const styleOf = (locator, name, pseudo) => locator.evaluate((one, [name, pseudo]) => getComputedStyle(one, pseudo)[name], [name, pseudo]);
const field = (page) => page.getByRole('textbox', { name: 'CSS', exact: true });
const pane = (page) => page.locator('.build-css');
const openFor = async (it, page, what) => {
  await what.click();
  await it.panel.getByRole('tab', { name: 'Advanced' }).click();
  await it.panel.getByRole('button', { name: /CSS (for|of) this element/ }).click();
  await expect(field(page)).toBeFocused();
};
/** Write as somebody does, without what the field would put in by itself. */
const write = async (page, css) => {
  await field(page).fill(css);
};

test('CSS for an element is seen as it is written, is a step to undo, and reaches only that element', async ({ page, browser, browserName }, info) => {
  const it = await build(page, browserName, { root: [section(text('Bread'), text('Rolls'))] });
  const [bread, rolls] = ['Bread', 'Rolls'].map((words) => it.canvas.getByText(words, { exact: true }));
  await openFor(it, page, bread);
  await expect(pane(page).getByText('For Text and what is in it, and nothing else on the page.', { exact: false }).or(pane(page).locator('[data-css-about]'))).toBeVisible();
  await field(page).pressSequentially('color: rgb(1, 2, 3);');
  await expect.poll(() => styleOf(bread, 'color')).toBe('rgb(1, 2, 3)');
  expect(await styleOf(rolls, 'color')).not.toBe('rgb(1, 2, 3)');
  await it.saved();
  await expect.poll(it.stored).toEqual([['section', null, ['paragraph', 'Bread', { css: 'color: rgb(1, 2, 3);' }], ['paragraph', 'Rolls']]]);

  // Half of it, or something that can't be: said with its place, and everything is as it was.
  await write(page, 'color: rgb(1, 2, 3);\n& + p { top: 0; }');
  await expect(pane(page).locator('[data-css-problem]')).toContainText('Line 2, character 3:');
  await expect(field(page)).toHaveAttribute('aria-invalid', 'true');
  await expect(page.locator('[data-save]')).toHaveText('Not all of it is saved');
  // It's said where they write, and not in a notice over the page too.
  await expect(page.locator('[data-waits^="css "]')).toBeHidden();
  expect(await styleOf(bread, 'color')).toBe('rgb(1, 2, 3)');
  // It waits while they write for another element, and is there when they come back.
  await openFor(it, page, rolls);
  await expect(field(page)).toHaveValue('');
  await write(page, 'top: 0;');
  await expect(page.locator('[data-waits^="css "]')).toBeVisible();
  await page.locator('[data-waits^="css "]').getByRole('button', { name: 'Show it' }).click();
  await expect(field(page)).toHaveValue('color: rgb(1, 2, 3);\n& + p { top: 0; }');
  await write(page, 'color: rgb(4, 5, 6);');
  await expect(page.locator('[data-waits^="css "]')).toHaveCount(0);
  await expect.poll(() => styleOf(bread, 'color')).toBe('rgb(4, 5, 6)');
  await it.saved();
  await field(page).press(`${MOD}+z`);
  await expect.poll(() => styleOf(bread, 'color')).not.toBe('rgb(4, 5, 6)');
  await field(page).press(`${MOD}+Shift+z`);
  await expect.poll(() => styleOf(bread, 'color')).toBe('rgb(4, 5, 6)');
  await it.saved();

  const { page: site, problems, context } = await visitor(browser, info);
  await site.goto(await publish(page, it.id));
  expect(await styleOf(site.getByText('Bread', { exact: true }), 'color')).toBe('rgb(4, 5, 6)');
  expect(problems).toEqual([]);
  await context.close();
});

test('CSS for the page finds the names that elements have, and is the same in the code', async ({ page, browserName }) => {
  const it = await build(page, browserName, { root: [section(text('Bread'), text('Rolls'))] });
  const bread = it.canvas.getByText('Bread', { exact: true });
  await bread.click();
  await it.panel.getByRole('tab', { name: 'Advanced' }).click();
  const names = it.panel.getByLabel('Your own names for it');
  await names.fill('card  wide');
  await names.press('Tab');
  await expect(names).toHaveValue('card wide');
  await names.fill('1 card');
  await names.press('Tab');
  await expect(names).toHaveAttribute('aria-invalid', 'true');
  await names.fill('card wide');
  await names.press('Tab');
  await it.panel.getByRole('button', { name: 'Write CSS for this element' }).click();
  await pane(page).getByRole('radio', { name: 'This page' }).check();
  await field(page).focus();
  // The keyboard alone: a name, a brace that opens a line, and what can come next.
  await page.keyboard.type('.card {');
  await page.keyboard.press('Enter');
  await page.keyboard.type('color: ');
  const choices = pane(page).getByRole('listbox');
  await expect(choices.getByRole('option').first()).toBeVisible();
  await page.keyboard.type('var(--color-acc');
  await expect(choices.getByRole('option')).toHaveText([/^--color-accent/]);
  await page.keyboard.press('Enter');
  await page.keyboard.type(');');
  await page.keyboard.press('Enter');
  await page.keyboard.press('Backspace');
  await page.keyboard.press('Backspace');
  await page.keyboard.type('}');
  await expect(field(page)).toHaveValue('.card {\n  color: var(--color-accent);\n}');
  await it.saved();
  await expect.poll(it.stored).toEqual([['css', null, { css: '.card {\n  color: var(--color-accent);\n}' }], ['section', null, ['paragraph', 'Bread', { class: 'card wide' }], ['paragraph', 'Rolls']]]);
  // The same in the code, and what is written there comes here.
  await page.locator('[data-do="code"]').first().click();
  await expect(it.code).toHaveValue(/<css>\n?\.card \{/);
  await expect(it.code).toHaveValue(/class="card wide"/);
  await it.code.fill((await it.code.inputValue()).replace('var(--color-accent)', 'rgb(7, 8, 9)'));
  await expect.poll(() => styleOf(bread, 'color')).toBe('rgb(7, 8, 9)');
  await it.saved();
});

test('a real look: layers over a picture, hover, breakpoints, and motion only for those who want it', async ({ page, browser, browserName }, info) => {
  const it = await build(page, browserName, { root: [section(text('Bread'))] });
  const picture = await put(page, photo('sea.png'));
  const css = [
    `background: url("picture:${picture.id}") center / cover; position: relative; isolation: isolate; margin-block-start: -12px; padding: 2rem; transition: translate .2s, box-shadow .2s;`,
    '&::before { content: ""; position: absolute; inset: 0; z-index: -1; background: linear-gradient(90deg, #000c, #0000); }',
    '&::after { content: ""; position: absolute; inset: 0; z-index: -1; background: radial-gradient(circle at 80% 20%, #fff8, #0000 40%); }',
    '&:hover { translate: 0 -4px; box-shadow: 0 8px 20px #0004; }',
    '@media (width <= 1024px) { padding: 1rem; }',
    '@media (max-width: 767px) { padding: 4px; }',
    '@media (prefers-reduced-motion: no-preference) { animation: float 2s infinite alternate; }',
    '@keyframes float { to { rotate: 1deg; } }',
  ].join('\n');
  const bread = it.canvas.getByText('Bread', { exact: true });
  await openFor(it, page, bread);
  await write(page, css);
  await expect(pane(page).locator('[data-css-problem]')).toBeHidden();
  await expect.poll(() => styleOf(bread, 'backgroundImage')).toMatch(/^url\("http.*\/media\//);
  expect(await styleOf(bread, 'backgroundImage', '::before')).toContain('linear-gradient');
  await it.saved();
  const address = await publish(page, it.id);
  for (const [reducedMotion, width, padding] of [['no-preference', 1200, '32px'], ['reduce', 1000, '16px'], ['reduce', 390, '4px']]) {
    const { page: site, problems, context } = await visitor(browser, info, { reducedMotion, viewport: { width, height: 800 } });
    await site.goto(address);
    const words = site.getByText('Bread', { exact: true });
    expect(await styleOf(words, 'paddingTop')).toBe(padding);
    expect(await styleOf(words, 'marginTop')).toBe('-12px');
    expect(await styleOf(words, 'backgroundImage', '::after')).toContain('radial-gradient');
    expect(await words.evaluate((one) => one.getAnimations().length)).toBe(reducedMotion === 'reduce' ? 0 : 1);
    // The picture is there, and not only its address.
    const [, file] = /url\("([^"]+)"\)/.exec(await styleOf(words, 'backgroundImage'));
    expect((await site.request.get(file)).status()).toBe(200);
    // It moves, so nobody waits for it to stand still.
    const { x, y } = await words.boundingBox();
    await site.mouse.move(x + 20, y + 20);
    await expect.poll(() => styleOf(words, 'translate')).toBe('0px -4px');
    expect(problems).toEqual([]);
    await context.close();
  }
});

test('a picture is chosen from the library, and put in where the cursor is', async ({ page, browserName }) => {
  const it = await build(page, browserName, { root: [section(text('Bread'))] });
  const name = `sea-${crypto.randomUUID().slice(0, 8)}.png`;
  const picture = await put(page, photo(name));
  const bread = it.canvas.getByText('Bread', { exact: true });
  await openFor(it, page, bread);
  await field(page).pressSequentially('background: ;');
  await field(page).press('ArrowLeft');
  await pane(page).getByRole('button', { name: 'Put in a picture' }).click();
  const picker = page.getByRole('dialog', { name: 'Choose a picture' });
  await picker.locator('.tile').filter({ has: page.locator(`[value="${picture.id}"]`) }).dblclick();
  await expect(field(page)).toHaveValue(`background: url("picture:${picture.id}");`);
  await expect.poll(() => styleOf(bread, 'backgroundImage')).toMatch(/\/media\//);
  await it.saved();
});

test('nothing that is written covers, moves or hides what somebody builds with', async ({ page, browserName }) => {
  const hostile = [
    'body *, body *::before { position: fixed !important; inset: 0 !important; z-index: 2147483647 !important; opacity: .01 !important; --one: 9 !important; --over-width: 0 !important; }',
    'body > *:not(main) { display: none !important; }',
  ].join('\n');
  const it = await build(page, browserName, { root: [element('css', undefined, undefined, { css: hostile }), section(text('Bread'))] });
  // The page around the frame is as it always was, and the element is chosen in the tree.
  await page.getByRole('tab', { name: 'Structure' }).or(page.locator('#build-tab-tree')).first().click();
  await it.tree.getByRole('treeitem', { name: 'Text Bread' }).click();
  const tools = it.canvas.getByRole('button', { name: 'Delete', exact: true }).first();
  await expect(tools).toBeVisible();
  const top = await tools.evaluate((one) => {
    const { left, top, width, height } = one.getBoundingClientRect();
    const root = one.getRootNode();
    return document.elementFromPoint(left + width / 2, top + height / 2) === (root.host ?? one) && getComputedStyle(root.host ?? one).opacity;
  });
  expect(top).toBe('1');
  await tools.click();
  await expect.poll(it.stored).toEqual([['css', null, { css: hostile }], ['section', null]]);
  // And it's taken away from where it stands.
  await it.tree.getByRole('treeitem').first().click();
  await page.keyboard.press('Delete');
  await expect.poll(it.stored).toEqual([['section', null]]);
});

test('somebody who may not write CSS works on a page that has it, and what they paste comes without', async ({ page, browser, browserName }) => {
  const root = [section(text('Bread', { css: 'color: rgb(1, 2, 3);' }))];
  const it = await build(page, browserName, { root });
  const other = await browser.newContext({ baseURL: new URL(page.url()).origin, reducedMotion: 'reduce' });
  const eva = await other.newPage();
  await join(eva, browserName, 'editor', 'Eva Editor');
  await go(eva, it.id);
  const canvas = eva.frameLocator('.build-frame');
  const bread = canvas.getByText('Bread', { exact: true });
  expect(await styleOf(bread, 'color')).toBe('rgb(1, 2, 3)');
  await expect(eva.locator('.build-css')).toHaveCount(0);
  await expect(eva.locator('[data-type="core/css"]')).toHaveCount(0);
  // In the code, it's said in plain words, and nothing that they do is lost to a refusal of the site.
  await eva.locator('[data-do="code"]').first().click();
  const code = eva.getByLabel('The page as code');
  const was = await code.inputValue();
  await code.fill(was.replace('rgb(1, 2, 3)', 'red'));
  await expect(eva.locator('.build-code [data-problem]')).toContainText('only administrators can write CSS here');
  await code.fill(was.replace('Bread', 'Rolls'));
  await expect(eva.locator('[data-save]')).toHaveAttribute('data-save', 'saved');
  await expect.poll(it.stored).toEqual([['section', null, ['paragraph', 'Rolls', { css: 'color: rgb(1, 2, 3);' }]]]);
  await other.close();
});

test('the place for CSS works on a phone, in every look, and with a screen reader', async ({ page, browserName }) => {
  const it = await build(page, browserName, { root: [section(text('Bread', { css: 'color: red;\n&:hover {\n  color: blue; /* later */\n}' }))] });
  await openFor(it, page, it.canvas.getByText('Bread', { exact: true }));
  await expect(pane(page).locator('pre .is-key')).toHaveText(['color', 'color']);
  await check(page, 'css-element', { widths: [1440] });
  await write(page, 'color: red;\n& + p { top: 0; }');
  await check(page, 'css-mistake', { widths: [1440] });
  await write(page, 'color: red;');
  await it.saved();
  await page.setViewportSize(PHONE);
  await page.reload();
  await expect(page.locator('c-builder[data-ready]')).toBeAttached();
  await it.canvas.getByText('Bread', { exact: true }).click();
  await page.locator('[data-sheet-for="panel"]').click();
  await it.panel.getByRole('tab', { name: 'Advanced' }).click();
  await it.panel.getByRole('button', { name: 'Change the CSS of this element' }).click();
  await expect(field(page)).toBeFocused();
  await check(page, 'css-element', { widths: [PHONE.width] });
  // Each of the three places can be reached, and nothing of them is cut off.
  expect(await pane(page).locator('.build-css-for').evaluate((one) => [one, ...one.children].every((each) => each.getBoundingClientRect().right <= innerWidth))).toBe(true);
  await pane(page).getByRole('button', { name: 'Close the CSS' }).click();
  await expect(pane(page)).toBeHidden();
});
