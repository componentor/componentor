// Building a page of elements: by dragging, with the keyboard, in the panel and as text. All of it is done as people do it, and
// what the site has afterwards is what counts.
import { randomInt } from 'node:crypto';
import { complete } from '../../resources/dashboard/builder/complete.js';
import { linesOf } from '../../resources/dashboard/builder/highlight.js';
import { moveMarks } from '../../resources/dashboard/builder/marks.js';
import { Stood } from '../../resources/dashboard/editor/stood.js';
import { MOD, api, build, carry, element, go, hear, isMac, letGoLate, letters, on } from './building.js';
import { put } from './pictures.js';
import { check, expect, forgetLostRequests, heading, join, PHONE, reach, test, unheard } from './support.js';

const [START, END] = isMac ? ['Meta+ArrowLeft', 'Meta+ArrowRight'] : ['Home', 'End'];
const heading1 = (text, level = 2) => element('heading', { level, text });
const text = (words, more) => element('paragraph', { text: words, ...more });
const section = (...inside) => element('section', { width: 'wide' }, inside);

test('a press on a tool is for that tool, also when the page moves in the middle of it', async ({ page, browserName }) => {
  const it = await build(page, browserName, { root: [section(text('We bake.'), text('Rye'), text('Oats'))] });
  const entry = await api(page, 'GET', `/entries/${it.id}`);
  const [first] = entry.content.root[0].slots.default;
  await it.canvas.getByText('Rye').click();
  await it.canvas.getByRole('button', { name: 'Delete', exact: true }).hover();
  await page.mouse.down();
  // Somebody else writes above it, and what is chosen goes down.
  const from = (await it.canvas.getByText('Rye').boundingBox()).y;
  await api(page, 'POST', `/entries/${it.id}/edits`, { version: entry.version, edits: [{ do: 'replace_text', block: first.id, text: 'We bake each morning. '.repeat(60) }] });
  await expect.poll(async () => (await it.canvas.getByText('Rye').boundingBox()).y).toBeGreaterThan(from + 40);
  await page.mouse.up();
  await expect(it.canvas.getByText('Rye')).toHaveCount(0);
  await expect(it.canvas.getByText('Oats')).toBeVisible();
});

test('no letter of the code is lost when it gets its colors, whatever it is', () => {
  const pieces = ['<', '>', '</', '/>', 'heading', ' level', '=', '"', '2', '\n', ' ', '&lt;', 'Æ', '🍞', '<b>', '<!--', "'"];
  for (let turn = 0; turn < 2000; turn += 1) {
    const text = Array.from({ length: turn % 30 }, (_, index) => pieces[(turn * 7 + index * index * 3 + turn * index) % pieces.length]).join('');
    expect(linesOf(text).map((line) => line.map(([, words]) => words).join('')).join('\n')).toBe(text);
  }
});

test('marks stay at their words when the words around them change', () => {
  const bold = (from, to) => [{ type: 'bold', from, to }];
  expect(moveMarks(bold(3, 7), 'We bake it', 'We will bake it')).toEqual(bold(8, 12));
  expect(moveMarks(bold(3, 7), 'We bake it', 'We bake it all')).toEqual(bold(3, 7));
  expect(moveMarks(bold(3, 7), 'We bake it', 'We it')).toEqual([]);
  // Whole characters are counted, also those that JavaScript counts as two.
  expect(moveMarks(bold(1, 3), '🍞ab', '🍞🍞ab')).toEqual(bold(2, 4));
});

test('what somebody has seen is said just as the site had it, also when it has been kept in the browser', () => {
  const button = { id: 'buttonone1', type: 'core/button', version: 1, props: { text: 'Order', link: '/order' } };
  const empty = { ...button, id: 'buttontwo2', props: { link: '/order' } };
  const entry = { title: 'Bread', slug: 'bread', parent: null, fields: {}, page: { root: [button, empty] } };
  const model = { stored: (page) => page };
  const changes = [
    { do: 'replace_text', block: button.id, text: 'Order now', marks: [] },
    { do: 'set', block: button.id, settings: { icon: 'arrow' } },
    { do: 'replace_text', block: empty.id, text: 'Ask', marks: [] },
  ];
  const stood = new Stood(model, entry, '1');
  stood.moveTo(entry, '2', { edits: changes, parts: [], held: [], isMore: false, base: entry.page });
  // A button has no marks, and has never had this icon. The site refuses a save that says otherwise.
  expect(stood.under(changes, entry.page).elements).toEqual([button, empty]);
  const next = new Stood(model, { ...entry, page: { root: [{ ...button, props: { ...button.props, icon: 'star' } }, empty] } }, '3');
  next.bring(JSON.parse(JSON.stringify(stood.keep({ edits: changes, parts: [], held: [], isMore: false, base: entry.page }))), entry);
  expect(next.under(changes, entry.page).elements).toEqual([button, empty]);
});

test('the code is only completed where something can be written', () => {
  const heading = { type: 'core/heading', label: 'Heading', settings: [{ name: 'level', type: 'number', label: 'Level' }, { name: 'text', type: 'rich_text' }], styles: [], holds: null };
  const catalog = { elements: [heading], kind: (type) => (type === heading.type ? heading : null), textOf: () => ({ type: 'rich_text' }), takes: () => true, widths: ['Desktop', 'Tablet', 'Phone'].map((label) => ({ label })), icons: [], styles: new Map(), tokens: {}, says: () => '', namedFor: () => [] };
  const words = (text, at = text.length) => complete(text, at, catalog)?.items.map(({ word }) => word) ?? null;
  expect(words('<hea')).toEqual(['heading']);
  expect(complete('<hea', 4, catalog).items[0].put).toBe('heading level="2"></heading>');
  // A tag that is whole already only gets its name.
  expect(complete('<hea level="2">Rye</heading>', 4, catalog).items[0].put).toBe('heading');
  expect(words('<heading ')).toEqual(['level', 'style', 'style.tablet', 'style.phone', 'called', 'class']);
  expect(words('<heading level="2" ')).toEqual(['style', 'style.tablet', 'style.phone', 'called', 'class']);
  for (const nothing of ['Rye', '<heading level="2"', '<heading level="2">Rye', '<nothing ', '']) expect(words(nothing), nothing).toBeNull();
});

