// Pictures in posts and pages (record 0009, build step 3): putting them in, describing and moving them, what is asked before
// publishing, and what visitors get. The library itself is tested in library.spec.js.
import { drawing, film, photo, put } from './pictures.js';
import { check, expect, forgetLostRequests, heading, join, notice, PHONE, press, reach, test, unheard } from './support.js';

const MOD = process.platform === 'darwin' ? 'Meta' : 'Control';
const MOVE = 'Move: drag, or use the arrow keys';
const button = (within, name) => within.getByRole('button', { name, exact: true });
const text = (page) => page.getByRole('textbox', { name: 'Content' });
const figures = (page) => text(page).locator('figure');
const figure = (page, name) => page.getByRole('figure', { name, exact: true });
const main = (page) => page.getByRole('figure', { name: /^Main picture/ });
const ready = (page) => expect(page.locator('c-editor[data-ready]')).toBeAttached();
const saved = (page) => expect(page.locator('[data-save]')).toHaveText('Saved');
const paragraph = (text) => ({ type: 'core/paragraph', props: { text } });
const picture = ({ id }, more) => ({ type: 'core/picture', props: { picture: id, ...more } });

const api = (page, method, path, body) => page.evaluate(async ([method, path, body]) => {
  const answer = await fetch(`/api/v1${path}`, { method, headers: body ? { 'content-type': 'application/json' } : {}, body: body && JSON.stringify(body) });
  return answer.status === 204 ? null : answer.json();
}, [method, path, body]);

async function open(page, root = [], more = {}) {
  const entry = await api(page, 'POST', '/content/post', { title: 'Bread', content: { root }, ...more });
  expect(entry.error).toBeUndefined();
  await page.goto(`/dashboard/entries/${entry.id}`);
  await ready(page);
  return entry;
}
const stored = (page, { id }) => api(page, 'GET', `/entries/${id}`);
/** What is stored, in order: words, or what a picture is called here. */
const outline = async (page, entry) => (await stored(page, entry)).content.root.map(({ type, props }) => (type === 'core/picture' ? `[${props.description || props.caption}]` : props.text));
/** The same on the screen. */
const shown = (page) => text(page).evaluate((root) => [...root.children].map((one) => (one.matches('figure') ? `[${one.querySelector('[data-description]').value}]` : one.textContent)));

/** Drag or paste files as another program does. */
const transfer = (page, target, event, { files = [], html = '', words = '', x = 0, y = 0 }) => target.evaluate((element, [event, files, html, words, clientX, clientY]) => {
  const dataTransfer = new DataTransfer();
  for (const [name, type, bytes] of files) dataTransfer.items.add(new File([Uint8Array.from(atob(bytes), (letter) => letter.charCodeAt(0))], name, { type }));
  if (html) dataTransfer.setData('text/html', html);
  if (words) dataTransfer.setData('text/plain', words);
  const how = { bubbles: true, cancelable: true };
  if (event !== 'paste') {
    element.dispatchEvent(new DragEvent(event, { ...how, dataTransfer, clientX, clientY }));
    return;
  }
  // Firefox gives a new event an empty clipboard.
  const pasted = new Event('paste', how);
  Object.defineProperty(pasted, 'clipboardData', { value: dataTransfer });
  element.dispatchEvent(pasted);
}, [event, files.map(({ name, mimeType, buffer }) => [name, mimeType, buffer.toString('base64')]), html, words, x, y]);

/** Put the cursor after these words. The keys for it differ between systems. */
const caret = async (page, words) => {
  const line = text(page).getByText(words, { exact: true });
  await line.click();
  await line.evaluate(({ firstChild: node }) => getSelection().setBaseAndExtent(node, node.length, node, node.length));
};

/** Uploads wait until the answer is called. */
async function hold(page) {
  const waiting = [];
  let isOpen = false;
  await page.route('**/api/v1/media?name=*', async (route) => {
    if (!isOpen) await new Promise((go) => waiting.push(go));
    await route.continue();
  });
  return () => {
    isOpen = true;
    waiting.splice(0).forEach((go) => go());
  };
}