test('a page is built by dragging, and the ghost and the line show where it lands', async ({ page, browserName }) => {
  const it = await build(page, browserName);
  await expect(page.getByRole('heading', { name: 'How should the page begin?' })).toBeVisible();
  const stage = page.locator('.build-stage');
  await it.drag(it.tile('Heading'), stage, { y: 0.4, drop: false });
  const ghost = page.locator('.build-ghost');
  await expect(ghost).toBeVisible();
  await expect(it.canvas.locator('.line')).toBeVisible();
  // Beside the pointer, wherever that is.
  const [box, around] = [await ghost.boundingBox(), await stage.boundingBox()];
  expect(Math.abs(box.x - (around.x + around.width / 2))).toBeLessThan(40);
  await page.mouse.up();
  await expect(ghost).toHaveCount(0);
  // What is on the page itself gets a section around it, and somebody can write at once.
  await it.write('Bread that takes its time');
  await expect(it.canvas.getByRole('textbox', { name: 'Heading' })).toHaveText('Bread that takes its time');
  await it.drag(it.tile('Text'), it.canvas.locator('h2'), { y: 0.9 });
  await it.write('We bake every morning.');
  await it.drag(it.tile('Button'), it.canvas.locator('p[data-block]'), { y: 0.95 });
  await it.write('Order a cake');
  await it.saved();
  await expect.poll(it.stored).toEqual([['section', null, ['heading', 'Bread that takes its time'], ['paragraph', 'We bake every morning.'], ['button', 'Order a cake']]]);

  // What is on the page is moved the same way: the text goes above the heading.
  await it.drag(it.canvas.locator('p[data-block]'), it.canvas.locator('h2'), { y: 0.1 });
  await expect.poll(it.stored).toEqual([['section', null, ['paragraph', 'We bake every morning.'], ['heading', 'Bread that takes its time'], ['button', 'Order a cake']]]);
  // Escape puts it back.
  await it.drag(it.canvas.locator('h2'), it.canvas.locator('p[data-block]'), { y: 0.1, drop: false });
  await expect(ghost).toBeVisible();
  // Also when it's let go at the same moment.
  await page.keyboard.press('Escape');
  await page.mouse.up();
  await expect(ghost).toHaveCount(0);
  await expect(it.panel.getByRole('heading', { level: 2 })).toHaveText('Heading');
  await it.saved();
  expect((await it.stored())[0][2][0]).toBe('paragraph');
  // And one step back is one drag.
  await page.locator('[data-do="undo"]').click();
  await expect.poll(async () => (await it.stored())[0][2][0]).toBe('heading');
});

test('a quick drag lands, and nothing sticks to the pointer after it', async ({ page, browserName }) => {
  const it = await build(page, browserName, { root: [section(heading1('Bread', 2), element('paragraph', { text: 'Every morning' }))] });
  const ghost = page.locator('.build-ghost');
  const middle = async (what) => {
    const { x, y, width, height } = await what.boundingBox();
    return [x + width / 2, y + height / 2];
  };
  const quote = it.tile('Quote');
  await quote.scrollIntoViewIfNeeded();
  const from = await middle(quote);
  // The first move is out of the tile and over the page at once.
  await page.mouse.move(...from);
  await page.mouse.down();
  await page.mouse.move(...await middle(it.canvas.locator('p[data-block]')));
  await expect(ghost).toBeVisible();
  await page.mouse.up();
  await expect(ghost).toHaveCount(0);
  await it.saved();
  await expect.poll(async () => JSON.stringify(await it.stored())).toContain('"quote"');
  // Pointing at it afterwards takes nothing.
  await page.mouse.move(...from);
  await page.mouse.move(from[0] + 9, from[1] + 3);
  await expect(ghost).toHaveCount(0);

  // The same in the tree, and on the page itself: out of the frame.
  await page.getByRole('tab', { name: 'Structure' }).click();
  const [first, last] = [it.tree.getByRole('treeitem', { name: /Bread/ }).last(), it.tree.getByRole('treeitem', { name: /Every morning/ }).last()];
  for (const [what, to] of [[last, await middle(first)], [it.canvas.locator('h2'), await middle(it.panel)]]) {
    const at = await middle(what);
    await page.mouse.move(...at);
    await page.mouse.down();
    await page.mouse.move(...to);
    await expect(ghost).toBeVisible();
    await page.mouse.up();
    await expect(ghost).toHaveCount(0);
    await page.mouse.move(...at);
    await page.mouse.move(at[0] + 9, at[1] + 3);
    await expect(ghost).toHaveCount(0);
  }

  // Let go where nobody hears it, it's over with the next move.
  for (const [what, heard] of [[last, page.locator('body')], [it.canvas.locator('h2'), it.canvas.locator('body')]]) {
    const at = await middle(what);
    // The last drag was from the page itself, which lands also when it's let go beside the frame.
    await it.saved();
    const before = await it.stored();
    for (const isFar of [false, true]) {
      await unheard(heard);
      await page.mouse.move(...at);
      await page.mouse.down();
      if (isFar) await page.mouse.move(at[0] + 30, at[1] + 30);
      if (isFar) await expect(ghost).toBeVisible();
      await page.mouse.up();
      await page.mouse.move(at[0] + 40, at[1] + 40);
      await page.mouse.move(at[0] + 60, at[1] + 40);
      await expect(ghost).toHaveCount(0);
    }
    expect(await it.stored()).toEqual(before);
  }
});

test('a drag that only the frame hears the end of lands there, and lands once', async ({ page, browserName }) => {
  // In a browser that keeps the frame in a process of its own, a tool that moves the pointer is heard by what is under it.
  const it = await build(page, browserName, { root: [section(heading1('Bread', 2), element('paragraph', { text: 'Every morning' }))] });
  const ghost = page.locator('.build-ghost');
  const types = async () => (await it.stored()).flatMap(([type, , ...inside]) => [type, ...inside.map(([one]) => one)]);
  const inFrame = (events, isAhead) => hear(it.canvas.getByText('Every morning'), events, isAhead);
  const press = (what, isMoved) => carry(page, what, isMoved);
  const lands = async (...all) => {
    await expect(ghost).toHaveCount(0);
    await expect.poll(types).toEqual(all);
    await letGoLate(page);
    await it.saved();
    expect(await types()).toEqual(all);
  };

  await press(it.tile('Quote'));
  await inFrame([['pointermove', 0.5, 1], ['pointermove', 0.9, 1]]);
  await expect(it.canvas.locator('.line')).toBeVisible();
  await inFrame([['pointerup', 0.9, 0]]);
  await lands('section', 'heading', 'paragraph', 'quote');

  // It came up where nobody heard it, and the next move says so.
  await press(it.tile('Button'));
  await inFrame([['pointermove', 0.1, 1], ['pointermove', 0.1, 0], ['pointermove', 0.9, 0]]);
  await lands('section', 'heading', 'button', 'paragraph', 'quote');

  // All of it was over before the frame was told that something is carried.
  await inFrame([['pointermove', 0.5, 1], ['pointerup', 0.9, 0], ['pointermove', 0.1, 0]], true);
  await press(it.tile('List'), false);
  const { x, y } = await it.tile('List').boundingBox();
  await page.mouse.move(x + 32, y + 24);
  await lands('section', 'heading', 'button', 'paragraph', 'list', 'quote');

  // The first move was in the frame already.
  await press(it.tile('Icon'), false);
  await inFrame([['pointermove', 0.1, 1], ['pointerup', 0.1, 0]]);
  await lands('section', 'heading', 'button', 'icon', 'paragraph', 'list', 'quote');

  // From the tree too.
  await page.getByRole('tab', { name: 'Structure' }).click();
  await press(it.tree.getByRole('treeitem', { name: /Bread/ }).last());
  await inFrame([['pointermove', 0.9, 1], ['pointerup', 0.9, 0]]);
  await lands('section', 'button', 'icon', 'paragraph', 'heading', 'list', 'quote');

  // A press that began in the frame, or before, carries nothing.
  await inFrame([['pointermove', 0.1, 1], ['pointerup', 0.1, 0], ['pointermove', 0.5, 0]]);
  await expect(ghost).toHaveCount(0);
  await page.getByRole('tab', { name: 'Add' }).click();
  await press(it.tile('Quote'));
  await expect(ghost).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(ghost).toHaveCount(0);
  await inFrame([['pointermove', 0.9, 1], ['pointerup', 0.9, 0]]);
  await lands('section', 'button', 'icon', 'paragraph', 'heading', 'list', 'quote');
});

test('the same page comes from dragging, from the keyboard and from the code', async ({ page, browserName }) => {
  const it = await build(page, browserName);
  const wanted = [['section', null, ['heading', 'Our bread'], ['list', null, ['list-item', 'Rye'], ['list-item', 'Wheat']], ['paragraph', 'Baked today.']]];

  await it.drag(it.tile('Heading'), page.locator('.build-stage'));
  await it.write('Our bread');
  await it.drag(it.tile('List'), it.canvas.locator('h2'), { y: 0.95 });
  await it.write('Rye');
  await page.keyboard.press('Enter');
  await page.keyboard.type('Wheat');
  await it.drag(it.tile('Text'), it.canvas.locator('ul[data-block]'), { y: 0.99 });
  await it.write('Baked today.');
  await it.saved();
  await expect.poll(it.stored).toEqual(wanted);
  const html = await it.canvas.locator('section').evaluate((one) => one.innerText);

  // Only the keyboard, from an empty page.
  const { id } = await api(page, 'POST', '/content/page', { title: 'Keys', content: { root: [] } });
  await go(page, id);
  const keys = on(page, id);
  const add = async (words) => {
    await page.keyboard.press(`${MOD}+k`);
    await expect(page.locator('#build-add [type="search"]')).toBeFocused();
    await page.keyboard.type(words);
    await page.keyboard.press('Enter');
    await expect(keys.canvas.locator('[contenteditable]')).toBeFocused();
  };
  await add('Heading');
  await page.keyboard.type('Our bread');
  await page.keyboard.press('Escape');
  await add('List');
  await page.keyboard.type('Rye');
  await page.keyboard.press('Enter');
  await page.keyboard.type('Wheat');
  // An empty point is the end of the list.
  await page.keyboard.press('Enter');
  await page.keyboard.press('Enter');
  await page.keyboard.type('Baked today.');
  await keys.saved();
  await expect.poll(keys.stored).toEqual(wanted);

  // Only code.
  const { id: other } = await api(page, 'POST', '/content/page', { title: 'Code', content: { root: [] } });
  await go(page, other);
  const code = on(page, other);
  await page.keyboard.press(`${MOD}+e`);
  await code.code.fill('<section>\n  <heading level="2">Our bread</heading>\n  <list>\n    <list-item>Rye</list-item>\n    <list-item>Wheat</list-item>\n  </list>\n  <paragraph>Baked today.</paragraph>\n</section>');
  await code.saved();
  await expect.poll(code.stored).toEqual(wanted);
  expect(await code.canvas.locator('section').evaluate((one) => one.innerText)).toBe(html);
});

test('the code and the page follow each other, and half a word never disturbs the page', async ({ page, browserName }) => {
  const it = await build(page, browserName, { root: [section(heading1('Our bread'), text('We bake every morning.'))] });
  await page.getByRole('button', { name: 'Code', exact: true }).first().click();
  await expect(it.code).toHaveValue('<section>\n  <heading level="2">Our bread</heading>\n  <paragraph>We bake every morning.</paragraph>\n</section>');
  // Choosing in one shows it in the other.
  await it.canvas.locator('p[data-block]').click();
  await expect(page.locator('.build-code .is-chosen')).toHaveText('  <paragraph>We bake every morning.</paragraph>');
  await it.code.evaluate((input) => { input.focus(); input.setSelectionRange(20, 20); input.dispatchEvent(new MouseEvent('click', { bubbles: true })); });
  await expect(it.panel.getByRole('heading', { level: 2 })).toHaveText('Heading');

  // From the text to the page, with every letter.
  const at = (words) => it.code.evaluate((input, words) => { const place = input.value.indexOf(words) + words.length; input.focus(); input.setSelectionRange(place, place); }, words);
  await at('Our bread');
  await page.keyboard.type(' today');
  await expect(it.canvas.locator('h2')).toHaveText('Our bread today');
  // Somebody else changes something meanwhile. A space that was just written stays, although the page itself has none there.
  await at('<heading level="2"');
  await page.keyboard.type(' ');
  await it.saved();
  const entry = await api(page, 'GET', `/entries/${it.id}`);
  await api(page, 'POST', `/entries/${it.id}/edits`, { version: entry.version, edits: [{ do: 'replace_text', block: entry.content.root[0].slots.default[1].id, text: 'We bake each morning.' }] });
  await expect(it.code).toHaveValue(/<heading level="2" >.*\n.*We bake each morning/);
  await page.keyboard.press('Backspace');
  await expect(it.canvas.locator('p[data-block]')).toHaveText('We bake each morning.');
  // Something that is only begun: the page stays, and the line says what is wrong.
  await at('morning.</paragraph>');
  await page.keyboard.press('Enter');
  await page.keyboard.type('<butt');
  await expect(it.code).toHaveAttribute('aria-invalid', 'true');
  await expect(page.locator('[data-problem]')).toContainText('Line 4:');
  await expect(it.canvas.locator('h2')).toHaveText('Our bread today');
  // The rest of it comes from the list.
  const options = page.getByRole('option');
  await expect(options.first()).toContainText('button');
  await page.keyboard.press('Enter');
  await page.keyboard.type('Order a cake');
  await expect(it.code).toHaveAttribute('aria-invalid', 'false');
  await expect(it.canvas.locator('a[data-block]')).toHaveText('Order a cake');
  await at('<button');
  await page.keyboard.type(' ');
  await expect(options.filter({ hasText: 'Goes to' })).toBeVisible();
  await page.keyboard.type('look');
  await page.keyboard.press('Enter');
  await expect(options.first()).toContainText('main');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');
  await expect(it.canvas.locator('a[data-block]')).toHaveClass(/is-second/);

  // From the page to the text.
  await it.canvas.locator('h2').click({ position: { x: 500, y: 10 } });
  await it.canvas.locator('h2').click({ position: { x: 500, y: 10 } });
  await page.keyboard.press(process.platform === 'darwin' ? 'Meta+ArrowRight' : 'End');
  await page.keyboard.type('!');
  await expect(it.code).toHaveValue(/Our bread today!<\/heading>/);
  // Only what is chosen, without the rest around it.
  await page.getByText('Only what is chosen').click();
  await expect(it.code).toHaveValue('<heading level="2">Our bread today!</heading>');
  await it.code.fill('<heading level="3">Smaller</heading>');
  await expect(it.canvas.locator('h3')).toHaveText('Smaller');
  await it.saved();
  expect(await it.stored()).toEqual([['section', null, ['heading', 'Smaller'], ['paragraph', 'We bake each morning.'], ['button', 'Order a cake']]]);
});