test('a picture comes in by the button, from a file, and writing goes on while it uploads', async ({ page, browserName }) => {
  await join(page, browserName, 'author', 'Pia Picture');
  const entry = await open(page, [paragraph('one'), paragraph('two')]);
  const go = await hold(page);
  await caret(page, 'one');
  await button(page, 'Picture').click();
  const empty = text(page).locator('figure[data-state="empty"]');
  await expect(empty).toBeFocused();
  await check(page, 'post-empty-picture');
  await page.setViewportSize({ width: 1280, height: 800 });
  await empty.getByLabel('Choose a file').setInputFiles(photo('loaf.png'));
  const uploading = text(page).locator('figure[data-state="uploading"]');
  await expect(uploading.locator('canvas')).toBeVisible();
  await expect(uploading.getByRole('progressbar', { name: 'Uploading' })).toBeVisible();
  await caret(page, 'two');
  await page.keyboard.type(' and more');
  await saved(page);
  // What isn't there yet is nowhere but here.
  await expect.poll(() => outline(page, entry)).toEqual(['one', 'two and more']);
  await check(page, 'post-uploading');
  await page.setViewportSize({ width: 1280, height: 800 });
  await uploading.locator('[data-description]').evaluate((field) => field.checkVisibility()).then((isOpen) => expect(isOpen).toBe(false));
  go();
  const placed = text(page).locator('figure[data-state="placed"]');
  await expect(placed.locator('img')).toBeVisible();
  await saved(page);
  const { content, pictures } = await stored(page, entry);
  expect(content.root.map(({ type }) => type)).toEqual(['core/paragraph', 'core/picture', 'core/paragraph']);
  expect(content.root[1].props.picture).toBe(pictures[0].id);

  // One undo takes the picture away, though it came in steps. One redo brings it back whole.
  await text(page).getByText('two and more').click();
  for (let times = 0; times < 4 && await figures(page).count(); times += 1) await button(page, 'Undo').click();
  await expect(figures(page)).toHaveCount(0);
  await button(page, 'Redo').click();
  await expect(placed.locator('img')).toBeVisible();
  await saved(page);
  expect((await stored(page, entry)).content.root).toHaveLength(3);
});

test('pictures are dropped between lines, with a ghost and a line, and in an empty place', async ({ page, browserName }) => {
  await join(page, browserName, 'author', 'Dina Dropper');
  const entry = await open(page, [paragraph('one'), paragraph('two'), paragraph('three')]);
  const two = await text(page).getByText('two').boundingBox();
  const files = [photo('a.png'), photo('b.png')];
  await transfer(page, text(page), 'dragover', { files, x: two.x + 40, y: two.y + 2 });
  await expect(page.locator('.ghost')).toHaveText('2 pictures');
  const line = await page.locator('.drop-line').boundingBox();
  expect(line.y).toBeLessThanOrEqual(two.y);
  await transfer(page, text(page), 'drop', { files, x: two.x + 40, y: two.y + 2 });
  await expect(page.locator('.ghost, .drop-line')).toHaveCount(0);
  await expect(text(page).locator('figure[data-state="placed"]')).toHaveCount(2);
  await saved(page);
  await expect.poll(() => outline(page, entry)).toEqual(['one', '[]', '[]', 'two', 'three']);

  // The main picture has an empty place of its own.
  const place = main(page);
  const box = await place.boundingBox();
  await transfer(page, place.locator('[data-ways]'), 'dragover', { files: [files[0]], x: box.x + 40, y: box.y + 40 });
  await expect(place).toHaveClass(/is-over/);
  await transfer(page, place.locator('[data-ways]'), 'drop', { files: [files[0]], x: box.x + 40, y: box.y + 40 });
  await expect(place).toHaveAttribute('data-state', 'placed');
  await saved(page);
  const { fields, pictures } = await stored(page, entry);
  expect(pictures.map(({ id }) => id)).toContain(fields.main_picture.picture);
});

test('a file is pasted, and pictures from other sites are left out and never loaded', async ({ page, browserName }) => {
  const asked = [];
  page.on('request', (request) => request.url().includes('elsewhere.example') && asked.push(request.url()));
  await join(page, browserName, 'author', 'Pål Paste');
  const entry = await open(page, [paragraph('one')]);
  await caret(page, 'one');
  // A picture that is copied from a web page has its address too.
  await transfer(page, text(page), 'paste', { files: [photo('copied.png')], html: '<img src="https://elsewhere.example/a.png">' });
  await expect(text(page).locator('figure[data-state="placed"]')).toHaveCount(1);
  await caret(page, 'one');
  await transfer(page, text(page), 'paste', { html: '<p>first</p><p><img src="https://elsewhere.example/b.png" alt="B"></p><p>second <img src="//elsewhere.example/c.png"></p>', words: 'first second' });
  await expect(page.locator('[data-notice="left-out"]')).toContainText('2 pictures were left out');
  await saved(page);
  await expect.poll(() => outline(page, entry)).toEqual(['onefirst', 'second', '[]']);
  expect(JSON.stringify((await stored(page, entry)).content)).not.toContain('elsewhere');
  expect(asked).toEqual([]);
});

test('a picture that is cut and pasted is the same one, with everything that is said about it', async ({ page, browserName }) => {
  await join(page, browserName, 'author', 'Kari Cutter');
  const loaf = await put(page, photo('loaf.png'));
  const entry = await open(page, [paragraph('one'), picture(loaf, { description: 'A loaf', caption: 'Baked today', width: 'wide' }), paragraph('two')]);
  const [, before] = (await stored(page, entry)).content.root;
  await figure(page, 'Picture: A loaf').focus();
  // Browsers only give a page the clipboard after a real key, so the same transfer goes in both events.
  const html = await page.evaluate(() => {
    const clipboardData = new DataTransfer();
    const cut = new Event('cut', { bubbles: true, cancelable: true });
    Object.defineProperty(cut, 'clipboardData', { value: clipboardData });
    document.activeElement.dispatchEvent(cut);
    return clipboardData.getData('text/html');
  });
  expect(html).toContain('A loaf');
  await expect(figures(page)).toHaveCount(0);
  await caret(page, 'two');
  await transfer(page, text(page), 'paste', { html });
  await saved(page);
  const root = (await stored(page, entry)).content.root;
  expect(root.at(-1)).toEqual(before);
});