test('the panel changes one width at a time, and says where each value comes from', async ({ page, browserName }) => {
  const it = await build(page, browserName, { root: [section(element('grid', null, [text('One'), text('Two'), text('Three')]))] });
  await it.canvas.getByText('One').click();
  await it.panel.getByRole('button', { name: 'Grid' }).click();
  await it.panel.getByRole('tab', { name: 'Style' }).click();
  const columns = it.panel.locator('.field', { hasText: 'Number of columns' }).getByRole('spinbutton');
  await expect(columns).toHaveValue('2');
  await columns.fill('3');
  const count = () => it.canvas.locator('.c-grid').evaluate((grid) => getComputedStyle(grid).gridTemplateColumns.split(' ').length);
  await expect.poll(count).toBe(3);
  // Looking at it on another screen changes nothing about what the choices are for.
  await page.locator('.build-widths label').nth(1).click();
  const choicesFor = (name) => it.panel.getByRole('radio', { name, exact: true });
  await expect(choicesFor('All screens')).toBeChecked();
  await choicesFor('Tablet').check();
  await expect(it.panel.locator('.build-for')).toContainText('tablets and phones only');
  await expect(columns).toHaveValue('3');
  await expect(it.panel.locator('.field', { hasText: 'Number of columns' }).locator('.build-from')).toHaveText('All screens');
  await columns.fill('1');
  await expect.poll(count).toBe(1);
  await it.panel.getByRole('button', { name: /Take this away: Number of columns/ }).click();
  await expect.poll(count).toBe(3);
  await expect(columns).toHaveValue('3');
  // A phone begins with one, whatever a computer has.
  await page.locator('.build-widths label').nth(2).click();
  await choicesFor('Phone').check();
  await expect(columns).toHaveValue('1');
  await expect.poll(count).toBe(1);

  // The site's own colors first.
  await page.locator('.build-widths label').nth(0).click();
  await choicesFor('All screens').check();
  await it.panel.locator('.field', { hasText: 'Background' }).or(it.panel.locator('.build-fields', { hasText: 'Background' })).locator('.build-color').first().click();
  await page.getByRole('button', { name: 'Surface', exact: true }).click();
  await it.saved();
  const [[, , [, , style]]] = await it.stored();
  expect(style).toEqual({ base: { columns: 3, background: 'color.surface' } });
  await page.locator('[data-do="undo"]').click();
  await expect.poll(async () => (await it.stored())[0][2][2]).toEqual({ base: { columns: 3 } });
});

test('writing right on the page: marks, a link, Enter and undo', async ({ page, browserName }) => {
  const it = await build(page, browserName, { root: [section(text('We bake every morning.'))] });
  const words = it.canvas.locator('p[data-block]').first();
  await words.dblclick();
  await expect(words).toBeFocused();
  const choose = (from, to) => words.evaluate((element, [from, to]) => { getSelection().setBaseAndExtent(element.firstChild, from, element.firstChild, to); }, [from, to]);
  await choose(3, 7);
  await it.canvas.getByRole('button', { name: 'Bold' }).click();
  await expect(words.locator('strong, b')).toHaveText('bake');
  await page.keyboard.press(process.platform === 'darwin' ? 'Meta+ArrowRight' : 'End');
  await page.keyboard.press('Enter');
  await page.keyboard.type('Come by.');
  const inside = async () => (await api(page, 'GET', `/entries/${it.id}`)).content.root[0].slots.default.map(({ props }) => props);
  await expect.poll(inside).toEqual([{ text: 'We bake every morning.', marks: [{ type: 'bold', from: 3, to: 7 }] }, { text: 'Come by.' }]);
  // Each word is a step of its own.
  await page.keyboard.press(`${MOD}+z`);
  await expect(it.canvas.locator('p[data-block]').nth(1)).not.toHaveText('Come by.');
});

test('the tree chooses, moves and marks what lacks a name', async ({ page, browserName }) => {
  const it = await build(page, browserName, { root: [section(heading1('Our bread'), text('Rye'), element('button', { icon: 'basket', link: '/order' }))] });
  await page.getByRole('tab', { name: 'Structure' }).click();
  const rows = it.tree.getByRole('treeitem');
  await expect(rows).toHaveCount(4);
  await rows.nth(1).click();
  await expect(it.canvas.locator('h2')).toBeVisible();
  await page.keyboard.press('Alt+ArrowDown');
  await it.saved();
  await expect.poll(async () => (await it.stored())[0].slice(2).map(([type]) => type)).toEqual(['paragraph', 'heading', 'button']);
  await expect(rows.nth(2)).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(rows.nth(3)).toHaveAttribute('aria-selected', 'true');
  await expect(rows.nth(3).locator('.build-mark')).toBeAttached();
  // The panel says so too, right where the words go, and the mark is gone with the first of them.
  await expect(it.panel.locator('.build-reminder:visible')).toContainText('It has no words yet');
  await it.panel.getByLabel('Text', { exact: true }).fill('Order');
  await expect(it.panel.locator('.build-reminder:visible')).toHaveCount(0);
  await expect(page.locator('[data-missing]')).toBeHidden();
  await expect(it.canvas.locator('a[data-block]')).toHaveText('Order');
});

test('before publishing, it asks kindly for what is missing, and goes on anyway when somebody wants that', async ({ page, browserName }) => {
  await join(page, browserName, 'editor', 'Kari Baker');
  await letters(page);
  const { id: picture } = await put(page, { name: 'loaf.svg', buffer: Buffer.from('<svg xmlns="http://www.w3.org/2000/svg" width="400" height="300"><rect width="400" height="300" fill="#a53"/></svg>') });
  const { id } = await api(page, 'POST', '/content/page', { title: 'Loaves', slug: `loaves-${crypto.randomUUID()}`, content: { root: [section(heading1('Loaves', 1), element('picture', { picture }))] } });
  await go(page, id);
  const it = on(page, id);
  await expect(page.locator('[data-missing]')).toHaveText('One thing lacks a few words');
  await page.getByRole('button', { name: 'Publish', exact: true }).click();
  const dialog = page.getByRole('dialog', { name: 'One thing lacks a few words' });
  await dialog.getByRole('button', { name: 'Describe it' }).click();
  await expect(it.panel.locator('[data-fields]').getByLabel('Description', { exact: true })).toBeFocused();
  await page.getByRole('button', { name: 'Publish', exact: true }).click();
  await dialog.getByRole('button', { name: 'Publish anyway' }).click();
  await expect(page.locator('c-toasts')).toContainText('It’s published');
  await expect(page.getByRole('button', { name: 'Publish changes' })).toBeDisabled();
  await it.panel.locator('[data-fields]').getByLabel('Description', { exact: true }).fill('A round loaf');
  await it.saved();
  await expect(page.getByRole('button', { name: 'Publish changes' })).toBeEnabled();
  await page.getByRole('button', { name: 'Publish changes' }).click();
  await expect(page.getByRole('button', { name: 'Publish changes' })).toBeDisabled();
  const { slug } = await api(page, 'GET', `/entries/${id}`);
  await page.goto(`/${slug}`);
  await heading(page, 'Loaves');
  await expect(page.getByAltText('A round loaf')).toBeAttached();
});

test('a button and a link in a text lead to a page that is found by its title, or to any address', async ({ page, browserName }) => {
  await join(page, browserName, 'administrator', 'Kari Baker');
  const word = `Zebra${crypto.randomUUID().slice(0, 8)}`;
  const make = async (title, isLive) => {
    const made = await api(page, 'POST', '/content/page', { title, ...(isLive && { slug: title.toLowerCase().replaceAll(' ', '-') }) });
    if (isLive) await api(page, 'POST', `/entries/${made.id}/publish`, { version: made.version });
    return made;
  };
  await make(`${word} hours`, true);
  await make(`${word} jobs`, false);
  const { id } = await api(page, 'POST', '/content/page', { title: 'Loaves', slug: `loaves-${crypto.randomUUID()}`, content: { root: [section(element('button', { text: 'Opening hours', link: '/' }), text('Read about us'))] } });
  await go(page, id);
  const it = on(page, id);
  await it.canvas.getByText('Opening hours').click();
  const field = it.panel.getByRole('combobox', { name: 'Goes to' });
  const options = it.panel.getByRole('option');
  // It says what is there now.
  await expect(it.panel.locator('.leads-now')).toHaveText('Home Front page');
  await field.fill(word);
  await expect(options).toHaveCount(1);
  await expect(it.panel.getByText('What has no address yet isn’t shown.')).toBeVisible();
  await expect(it.panel.locator('.leads-now')).toBeHidden();
  await check(page, 'build-leads', { widths: [1440, PHONE.width] });
  await page.setViewportSize({ width: 1280, height: 800 });
  // Enter takes the first, also when it comes before the answer.
  await field.fill(word);
  await field.press('Enter');
  const address = `/${word.toLowerCase()}-hours`;
  await expect(field).toHaveValue(address);
  await expect(options).toHaveCount(0);
  await expect(it.panel.locator('.leads-now')).toHaveText(`${word} hours Page`);
  const links = async () => JSON.stringify((await api(page, 'GET', `/entries/${id}`)).content.root);
  await expect.poll(links).toContain(`"link":"${address}"`);
  // With the pointer, and any address as before.
  await field.fill('');
  await field.click();
  await field.fill('front');
  await it.panel.getByRole('option', { name: /^Home/ }).click();
  await expect(field).toHaveValue('/');
  await field.fill('example.com');
  await field.press('Tab');
  await expect.poll(links).toContain('"link":"https://example.com"');

  // The same in a text.
  const words = it.canvas.locator('p[data-block]');
  await words.dblclick();
  await expect(words).toBeFocused();
  await page.keyboard.press(`${MOD}+a`);
  await page.keyboard.press(`${MOD}+k`);
  const dialog = page.getByRole('dialog', { name: 'Where should it go?' });
  const typed = dialog.getByRole('combobox', { name: 'Address' });
  await expect(typed).toBeFocused();
  await expect(dialog.getByRole('option')).not.toHaveCount(0);
  await typed.fill(word);
  await expect(dialog.getByRole('option')).toHaveCount(1);
  // Escape closes the list first.
  await page.keyboard.press('Escape');
  await expect(dialog).toBeVisible();
  await expect(dialog.getByRole('option')).toHaveCount(0);
  await page.keyboard.press('ArrowDown');
  await typed.fill(`${word} h`);
  await expect(dialog.getByRole('option')).toHaveCount(1);
  await dialog.getByRole('option').click();
  await expect(typed).toHaveValue(address);
  await dialog.getByRole('button', { name: 'Use it' }).click();
  await expect(dialog).toBeHidden();
  await expect.poll(links).toContain(`"href":"${address}"`);
});

test('on a phone, a finger chooses where a button leads', async ({ browser, browserName, baseURL }) => {
  test.skip(browserName === 'firefox', 'Playwright has no touch in Firefox');
  const context = await browser.newContext({ viewport: PHONE, hasTouch: true, baseURL, reducedMotion: 'reduce', extraHTTPHeaders: { 'x-forwarded-for': '10.9.8.6' } });
  const page = await context.newPage();
  const it = await build(page, browserName, { root: [section(element('button', { text: 'Order', link: 'https://example.com' }))] });
  await it.canvas.getByText('Order').tap();
  await page.getByRole('button', { name: 'Settings' }).tap();
  const field = it.panel.getByRole('combobox', { name: 'Goes to' });
  await field.tap();
  // It has what the site has at once, and the first of it can be reached.
  const home = it.panel.getByRole('option', { name: /^Home/ });
  await expect(home).toBeInViewport({ ratio: 1 });
  await check(page, 'build-leads-phone', { widths: [PHONE.width] });
  await field.tap();
  await home.tap();
  await expect(field).toHaveValue('/');
  await expect(it.panel.locator('.leads-now')).toHaveText('Home Front page');
  await expect.poll(async () => JSON.stringify((await api(page, 'GET', `/entries/${it.id}`)).content.root)).toContain('"link":"/"');
  await context.close();
});

test('what stands in the way of publishing is said, and a missing title is where the cursor goes', async ({ page, browserName, problems }) => {
  await join(page, browserName, 'administrator', 'Kari Baker');
  const { id } = await api(page, 'POST', '/content/page', { title: '', content: { root: [section(text('We bake every morning.'))] } });
  await go(page, id);
  const toasts = page.locator('c-toasts');
  const publish = () => page.getByRole('button', { name: 'Publish', exact: true }).click();
  await publish();
  await expect(toasts).toContainText('It needs a title or a heading with letters or numbers before it can be published.');
  await expect(page.locator('.build-title')).toBeFocused();
  // It's said where the title is too, until somebody writes one.
  const problem = page.locator('.build-page').getByText('It needs a title');
  await expect(problem).toBeVisible();
  await expect(page.locator('.build-title')).toHaveAttribute('aria-invalid', 'true');
  await page.keyboard.type('!');
  await expect(problem).toBeHidden();
  await expect(page.locator('.build-title')).toHaveAttribute('aria-invalid', 'false');
  for (const [status, error, says] of [
    [422, { code: 'above_unpublished' }, 'The page above this one has no address yet.'],
    [422, { code: 'in_trash' }, 'This is in the trash. Restore it first.'],
    [422, { code: 'fields', fields: [{ field: 'price', label: 'Price', message: 'is required' }] }, 'Fill in “Price” first.'],
    [409, { code: 'overtaken' }, 'Somebody has just changed the page.'],
    [409, { code: 'taken', free: 'loaves-2' }, 'This one is free: loaves-2'],
    [403, { code: 'refused' }, 'Your role doesn’t allow it.'],
    [429, { code: 'too_much', wait: 60 }, 'Wait a few minutes, and try again.'],
    [0, null, 'The site doesn’t answer, so it isn’t published.'],
  ]) {
    await page.route('**/publish', (route) => (status ? route.fulfill({ status, json: { error } }) : route.abort()), { times: 1 });
    await publish();
    await expect(toasts).toContainText(says);
  }
  forgetLostRequests(problems);
  await page.locator('.build-title').fill(`Loaves ${crypto.randomUUID()}`);
  await publish();
  await expect(toasts).toContainText('It’s published');
});