test('the window for pictures stays in place when the last one is reached', async ({ page, browserName }) => {
  await page.setViewportSize({ ...PHONE, height: 480 });
  await join(page, browserName, 'author', 'Lars Last');
  for (let index = 0; index < 5; index += 1) await put(page, photo(`last-${index}-${browserName}.png`, { note: index }));
  await open(page);
  await button(page, 'Picture').click();
  await button(figures(page), 'From the library').click();
  const picker = page.getByRole('dialog', { name: 'Choose a picture' });
  await expect(picker.getByRole('radio').nth(4)).toBeAttached();
  // The last one of those that are there now. More of them come when it's reached.
  await reach(picker, picker.locator(`[value="${await picker.getByRole('radio').last().getAttribute('value')}"]`));
  await expect(picker.getByRole('searchbox')).toBeInViewport();
});

test('a picture is picked from the library, with its description', async ({ page, browserName }) => {
  await join(page, browserName, 'author', 'Lise Library');
  const name = `satchel-${browserName}`;
  const { id, version } = await put(page, photo(`${name}.png`));
  await api(page, 'POST', `/media/${id}/change`, { version, description: 'A brown satchel' });
  const sign = await put(page, drawing(`${name}-sign.svg`));
  const entry = await open(page);
  await button(page, 'Picture').click();
  await button(figures(page), 'From the library').click();
  const picker = page.getByRole('dialog', { name: 'Choose a picture' });
  await expect(picker.getByRole('radio').first()).toBeAttached();
  await expect(button(picker, 'Use it')).toBeDisabled();
  await picker.getByRole('searchbox').fill(name);
  await expect(picker.getByRole('radio')).toHaveCount(2);
  await check(page, 'post-picker');
  await page.setViewportSize({ width: 1280, height: 800 });
  await picker.getByRole('radio', { name: `${name}.png` }).focus();
  await page.keyboard.press('Space');
  await button(picker, 'Use it').click();
  await expect(figure(page, 'Picture: A brown satchel')).toBeFocused();
  await saved(page);
  await expect.poll(() => outline(page, entry)).toEqual(['[A brown satchel]']);

  // Another one in its place, and back.
  await button(figure(page, 'Picture: A brown satchel'), 'Replace').click();
  await picker.getByRole('searchbox').fill(`${name}-sign`);
  await expect(picker.getByRole('radio')).toHaveCount(1);
  await picker.locator('.tile').dblclick();
  await expect(picker).toBeHidden();
  await expect(figures(page).locator('.is-drawing img')).toBeVisible();
  await saved(page);
  expect((await stored(page, entry)).content.root[0].props.picture).toBe(sign.id);
  await button(page.locator('.toast'), 'Undo').click();
  await expect(figure(page, 'Picture: A brown satchel')).toBeVisible();
  await saved(page);
  expect((await stored(page, entry)).content.root[0].props.picture).toBe(id);
});

test('a broken connection and a blocked file are said in the picture, and nothing broken is saved', async ({ page, browserName, problems }) => {
  await join(page, browserName, 'author', 'Bo Broken');
  const entry = await open(page, [paragraph('one')]);
  await page.route('**/api/v1/media?name=*', (route) => route.abort());
  await caret(page, 'one');
  await transfer(page, text(page), 'paste', { files: [photo('lost.png')] });
  const failed = text(page).locator('figure[data-state="failed"]');
  await expect(failed).toContainText('The connection was lost');
  await check(page, 'post-upload-broke');
  await page.setViewportSize({ width: 1280, height: 800 });
  // Publishing waits for an answer.
  await press(page, 'Publish');
  await expect(failed).toBeFocused();
  expect((await stored(page, entry)).status).toBe('draft');
  await expect.poll(() => outline(page, entry)).toEqual(['one']);
  await page.unroute('**/api/v1/media?name=*');
  await button(failed, 'Try again').click();
  await expect(text(page).locator('figure[data-state="placed"]')).toHaveCount(1);
  forgetLostRequests(problems);
  await caret(page, 'one');
  await transfer(page, text(page), 'paste', { files: [drawing('bad.svg', '<script/>')] });
  await expect(failed).toContainText('It has a script inside');
  await expect(button(failed, 'Try again')).toBeHidden();
  await button(failed, 'Cancel').click();
  await caret(page, 'one');
  await transfer(page, text(page), 'paste', { files: [{ name: 'notes.txt', mimeType: 'text/plain', buffer: Buffer.from('x') }] });
  await expect(failed).toContainText('We couldn’t find a picture in this file');
  await button(failed, 'Cancel').click();
  await expect(figures(page)).toHaveCount(1);
  await saved(page);
  await expect.poll(() => outline(page, entry)).toEqual(['one', '[]']);
});