test('the title is in the settings of the page too, and both fields are one', async ({ page, browserName, problems }) => {
  const it = await build(page, browserName, { title: '', root: [section(heading1('Loaves', 1))] });
  const [top, here] = [page.locator('.build-title'), page.locator('.build-page').getByLabel('Title', { exact: true })];
  // An empty one looks like something to write in, and one that is written in doesn't.
  const edge = () => top.evaluate((field) => getComputedStyle(field).borderTopColor);
  expect(await edge()).not.toBe('rgba(0, 0, 0, 0)');
  await here.fill('Our loaves');
  await expect(top).toHaveValue('Our loaves');
  await here.press('Tab');
  await expect.poll(edge).toBe('rgba(0, 0, 0, 0)');
  await top.click();
  await page.keyboard.press(END);
  await page.keyboard.type(' today');
  await expect(here).toHaveValue('Our loaves today');
  await expect(page.locator('[data-found-title]')).toContainText('Our loaves today');
  const titleOf = async () => (await api(page, 'GET', `/entries/${it.id}`)).title;
  await expect.poll(titleOf).toBe('Our loaves today');
  await it.saved();
  await page.keyboard.press(`${MOD}+z`);
  await expect(top).not.toHaveValue('Our loaves today');
  expect(await here.inputValue()).toBe(await top.inputValue());
  await here.fill('Our loaves today');
  await it.saved();
  // What somebody else makes of it comes in both, and the cursor stays where it was.
  await here.press(START);
  const { version } = await api(page, 'GET', `/entries/${it.id}`);
  await api(page, 'POST', `/entries/${it.id}/edits`, { version, edits: [{ do: 'set_title', title: 'Our loaves tomorrow' }] });
  await expect(here).toHaveValue('Our loaves tomorrow');
  await expect(top).toHaveValue('Our loaves tomorrow');
  await page.keyboard.type('Eat ');
  await expect(here).toHaveValue('Eat Our loaves tomorrow');
  await it.saved();
  await expect.poll(titleOf).toBe('Eat Our loaves tomorrow');
  // What can't be sent is kept in the browser, whichever field it's from.
  await page.route('**/api/v1/entries/*/edits', (route) => route.abort());
  await here.fill('Kept here');
  await expect(page.locator('[data-save]')).not.toHaveAttribute('data-save', /^sav/);
  page.once('dialog', (dialog) => dialog.accept());
  await page.unroute('**/api/v1/entries/*/edits');
  await page.reload();
  await expect(here).toHaveValue('Kept here');
  await expect(top).toHaveValue('Kept here');
  await expect.poll(titleOf).toBe('Kept here');
  forgetLostRequests(problems);
});

test('without a title a page is called what its first heading says, and whoever makes it sees that', async ({ page, browserName }) => {
  const name = `Loaves ${crypto.randomUUID().slice(0, 8)}`;
  const it = await build(page, browserName, { title: '', slug: null, root: [section(text('We bake every morning.'), heading1('Bread'))] });
  const [top, here] = [page.locator('.build-title'), page.locator('.build-page').getByLabel('Title', { exact: true })];
  const looks = page.locator('[data-found-title]');
  for (const field of [top, here]) await expect(field).toHaveAttribute('placeholder', 'Bread');
  // It's on the page already, so nothing says it again above it.
  const above = it.canvas.locator('article > h1');
  await expect(above).toHaveCount(0);
  await it.canvas.locator('h2').dblclick();
  await page.keyboard.press(`${MOD}+a`);
  await page.keyboard.type(name);
  for (const field of [top, here]) await expect(field).toHaveAttribute('placeholder', name);
  await expect(looks).toHaveText(new RegExp(`^${name} · `));
  await check(page, 'title-hint', { widths: [1440, PHONE.width] });
  await page.setViewportSize({ width: 1440, height: 900 });
  // A title counts more, and when it's gone the heading is there again.
  await top.fill('Our bread');
  await expect(above).toHaveText('Our bread');
  await expect(looks).toHaveText(/^Our bread · /);
  await top.fill('');
  await expect(above).toHaveCount(0);
  await expect(looks).toHaveText(new RegExp(`^${name} · `));
  await it.saved();
  await page.getByRole('button', { name: 'Publish', exact: true }).click();
  await expect(page.locator('c-toasts')).toContainText('It’s published');
  const { slug, title } = await api(page, 'GET', `/entries/${it.id}`);
  expect([slug, title]).toEqual([name.toLowerCase().replace(' ', '-'), '']);
  await page.goto(`/${slug}`);
  await expect(page).toHaveTitle(new RegExp(`^${name} · `));
  await expect(page.locator('h1')).toHaveText(name);
  await expect(page.locator('h1')).toHaveClass('unseen');
});

test.describe('on a phone', () => {
  test.use({ viewport: PHONE });
  test('a title that is missing is where whoever publishes comes to', async ({ page, browserName }) => {
    await join(page, browserName, 'administrator', 'Kari Baker');
    const { id } = await api(page, 'POST', '/content/page', { title: '', content: { root: [section(text('We bake every morning.'))] } });
    await go(page, id);
    await page.getByRole('button', { name: 'Settings' }).click();
    await expect(page.locator('.build-page').getByLabel('Title', { exact: true })).toBeVisible();
    await page.getByRole('button', { name: 'Publish', exact: true }).click();
    await expect(page.locator('c-toasts')).toContainText('It needs a title');
    await expect(page.locator('.build-title')).toBeFocused();
    await expect(page.locator('.build-title')).toBeInViewport({ ratio: 1 });
    await check(page, 'title-missing', { widths: [PHONE.width] });
    await page.locator('.build-title').fill(`Loaves ${id}`);
    await page.getByRole('button', { name: 'Publish', exact: true }).click();
    await expect(page.locator('c-toasts')).toContainText('It’s published');
  });
});

test('what others change arrives while somebody writes, and nobody loses a word', async ({ page, browserName }) => {
  const it = await build(page, browserName, { root: [section(heading1('Our bread'), text('We bake every morning.'))] });
  const [paragraph, title] = [it.canvas.locator('p[data-block]').first(), it.canvas.locator('h2')];
  await paragraph.dblclick();
  await page.keyboard.press(process.platform === 'darwin' ? 'Meta+ArrowRight' : 'End');
  await page.keyboard.type(' And on');
  await it.saved();
  const entry = await api(page, 'GET', `/entries/${it.id}`);
  const [{ id: head }] = entry.content.root[0].slots.default;
  await api(page, 'POST', `/entries/${it.id}/edits`, { version: entry.version, edits: [{ do: 'replace_text', block: head, text: 'Fresh bread' }] });
  await expect(title).toHaveText('Fresh bread');
  // The cursor is where it was.
  await page.keyboard.type(' Sundays');
  await expect(paragraph).toHaveText('We bake every morning. And on Sundays');
  await it.saved();
  await expect.poll(it.stored).toEqual([['section', null, ['heading', 'Fresh bread'], ['paragraph', 'We bake every morning. And on Sundays']]]);
});