test('a picture that is too large is made smaller, and that is said with the way back', async ({ page, browserName }) => {
  await join(page, browserName, 'author', 'Stine Smaller');
  const entry = await open(page, [paragraph('one')]);
  await caret(page, 'one');
  await transfer(page, text(page), 'paste', { files: [photo('wide.png', { width: 2400, height: 1200 })] });
  await expect(text(page).locator('figure[data-state="placed"]')).toHaveCount(1);
  const toast = page.locator('.toast');
  await expect(toast).toContainText('We made the picture smaller so it fits: 2,000 × 1,000.');
  await check(page, 'post-made-smaller', { widths: [PHONE.width] });
  await saved(page);
  const [picture] = (await stored(page, entry)).content.root.slice(-1);
  expect((await api(page, 'GET', `/media/${picture.props.picture}`)).picture.file).toMatchObject({ width: 2000, height: 1000 });
});

test('publishing waits for a picture that is on its way', async ({ page, browserName }) => {
  await join(page, browserName, 'author', 'Vera Waiter');
  const entry = await open(page, [paragraph('one')]);
  const go = await hold(page);
  await caret(page, 'one');
  await transfer(page, text(page), 'paste', { files: [photo('slow.png')] });
  await expect(text(page).locator('figure[data-state="uploading"]')).toBeVisible();
  await press(page, 'Publish');
  await expect(page.locator('[data-notice="waiting"]')).toBeVisible();
  expect((await stored(page, entry)).status).toBe('draft');
  go();
  const reminder = page.getByRole('dialog', { name: '1 picture has no description' });
  await expect(reminder).toContainText('Those who can’t see it, and search engines, don’t know what it shows.');
  await button(reminder, 'Publish anyway').click();
  await notice(page).toContainText('It’s published.');
  expect((await stored(page, entry)).content.root).toHaveLength(2);
});

test('a picture is dragged with a ghost, and a line shows where it lands', async ({ page, browserName }) => {
  await join(page, browserName, 'author', 'Dag Dragger');
  const loaf = await put(page, photo('loaf.png'));
  const entry = await open(page, [paragraph('one'), picture(loaf, { description: 'loaf' }), paragraph('two'), paragraph('three')]);
  const moved = figure(page, 'Picture: loaf');
  await moved.evaluate((element) => element.scrollIntoView({ block: 'center' }));
  const grab = async () => {
    const { x, y } = await moved.locator('.picture-shot').boundingBox();
    await page.mouse.move(x + 200, y + 200);
    await page.mouse.down();
    return { x: x + 200, y: y + 200 };
  };
  const below = async () => {
    const { y, height } = await text(page).getByText('two').boundingBox();
    return y + height;
  };
  let at = await grab();
  await page.mouse.move(at.x + 20, at.y, { steps: 3 });
  const ghost = page.locator('.ghost');
  await expect(ghost.locator('img')).toBeVisible();
  const from = await ghost.boundingBox();
  await page.mouse.move(at.x + 50, at.y + 30);
  const to = await ghost.boundingBox();
  expect([Math.round(to.x - from.x), Math.round(to.y - from.y)]).toEqual([30, 30]);
  await expect(page.locator('.drop-line')).toBeAttached();
  // At the edges of the window all of it is still there.
  const { width, height } = page.viewportSize();
  for (const [x, y] of [[width - 3, 300], [width - 3, height - 3], [2, 2]]) {
    await page.mouse.move(x, y, { steps: 3 });
    const box = await ghost.boundingBox();
    expect([box.x >= 0, box.y >= 0, box.x + box.width <= width, box.y + box.height <= height], `${x}, ${y}`).toEqual([true, true, true, true]);
  }
  await page.keyboard.press('Escape');
  await expect(ghost).toHaveCount(0);
  await page.mouse.up();
  expect(await shown(page)).toEqual(['one', '[loaf]', 'two', 'three']);
  await moved.evaluate((element) => element.scrollIntoView({ block: 'center' }));
  at = await grab();
  await page.mouse.move(at.x + 20, await below(), { steps: 5 });
  await page.mouse.up();
  await expect(page.locator('.ghost, .drop-line')).toHaveCount(0);
  expect(await shown(page)).toEqual(['one', 'two', '[loaf]', 'three']);
  await expect(moved).toBeFocused();
  await expect(page.locator('[data-announce]')).toContainText('Moved');
  await saved(page);
  await expect.poll(() => outline(page, entry)).toEqual(['one', 'two', '[loaf]', 'three']);
  await page.keyboard.press(`${MOD}+z`);
  expect(await shown(page)).toEqual(['one', '[loaf]', 'two', 'three']);

  // Let go where nobody hears it, it's over with the next move.
  await moved.evaluate((element) => element.scrollIntoView({ block: 'center' }));
  await unheard(page.locator('body'));
  at = await grab();
  await page.mouse.move(at.x + 20, await below());
  await expect(ghost).toBeVisible();
  await page.mouse.up();
  await page.mouse.move(at.x + 30, await below());
  await expect(page.locator('.ghost, .drop-line')).toHaveCount(0);
  expect(await shown(page)).toEqual(['one', '[loaf]', 'two', 'three']);
});

test('everything about a picture works with the keyboard alone', async ({ page, browserName }) => {
  await join(page, browserName, 'author', 'Kim Keys');
  const loaf = await put(page, photo('loaf.png'));
  const entry = await open(page, [paragraph('one'), picture(loaf), paragraph('two')]);
  const it = figures(page);
  // The arrows go into the picture and out of it, and never past it.
  await caret(page, 'one');
  await page.keyboard.press('ArrowDown');
  await expect(it).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(text(page)).toBeFocused();
  await page.keyboard.type('2');
  expect(await shown(page)).toEqual(['one', '[]', '2two']);
  await page.keyboard.press('Backspace');
  await page.keyboard.press('ArrowUp');
  await expect(it).toBeFocused();

  await page.keyboard.press('Enter');
  await expect(button(it, MOVE)).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(button(it, MOVE)).toBeFocused();
  await expect(page.locator('[data-announce]')).toContainText('Moved down');
  expect(await shown(page)).toEqual(['one', 'two', '[]']);
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowRight');
  await expect(button(it, 'Wider than the text')).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(button(it, 'Wider than the text')).toHaveAttribute('aria-pressed', 'true');
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('Enter');
  await expect(it.getByRole('textbox', { name: 'Description' })).toBeFocused();
  await page.keyboard.type('A loaf on a board');
  await expect(it).toHaveAccessibleName('Picture: A loaf on a board');
  await page.keyboard.press('Escape');
  await expect(it).toBeFocused();
  await button(it, 'Caption').press('Enter');
  await page.keyboard.type('Baked today');
  await saved(page);
  await check(page, 'post-described');
  await page.setViewportSize({ width: 1280, height: 800 });
  expect((await stored(page, entry)).content.root[2].props).toEqual({ picture: loaf.id, description: 'A loaf on a board', decorative: false, caption: 'Baked today', width: 'wide' });
  // Enter in the caption goes on below, also when nothing is there yet.
  await page.keyboard.press('Enter');
  await page.keyboard.type('Welcome');
  expect(await shown(page)).toEqual(['one', 'two', '[A loaf on a board]', 'Welcome']);
  await it.focus();
  await page.keyboard.press('Delete');
  await expect(it).toHaveCount(0);
  await expect(text(page)).toBeFocused();
  await button(page.locator('.toast'), 'Undo').click();
  await expect(it).toBeFocused();
  await saved(page);
  await expect.poll(() => outline(page, entry)).toEqual(['one', 'two', '[A loaf on a board]', 'Welcome']);
  // Undo takes back what was written about it too.
  const isDescribed = () => it.evaluateAll((all) => !all.length || Boolean(all[0].querySelector('[data-description]').value));
  for (let times = 0; times < 15 && await isDescribed(); times += 1) await page.keyboard.press(`${MOD}+z`);
  await expect(it).toHaveAccessibleName('Picture');
});

test('publishing asks for the descriptions that are missing, and never demands them', async ({ page, browserName }) => {
  await join(page, browserName, 'author', 'Rita Reminded');
  const [loaf, mug, line] = [await put(page, photo('loaf.png')), await put(page, photo('mug.png')), await put(page, photo('line.png'))];
  const entry = await open(page, [picture(loaf), paragraph('one'), picture(line, { decorative: true })], { fields: { main_picture: mug.id } });
  await expect(button(page, '2 without a description')).toBeVisible();
  await button(page, '2 without a description').click();
  await expect(main(page).getByRole('textbox', { name: 'Description' })).toBeFocused();
  await press(page, 'Publish');
  const reminder = page.getByRole('dialog', { name: '2 pictures have no description' });
  await expect(reminder).toContainText('Those who can’t see them, and search engines, don’t know what they show.');
  await check(page, 'post-reminder');
  await page.setViewportSize({ width: 1280, height: 800 });
  await button(reminder, 'Cancel').click();
  expect((await stored(page, entry)).status).toBe('draft');
  await press(page, 'Publish');
  await reminder.getByRole('textbox', { name: 'Description' }).first().fill('A mug');
  await expect(button(reminder, 'Publish anyway')).toBeVisible();
  await reminder.getByRole('textbox', { name: 'Description' }).last().fill('A loaf');
  await button(reminder, 'Publish').click();
  await notice(page).toContainText('It’s published.');
  const { status, fields, content } = await stored(page, entry);
  expect([status, fields.main_picture.description, content.root[0].props.description]).toEqual(['publish', 'A mug', 'A loaf']);
  await expect(button(page, 'All have a description')).toBeDisabled();
});