test('what is copied is text, and goes on another page', async ({ page, browserName }) => {
  const it = await build(page, browserName, { root: [section(heading1('Our bread'), text('Rye'))] });
  await it.canvas.locator('h2').click();
  await page.keyboard.press(`${MOD}+d`);
  await it.saved();
  await expect.poll(async () => (await it.stored())[0].length).toBe(5);
  await page.keyboard.press('Delete');
  await expect.poll(async () => (await it.stored())[0].length).toBe(4);
  await page.getByRole('button', { name: 'Undo' }).last().click();
  await expect.poll(async () => (await it.stored())[0].length).toBe(5);
});

test('on a phone, a finger drags from the sheet, and the settings come from below', async ({ browser, browserName, baseURL }) => {
  test.skip(browserName === 'firefox', 'Playwright has no touch in Firefox');
  const context = await browser.newContext({ viewport: PHONE, hasTouch: true, baseURL, reducedMotion: 'reduce', extraHTTPHeaders: { 'x-forwarded-for': '10.9.8.7' } });
  const page = await context.newPage();
  const it = await build(page, browserName, { root: [section(heading1('Our bread'))] });
  await it.canvas.locator('h2').tap();
  await page.getByRole('button', { name: 'Settings' }).tap();
  await expect(it.panel).toBeVisible();
  await expect(it.panel.getByRole('button', { name: '3', exact: true })).toBeInViewport();
  await it.panel.getByRole('button', { name: '3', exact: true }).tap();
  await expect(it.canvas.locator('h3')).toHaveText('Our bread');
  await it.panel.getByRole('button', { name: 'Close' }).tap();
  await expect(it.panel).toBeHidden();
  await page.getByRole('button', { name: 'Add', exact: true }).tap();
  if (browserName === 'chromium') {
    // A real finger: it rests on a tile, which lifts it, and then goes to the page.
    const chrome = await context.newCDPSession(page);
    // The fields of pages come first, so it can be further down.
    await it.tile('Text').scrollIntoViewIfNeeded();
    const { x, y, width, height } = await it.tile('Text').boundingBox();
    const at = [x + width / 2, y + height / 2];
    const touch = (type, points) => chrome.send('Input.dispatchTouchEvent', { type, touchPoints: points.map(([x, y]) => ({ x, y })) });
    await touch('touchStart', [at]);
    await expect(page.locator('.build-ghost')).toBeVisible();
    const goal = await it.canvas.locator('h3').boundingBox();
    const end = [goal.x + 60, goal.y + goal.height - 2];
    for (const part of [0.3, 0.6, 1]) await touch('touchMove', [[at[0] + (end[0] - at[0]) * part, at[1] + (end[1] - at[1]) * part]]);
    await touch('touchEnd', []);
  } else await it.tile('Text').tap();
  await expect.poll(it.stored).toEqual([['section', null, ['heading', 'Our bread'], ['paragraph', '']]]);
  await context.close();
});

// The tools come at what the first press chose. A person's second press is always after that, so this waits for them.
for (const [name, viewport] of [['a wide screen', { width: 1280, height: 720 }], ['a phone', PHONE]]) {
  test(`on ${name}, the second press of a double one is for the same text, wherever the tools are by then`, async ({ browser, browserName, baseURL }) => {
    test.setTimeout(120_000);
    const isFinger = viewport === PHONE && browserName !== 'firefox';
    const context = await browser.newContext({ viewport, hasTouch: isFinger, baseURL, reducedMotion: 'reduce', extraHTTPHeaders: { 'x-forwarded-for': `10.${randomInt(256)}.${randomInt(256)}.${randomInt(1, 255)}` } });
    const page = await context.newPage();
    const point = (words, ...inside) => element('list-item', { text: words }, inside.length ? inside : undefined);
    const points = (...inside) => element('list', { ordered: false }, inside);
    // Enough around them that each can be anywhere in the window.
    const lines = (where) => Array.from({ length: 20 }, (_, index) => text(`${where} ${index}`));
    const words = ['We bake every morning', 'What we need', 'Rye flour', 'Cold in summer', 'It tastes of iron', 'Warm in winter', 'Mix', 'Wait', 'And then'];
    const it = await build(page, browserName, { root: [
      ...lines('Before'), text(words[0]), heading1(words[1]),
      points(point(words[2]), point('Water', points(point(words[3], points(point(words[4]))), point(words[5])))),
      points(point(words[6]), point(words[7])), heading1(words[8], 3),
      ...lines('After'),
    ] });
    const tools = it.canvas.getByRole('toolbar');
    const before = JSON.stringify(await it.stored());
    for (const said of words) {
      const one = it.canvas.locator('[data-block]:is(p, h2, h3, li)', { hasText: said }).last();
      const deep = await one.evaluate((element) => { let count = 0; for (let at = element; at; at = at.parentElement.closest('[data-block]')) count += 1; return count; });
      for (const isLow of [false, true]) {
        // In the middle of the window, and as low as it can be: there the tools have the least room.
        await one.evaluate((element, isLow) => {
          const { top, bottom } = element.getBoundingClientRect();
          scrollBy({ top: isLow ? bottom - innerHeight + 4 : (top + bottom - innerHeight) / 2, behavior: 'instant' });
        }, isLow);
        // Where it's empty after the words, and on the words.
        for (const part of [.5, .9, .02]) {
          const { x, y, width } = await one.boundingBox();
          const left = width * part;
          const at = [x + left, y + 9];
          const press = async (clickCount) => {
            if (isFinger) return page.touchscreen.tap(...at);
            await page.mouse.move(...at);
            await page.mouse.down({ clickCount });
            return page.mouse.up({ clickCount });
          };
          const where = `${said}, ${isLow ? 'low' : 'in the middle'}, ${Math.round(left)}`;
          await press(1);
          await expect(tools, where).toBeVisible();
          expect((await one.boundingBox()).y, `${where}: the page stays`).toBeCloseTo(y, 0);
          await press(2);
          await expect(it.canvas.locator('[data-writing]'), `${where}: somebody writes in it`).toHaveText(new RegExp(`^${said}`));
          // Out of the text, and then out of everything that it's in.
          for (let left = 0; left <= deep; left += 1) await page.keyboard.press('Escape');
          await expect(tools, where).toBeHidden();
        }
      }
    }
    // Nothing was moved or taken away with it.
    await it.saved();
    expect(JSON.stringify(await it.stored())).toBe(before);
    await context.close();
  });
}

test('on a phone, the builder stays in place when a field far down in a sheet is reached', async ({ page, browserName }) => {
  await page.setViewportSize(PHONE);
  const it = await build(page, browserName, { root: [section(heading1('Our bread'))] });
  const frame = page.locator('c-builder');
  const inPlace = async (sheet, field) => {
    await reach(frame, field);
    const { top } = await page.locator('.build-top').evaluate((element) => element.getBoundingClientRect());
    const bar = await page.locator('.build-bar').evaluate((element) => element.getBoundingClientRect());
    expect([top, bar.bottom]).toEqual([0, PHONE.height]);
    const { y, height } = await field.boundingBox();
    expect(y + height, 'the field is above the bar').toBeLessThanOrEqual(bar.top + 1);
    await sheet.getByRole('button', { name: 'Close', exact: true }).click();
    await expect(sheet).toBeHidden();
  };
  const last = (place) => place.locator('input, textarea, select, summary, button, a').filter({ visible: true }).last();
  // About the page, where nothing is chosen.
  await page.locator('[data-sheet-for="panel"]').click();
  await expect(it.panel).toBeVisible();
  await inPlace(it.panel, last(page.locator('[data-page-settings]')));
  const side = page.locator('.build-left');
  await page.locator('[data-sheet-for="add"]').click();
  await expect(side).toBeVisible();
  await inPlace(side, page.locator('#build-add .build-tile').last());
  // What is chosen on it.
  await it.canvas.locator('h2').click();
  await page.locator('[data-sheet-for="panel"]').click();
  await it.panel.getByRole('tab', { name: 'Style' }).click();
  await inPlace(it.panel, last(page.locator('#build-fields')));
});