test('the main picture is chosen, shown when shared, and taken away', async ({ page, browserName }) => {
  await join(page, browserName, 'author', 'Mona Main');
  const mug = await put(page, photo('mug.png'));
  const entry = await open(page);
  await expect(main(page)).toHaveAttribute('data-state', 'empty');
  await main(page).getByLabel('Choose a file').setInputFiles(photo('new.png'));
  await expect(main(page)).toHaveAttribute('data-state', 'placed');
  await expect(page.locator('[data-shared] img')).toBeVisible();
  await check(page, 'post-main');
  await page.setViewportSize({ width: 1280, height: 800 });
  await main(page).focus();
  await button(main(page), 'Replace').click();
  const picker = page.getByRole('dialog', { name: 'Choose a picture' });
  await picker.locator('.tile').filter({ has: page.locator(`[value="${mug.id}"]`) }).dblclick();
  await saved(page);
  await expect.poll(async () => (await stored(page, entry)).fields.main_picture.picture).toBe(mug.id);
  await main(page).focus();
  await page.keyboard.press('Delete');
  await expect(main(page)).toHaveAttribute('data-state', 'empty');
  await expect(page.locator('[data-shared] img')).toHaveCount(0);
  await saved(page);
  expect((await stored(page, entry)).fields.main_picture).toBeUndefined();
  await button(page.locator('.toast'), 'Undo').click();
  await expect(main(page)).toHaveAttribute('data-state', 'placed');
});

test('a picture in the trash leaves an empty place until it is restored, and a replaced one is new everywhere', async ({ page, browserName }) => {
  await join(page, browserName, 'editor', 'Tor Trash');
  const loaf = await put(page, photo('loaf.png'));
  const entry = await open(page, [paragraph('one'), picture(loaf, { description: 'A loaf' })]);
  await press(page, 'Publish');
  await notice(page).toContainText('It’s published.');
  // The library knows where it's used, and the open page hears what happens to it.
  await expect.poll(async () => (await api(page, 'GET', `/media/uses?ids=${loaf.id}`)).entries.map(({ title }) => title)).toEqual(['Bread']);
  await api(page, 'POST', `/media/${loaf.id}/trash`, {});
  await expect(figures(page)).toHaveAttribute('data-state', 'gone');
  await expect(figures(page)).toContainText('“loaf.png” is in the trash. Visitors see nothing here.');
  await check(page, 'post-gone');
  await page.setViewportSize({ width: 1280, height: 800 });
  const visitor = await page.context().newPage();
  await visitor.goto((await stored(page, entry)).slug ? `/post/${(await stored(page, entry)).slug}` : '/');
  await expect(visitor.locator('article img, main img')).toHaveCount(0);
  await expect(visitor.locator('svg.empty')).toHaveCount(1);
  await button(figures(page), 'Restore').click();
  await expect(figures(page)).toHaveAttribute('data-state', 'placed');
  await visitor.reload();
  const before = await visitor.locator('main img').getAttribute('src');
  await page.evaluate(async ([id, bytes]) => {
    const body = Uint8Array.from(atob(bytes), (letter) => letter.charCodeAt(0));
    await fetch(`/api/v1/media/${id}/replace`, { method: 'POST', headers: { 'content-type': 'application/octet-stream' }, body });
  }, [loaf.id, photo('new.png').buffer.toString('base64')]);
  await expect.poll(() => figures(page).locator('img').getAttribute('src')).not.toBe(before);
  await visitor.reload();
  expect(await visitor.locator('main img').getAttribute('src')).not.toBe(before);
});

test('a picture that is deleted before the page is saved is taken away, and the rest is saved', async ({ page, browserName }) => {
  await join(page, browserName, 'editor', 'Gro Gone');
  const loaf = await put(page, photo('loaf.png'));
  const entry = await open(page, [paragraph('one')]);
  await api(page, 'POST', `/media/${loaf.id}/trash`, {});
  await api(page, 'DELETE', `/media/${loaf.id}`, {});
  await caret(page, 'one');
  const said = JSON.stringify({ picture: loaf.id, description: 'x' }).replaceAll('"', '&quot;');
  await transfer(page, text(page), 'paste', { html: `<p> two</p><figure data-picture="${said}"></figure>` });
  await expect(page.locator('[data-notice="lost"]')).toContainText('was deleted for good');
  await saved(page);
  expect((await outline(page, entry))[0]).toBe('onetwo');
  await expect(figures(page)).toHaveCount(0);
});

test('two people work with the same pictures, and lose nothing', async ({ page, browser, browserName, baseURL }) => {
  await join(page, browserName, 'editor', 'Kari Writer');
  const loaf = await put(page, photo('loaf.png'));
  const entry = await open(page, [paragraph('one'), picture(loaf, { description: 'loaf' }), paragraph('two')]);
  const other = await browser.newContext({ baseURL });
  const window = await other.newPage();
  await join(window, browserName, 'editor', 'Ola Other');
  await window.goto(`/dashboard/entries/${entry.id}`);
  await ready(window);
  // One is uploading while the other describes and moves.
  const go = await hold(page);
  await caret(page, 'two');
  await transfer(page, text(page), 'paste', { files: [photo('mine.png')] });
  await expect(text(page).locator('figure[data-state="uploading"]')).toBeVisible();
  const theirs = figures(window).first();
  await theirs.focus();
  await button(theirs, 'Caption').click();
  await window.keyboard.type('Theirs');
  await expect(figures(page).first().getByRole('textbox', { name: 'Caption' })).toHaveValue('Theirs');
  await expect(text(page).locator('figure[data-state="uploading"]')).toBeVisible();
  await figures(page).first().focus();
  await button(figures(page).first(), 'Description').click();
  await page.keyboard.press(`${MOD}+a`);
  await page.keyboard.type('Mine');
  go();
  await expect(text(page).locator('figure[data-state="placed"]')).toHaveCount(2);
  await saved(page);
  await expect(figures(window)).toHaveCount(2);
  await expect(theirs).toHaveAccessibleName('Picture: Mine');
  const { props } = (await stored(page, entry)).content.root[1];
  expect([props.description, props.caption]).toEqual(['Mine', 'Theirs']);
  await other.close();
});

test('someone who may not upload uses the library', async ({ page, browser, browserName, baseURL }) => {
  await join(page, browserName, 'contributor', 'Leo Looker');
  const other = await browser.newContext({ baseURL });
  const author = await other.newPage();
  await join(author, browserName, 'author', 'Aud Author');
  const name = `shared-${browserName}.png`;
  const { id } = await put(author, photo(name));
  await other.close();
  const entry = await open(page, [paragraph('one')]);
  await expect(page.locator('input[type="file"]')).toHaveCount(0);
  await caret(page, 'one');
  await transfer(page, text(page), 'paste', { files: [photo('mine.png')] });
  await expect(page.locator('.toast')).toContainText('but not upload');
  await expect(figures(page)).toHaveCount(0);
  await button(page, 'Picture').click();
  await button(figures(page), 'From the library').click();
  const picker = page.getByRole('dialog', { name: 'Choose a picture' });
  await picker.getByRole('searchbox').fill(name);
  await expect(picker.getByRole('radio')).toHaveCount(1);
  await picker.locator('.tile').dblclick();
  await saved(page);
  await expect.poll(async () => (await stored(page, entry)).content.root[1]?.props.picture).toBe(id);
});

test('the history names what was done with a picture', async ({ page, browserName }) => {
  await join(page, browserName, 'author', 'Hege History');
  const loaf = await put(page, photo('loaf.png'));
  const entry = await open(page, [picture(loaf, { description: 'Before' })]);
  await figures(page).focus();
  await button(figures(page), 'Description').click();
  await page.keyboard.press(`${MOD}+a`);
  await page.keyboard.type('After');
  await saved(page);
  await page.goto(`/dashboard/entries/${entry.id}/history`);
  await page.getByRole('link', { name: /^What changed/ }).first().click();
  await expect(page.locator('.parts')).toContainText('Picture');
  await expect(page.locator('.was-now')).toContainText('Before');
  await expect(page.locator('.was-now')).toContainText('After');
  await check(page, 'history-picture');
});

test.describe('on a phone', () => {
  test.use({ viewport: PHONE, hasTouch: true });
  test('pictures come from the camera or the album, and everything is big enough', async ({ page, browserName }) => {
    await join(page, browserName, 'author', 'Pia Phone');
    const loaf = await put(page, photo('loaf.png'));
    const entry = await open(page, [paragraph('one'), picture(loaf, { description: 'loaf' })]);
    await text(page).getByText('one').tap();
    await button(page, 'Picture').tap();
    const empty = text(page).locator('figure[data-state="empty"]');
    await expect(empty.getByLabel('Take a photo')).toHaveAttribute('capture', 'environment');
    await empty.getByLabel('Choose from the album').setInputFiles(photo('album.png'));
    await expect(text(page).locator('figure[data-state="placed"]')).toHaveCount(2);
    const it = figure(page, 'Picture: loaf');
    await it.locator('.picture-shot').tap({ position: { x: 40, y: 150 } });
    await expect(it.getByRole('toolbar')).toBeVisible();
    for (const tool of await it.getByRole('toolbar').getByRole('button').all()) {
      const { x, width, height } = await tool.boundingBox();
      expect(Math.min(width, height)).toBeGreaterThanOrEqual(43.5);
      expect(x >= 0 && x + width <= PHONE.width).toBe(true);
    }
    await check(page, 'post-phone', { widths: [PHONE.width] });
    // A finger drags it by the handle.
    await it.evaluate((element) => element.scrollIntoView({ block: 'center' }));
    const box = await button(it, MOVE).boundingBox();
    const one = await text(page).getByText('one').boundingBox();
    await button(it, MOVE).evaluate((grip, [x, y, to]) => {
      const send = (name, clientY) => grip.dispatchEvent(new PointerEvent(name, { bubbles: true, cancelable: true, pointerId: 7, pointerType: 'touch', buttons: name === 'pointerup' ? 0 : 1, clientX: x, clientY }));
      send('pointerdown', y);
      send('pointermove', y - 20);
      send('pointermove', to);
      if (!document.querySelector('.ghost') || !document.querySelector('.drop-line')) throw new Error('nothing shows what is dragged');
      send('pointerup', to);
    }, [box.x + 5, box.y + 5, one.y - 2]);
    await saved(page);
    expect((await outline(page, entry))[0]).toBe('[loaf]');
  });
});