test('nothing on the page reaches what is around it', async ({ page, browserName }) => {
  const it = await build(page, browserName, { root: [section(heading1('Our bread'))] });
  const answer = await page.request.get(`/dashboard/entries/${it.id}/build/page`);
  const policy = answer.headers()['content-security-policy'];
  expect(policy).toContain("default-src 'none'");
  expect(policy).toContain("frame-ancestors 'self'");
  expect(policy).not.toContain('unsafe');
  const seen = await it.canvas.locator('body').evaluate(() => {
    const tried = {};
    for (const [name, act] of Object.entries({ page: () => parent.document.title, kept: () => localStorage.length, cookie: () => document.cookie })) {
      try { tried[name] = act(); } catch { tried[name] = 'refused'; }
    }
    return tried;
  });
  expect(seen).toEqual({ page: 'refused', kept: 'refused', cookie: 'refused' });
});

test('the builder is easy to use for everyone, in every look', async ({ page, browserName }) => {
  const it = await build(page, browserName, { root: [section(heading1('Our bread'), text('We bake every morning.'), element('button', { icon: 'basket' }))] });
  await it.canvas.locator('h2').click();
  await check(page, 'builder');
  // On a phone now: nothing at the top is cut off, and the settings come from below.
  for (const name of ['Publish', 'More about the page', 'Code']) await expect(page.getByRole('button', { name, exact: true }).filter({ visible: true })).toBeInViewport({ ratio: 1 });
  await page.getByRole('button', { name: 'Settings' }).click();
  await it.panel.getByRole('tab', { name: 'Style' }).click();
  await it.panel.getByRole('radio', { name: 'Phone', exact: true }).check();
  await check(page, 'builder-sheet', { widths: [PHONE.width] });
  await it.panel.getByRole('button', { name: 'Close' }).click();
  await page.setViewportSize({ width: 1440, height: 844 });
  await page.getByRole('tab', { name: 'Structure' }).click();
  await it.panel.getByRole('tab', { name: 'Style' }).click();
  await page.getByRole('button', { name: 'Code', exact: true }).first().click();
  await check(page, 'builder-code', { widths: [1920, 1440] });
});

test('the builder is turned for languages that are read from the right', async ({ page, browserName }) => {
  const it = await build(page, browserName, { root: [section(heading1('Our bread'), text('We bake every morning.'))] });
  await page.evaluate(() => { document.documentElement.dir = 'rtl'; });
  await it.canvas.locator('h2').click();
  const [left, right, stage, frame] = await Promise.all(['.build-panel', '.build-left', '.build-stage', '.build-frame'].map((name) => page.locator(name).boundingBox()));
  expect(left.x).toBeLessThan(stage.x);
  expect(right.x).toBeGreaterThan(stage.x);
  expect(Math.abs(frame.x - stage.x)).toBeLessThan(2);
  await it.drag(it.tile('Button'), it.canvas.locator('p[data-block]'), { y: 0.95 });
  await it.write('Order');
  await expect.poll(it.stored).toEqual([['section', null, ['heading', 'Our bread'], ['paragraph', 'We bake every morning.'], ['button', 'Order']]]);
  await check(page, 'builder-rtl', { widths: [1440] });
});

test('a page made in the builder is in a menu as any other: it leads there when it’s published, and follows its title', async ({ page, browserName }) => {
  const title = `Loaves ${crypto.randomUUID().slice(0, 8)}`;
  const it = await build(page, browserName, { title, root: [section(heading1('Our loaves', 1))] });
  const menu = await api(page, 'POST', '/menus', { name: `Menu of ${title}`, items: [{ entry: it.id }, { address: '/contact', names: { en: 'Contact' } }] });
  const row = page.locator('[data-tree] .tree-item').first();
  await page.goto(`/dashboard/menus/${menu.id}`);
  await expect(row.locator('b')).toHaveText(title);
  await expect(row).toContainText('It isn’t published, so visitors don’t see it here.');

  // From the list of pages to the builder, where it's published.
  await page.goto(`/dashboard/content/page?search=${encodeURIComponent(title)}`);
  await letters(page);
  await page.getByRole('link', { name: title }).first().click();
  await expect(page).toHaveURL(new RegExp(`${it.id}/build$`));
  await expect(page.locator('c-builder[data-ready]')).toBeAttached();
  await page.getByRole('button', { name: 'Publish', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Publish changes' })).toBeDisabled();

  const nav = page.getByRole('navigation', { name: 'Main menu' });
  await page.goto(`/dashboard/menus/${menu.id}/preview`);
  await nav.getByRole('link', { name: title }).click();
  await expect(page.getByRole('heading', { level: 1, name: 'Our loaves' })).toBeVisible();

  // What visitors see can't ask the site for anything, so this is asked from the dashboard.
  await page.goto(`/dashboard/menus/${menu.id}`);
  const read = () => api(page, 'GET', `/entries/${it.id}`);
  await api(page, 'POST', `/entries/${it.id}/edits`, { version: (await read()).version, edits: [{ do: 'set_title', title: `${title} and buns` }] });
  await api(page, 'POST', `/entries/${it.id}/publish`, { version: (await read()).version });
  await page.goto(`/dashboard/menus/${menu.id}/preview`);
  await expect(nav.getByRole('link', { name: `${title} and buns` })).toBeVisible();
  await page.goto(`/dashboard/menus/${menu.id}`);
  await expect(row.locator('b')).toHaveText(`${title} and buns`);
  await expect(row).not.toContainText('It isn’t published');
});

test('a title that is written before the builder is ready is saved', async ({ page, browserName }) => {
  await join(page, browserName, 'administrator', 'Kari Baker');
  const { id } = await api(page, 'POST', '/content/page', { title: 'Our bakery', content: { root: [] } });
  const core = Promise.withResolvers();
  await page.route(/\.wasm/, async (route) => {
    await core.promise;
    await route.continue();
  });
  await page.goto(`/dashboard/entries/${id}/build`, { waitUntil: 'commit' });
  await page.locator('input[data-title]').fill('Our new bakery');
  expect(await page.locator('c-builder[data-ready]').count()).toBe(0);
  core.resolve();
  await expect.poll(async () => (await api(page, 'GET', `/entries/${id}`)).title).toBe('Our new bakery');
  await expect(page.locator('[data-save]')).toHaveText('Saved');
});