test('visitors get pictures that fit, and can stop what moves without scripts', async ({ page, browser, browserName, baseURL }) => {
  await join(page, browserName, 'editor', 'Vidar Visitor');
  const [loaf, snow, sign, mug] = [await put(page, photo('loaf.png', { width: 1500, height: 1000 })), await put(page, film('snow.gif')), await put(page, drawing('sign.svg')), await put(page, photo('mug.png', { width: 1400, height: 900 }))];
  const title = `Pictures ${browserName}`;
  const entry = await open(page, [
    paragraph('Hello'), picture(loaf, { description: 'A “loaf” <b>', caption: 'Baked today', width: 'wide' }), picture(snow, { description: 'Snow' }), picture(sign, { decorative: true }),
  ], { title, fields: { main_picture: { picture: mug.id, description: 'A mug' } } });
  await press(page, 'Publish');
  await notice(page).toContainText('It’s published.');
  const { slug } = await stored(page, entry);
  for (const reducedMotion of ['no-preference', 'reduce']) {
    const plain = await browser.newContext({ javaScriptEnabled: false, baseURL, reducedMotion });
    const visitor = await plain.newPage();
    await visitor.goto(`/post/${slug}`);
    await heading(visitor, title);
    const [first, second] = [visitor.getByRole('img', { name: 'A mug' }), visitor.getByRole('img', { name: 'A “loaf” <b>' })];
    await expect(first).toHaveAttribute('fetchpriority', 'high');
    await expect(second).toHaveAttribute('loading', 'lazy');
    await expect(second).toHaveAttribute('srcset', /320w.*640w/);
    await expect(second).toHaveAttribute('width', '1500');
    await expect(visitor.locator('head meta[property="og:image"]')).toHaveAttribute('content', new RegExp(`^${baseURL}/media/`));
    const still = visitor.locator('.moving img.still');
    if (reducedMotion === 'reduce') {
      await expect(visitor.locator('.moving .stop')).toBeHidden();
    } else {
      const stop = visitor.getByRole('checkbox', { name: 'Stop the movement' });
      await expect(still).toBeHidden();
      await stop.press('Space');
      await expect(still).toBeVisible();
      await expect(visitor.locator('.moving .moves')).toBeHidden();
    }
    await visitor.setViewportSize(PHONE);
    expect(await visitor.locator('html').evaluate((html) => html.scrollWidth - innerWidth)).toBeLessThanOrEqual(0);
    if (process.env.SHOTS) await visitor.screenshot({ path: `${process.env.SHOTS}/visitor-phone-${reducedMotion}.png`, fullPage: true });
    await plain.close();
  }
  const visitor = await page.context().newPage();
  await visitor.goto(`/post/${slug}`);
  await visitor.locator('main img').last().scrollIntoViewIfNeeded();
  await check(visitor, 'visitor');
});

for (const [name, size] of [['a wide screen', { width: 1280, height: 800 }], ['a phone', PHONE]]) test.describe(() => {
  test.use({ viewport: size, hasTouch: size === PHONE });
  test(`on ${name}, the second press of a double one on a picture does nothing with the tools that came there`, async ({ page, browserName }) => {
    await join(page, browserName, 'editor', 'Kari Baker');
    await open(page, [paragraph('One'), picture(await put(page, photo('loaf.png')), { description: 'A loaf' }), paragraph('Two')]);
    // Playwright has no touch in Firefox.
    const press = async (x, y, clickCount) => {
      if (size === PHONE && browserName !== 'firefox') return page.touchscreen.tap(x, y);
      await page.mouse.move(x, y);
      await page.mouse.down({ clickCount });
      return page.mouse.up({ clickCount });
    };
    const one = figures(page);
    const tools = one.getByRole('toolbar');
    await one.locator('.picture-shot').click({ position: { x: 20, y: 150 } });
    await expect(tools).toBeVisible();
    const places = await tools.getByRole('button').evaluateAll((all) => all.map((button) => {
      const { left, top, width, height } = button.getBoundingClientRect();
      return [button.title, left + width / 2, top + height / 2];
    }));
    expect(places).toHaveLength(7);
    for (const [does, x, y] of places) {
      await text(page).locator('p').first().click();
      await expect(tools).toBeHidden();
      await press(x, y, 1);
      await expect(tools).toBeVisible();
      await press(x, y, 2);
      await expect(one, does).toHaveCount(1);
      await expect(page.locator('dialog[open]'), does).toHaveCount(0);
      await expect(one.locator('figcaption'), does).toBeHidden();
      await expect(one.locator('.picture-describe'), does).toBeHidden();
      await expect(one, does).not.toHaveClass(/is-wide/);
    }
    // A press of its own is for the tools.
    await tools.getByRole('button').last().click();
    await expect(one).toHaveCount(0);
  });
});
