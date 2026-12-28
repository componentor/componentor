// The design of the library and of pictures in pages (/dev/design/media, record 0009). How it fits every width, and its
// accessibility at rest, are in design.spec.js with the other pages of the design.
import AxeBuilder from '@axe-core/playwright';
import { readFileSync } from 'node:fs';
import { expect, PHONE, test } from './support.js';

const at = (path) => `/dev/design/media${path}`;
const file = (name, type = 'image/webp') => ({ name, mimeType: type, buffer: readFileSync(new URL('../../resources/design/pictures/mug-480.webp', import.meta.url)) });
const button = (within, name) => within.getByRole('button', { name, exact: true });
const accessible = async (page) => {
  const { violations } = await new AxeBuilder({ page }).analyze();
  expect(violations.map(({ id, nodes }) => `${id}: ${nodes.map(({ target }) => target).join(', ')}`)).toEqual([]);
};
/** What the post is made of, in order. */
const order = (page) => page.locator('[data-blocks] > *').evaluateAll((all) => all.map((one) => (one.matches('.picture') ? 'picture' : one.localName)));
const boots = (page) => page.getByRole('figure', { name: 'Picture: Two brown leather boots' });

test('the library is searched by name and description, and shows those without one', async ({ page }) => {
  await page.goto(at('/library'));
  const tiles = page.locator('[data-tiles] [data-tile]:visible');
  await expect(tiles).toHaveCount(14);
  const search = page.getByRole('searchbox', { name: 'Search pictures' });
  // Only in its description.
  await search.fill('spruce');
  await expect(tiles).toHaveCount(1);
  await expect(tiles).toContainText('Morning mist');
  await search.fill('nothing like it');
  await expect(page.getByText('No pictures match.')).toBeVisible();
  await search.fill('');
  await page.getByRole('link', { name: 'No description 2' }).click();
  await expect(tiles).toHaveCount(2);
  for (const tile of await tiles.all()) await expect(tile).toContainText('No description');
  await page.getByRole('link', { name: 'All 14' }).click();
  await page.getByLabel('Uploaded by').selectOption('By AI');
  await expect(tiles).toHaveText([/Coffee and a list/]);
});

test('several are moved to the trash after naming the pages that use them, and come back', async ({ page }) => {
  await page.goto(at('/library'));
  const tiles = page.locator('[data-tiles] [data-tile]');
  await page.getByRole('checkbox', { name: 'Select Boots, mended' }).check();
  await page.getByRole('checkbox', { name: 'Select IMG_4812' }).check();
  await expect(page.getByText('2 selected')).toBeVisible();
  await button(page, 'Move to trash').click();
  const ask = page.getByRole('alertdialog', { name: 'Some of these are in use' });
  await expect(ask.getByRole('listitem')).toHaveText(['Take care of leather shoes', 'What we can repair', 'Visit us']);
  await expect(button(ask, 'Cancel')).toBeFocused();
  await button(ask, 'Move to trash').click();
  await expect(tiles).toHaveCount(12);
  await expect(page.locator('.toast')).toContainText('2 pictures are in the trash');
  await button(page.locator('.toast'), 'Undo').click();
  await expect(tiles).toHaveCount(14);
  await expect(tiles.nth(2)).toContainText('Boots, mended');
});

test('files wait in line, and end up first in the library', async ({ page }) => {
  await page.goto(at('/library'));
  await page.locator('.topbar [data-files="library"]').setInputFiles([
    file('one.webp'), file('two.webp'), file('three.heic', 'image/heic'), file('notes.txt', 'text/plain'),
  ]);
  const row = (name) => page.locator('.upload').filter({ hasText: name });
  await expect(page.getByRole('heading', { name: '2 pictures left' })).toBeVisible();
  await expect(row('one.webp').getByRole('progressbar')).toBeVisible();
  await expect(row('two.webp')).toContainText('Waiting in line');
  await expect(row('three.heic')).toContainText('Save the picture as JPEG');
  await expect(row('notes.txt')).toContainText('We couldn’t find a picture in this file');
  await accessible(page);
  await expect(page.locator('[data-tiles] [data-tile]').first()).toContainText('two', { timeout: 20_000 });
  // What went wrong stays until it's answered.
  await expect(page.locator('.upload')).toHaveCount(2);
  await button(row('notes.txt'), 'Remove notes.txt from the list').click();
  await button(row('three.heic'), 'Remove three.heic from the list').click();
  await expect(page.locator('.uploads')).toBeHidden();
});

test('a broken upload goes on without choosing the file again, and a blocked one says why', async ({ page }) => {
  await page.goto(at('/uploading'));
  const row = (name) => page.locator('.upload').filter({ hasText: name });
  await expect(row('old-logo.svg')).toContainText('It has a script inside, on line 14');
  await expect(row('old-logo.svg').locator('code')).toContainText('<script href=');
  await button(row('IMG_4811.jpg'), 'Try again').click();
  await expect(row('IMG_4811.jpg')).not.toContainText('The connection was lost');
  await button(row('IMG_4811.jpg'), 'Cancel IMG_4811.jpg').click();
  await expect(row('IMG_4811.jpg')).toHaveCount(0);
});

/** Whether all of the ghost is in the window. */
const isWhole = (page) => page.locator('.ghost').evaluate((ghost) => {
  const { left, right, top, bottom } = ghost.getBoundingClientRect();
  const { clientWidth, clientHeight } = document.documentElement;
  if (left < 0 || top < 0 || right > clientWidth || bottom > clientHeight) return [left, top, right, bottom, clientWidth, clientHeight].map(Math.round);
  return true;
});

test('files over the window have a ghost that follows the pointer', async ({ page }) => {
  await page.goto(at('/library'));
  const over = (x, y) => page.evaluate(([clientX, clientY]) => {
    const dataTransfer = new DataTransfer();
    dataTransfer.items.add(new File(['x'], 'a.png', { type: 'image/png' }));
    dataTransfer.items.add(new File(['x'], 'b.png', { type: 'image/png' }));
    document.body.dispatchEvent(new DragEvent('dragover', { dataTransfer, clientX, clientY, bubbles: true, cancelable: true }));
  }, [x, y]);
  await over(300, 300);
  await expect(page.locator('.ghost')).toHaveText('2 pictures');
  await expect(page.getByText('Drop to upload')).toBeVisible();
  const from = await page.locator('.ghost').boundingBox();
  await over(420, 380);
  const to = await page.locator('.ghost').boundingBox();
  expect([Math.round(to.x - from.x), Math.round(to.y - from.y)]).toEqual([120, 80]);
  // At the edges it goes to the other side of the pointer.
  const { width, height } = page.viewportSize();
  for (const [x, y] of [[width - 3, 300], [300, height - 3], [width - 3, height - 3], [2, 2]]) {
    await over(x, y);
    expect(await isWhole(page), `${x}, ${y}`).toBe(true);
  }
});

test('one picture is replaced, and its trash names the pages', async ({ page }) => {
  await page.goto(at('/picture/boots'));
  await button(page, 'Replace').click();
  const replace = page.getByRole('dialog', { name: 'Replace “Boots, mended”' });
  await expect(button(replace, 'Replace')).toBeDisabled();
  await replace.getByLabel('Choose a file').setInputFiles(file('new.webp'));
  await expect(replace.locator('canvas')).toBeVisible();
  await accessible(page);
  await button(replace, 'Replace').click();
  await expect(page.locator('.look-view canvas')).toBeVisible();
  await button(page, 'More for Boots, mended').click();
  await page.getByRole('menuitem', { name: 'Move to trash' }).click();
  const ask = page.getByRole('alertdialog', { name: 'Move “Boots, mended” to the trash?' });
  await expect(ask).toContainText('These 3 pages show an empty place');
  await expect(ask.getByRole('listitem')).toHaveCount(3);
  await expect(button(ask, 'Cancel')).toBeFocused();
  await accessible(page);
});

test('the trash says how long is left, and gives back', async ({ page }) => {
  await page.goto(at('/trash'));
  await expect(page.getByText(/^\d+ days? left$/)).toHaveText(['29 days left', '21 days left', '1 day left']);
  await button(page, 'Restore Sunset by the quay').click();
  await expect(page.getByText('Sunset by the quay', { exact: true })).toHaveCount(0);
  await expect(page.locator('.toast')).toHaveText('“Sunset by the quay” is back');
  await button(page, 'Empty the trash').click();
  await expect(button(page.getByRole('alertdialog'), 'Cancel')).toBeFocused();
  await button(page.getByRole('alertdialog'), 'Delete for good').click();
  await expect(page.getByText('The trash is empty.')).toBeVisible();
});

test('a picture in a page is dragged with a ghost, and a line shows where it lands', async ({ page }) => {
  await page.goto(at('/post'));
  const picture = boots(page);
  // Far enough from the edge that the page doesn't scroll by itself while it's dragged.
  await picture.evaluate((element) => scrollBy({ top: element.getBoundingClientRect().top - 220, behavior: 'instant' }));
  const { x, y, width } = await picture.boundingBox();
  await page.mouse.move(x + 200, y + 200);
  await page.mouse.down();
  await page.mouse.move(x + 210, y + 100, { steps: 3 });
  const ghost = page.locator('.ghost');
  await expect(ghost).toBeVisible();
  const from = await ghost.boundingBox();
  await page.mouse.move(x + 240, y - 60, { steps: 3 });
  const to = await ghost.boundingBox();
  expect([Math.round(to.x - from.x), Math.round(to.y - from.y)]).toEqual([30, -160]);
  const window = page.viewportSize();
  for (const [x, y] of [[window.width - 3, 300], [window.width - 3, window.height - 3], [300, window.height - 3]]) {
    await page.mouse.move(x, y, { steps: 3 });
    expect(await isWhole(page), `${x}, ${y}`).toBe(true);
  }
  // The page scrolled at the bottom, and goes back.
  await page.keyboard.press('Escape');
  await page.mouse.up();
  await picture.evaluate((element) => scrollBy({ top: element.getBoundingClientRect().top - 220, behavior: 'instant' }));
  await page.mouse.move(x + 200, y + 200);
  await page.mouse.down();
  await page.mouse.move(x + 240, y - 60, { steps: 3 });
  const line = await page.locator('.drop-line').boundingBox();
  expect(line.width).toBeCloseTo(width, 0);
  expect(line.y).toBeLessThan(y);
  await page.keyboard.press('Escape');
  await expect(ghost).toHaveCount(0);
  await page.mouse.up();
  expect(await order(page)).toEqual(['h1', 'p', 'picture', 'p', 'picture', 'h2', 'p', 'picture', 'p']);
  await page.mouse.move(x + 200, y + 200);
  await page.mouse.down();
  await page.mouse.move(x + 240, y - 60, { steps: 5 });
  await page.mouse.up();
  await expect(ghost).toHaveCount(0);
  expect(await order(page)).toEqual(['h1', 'picture', 'p', 'p', 'picture', 'h2', 'p', 'picture', 'p']);
});

test('a picture is moved, described, made wider and removed with the keyboard alone', async ({ page }) => {
  await page.goto(at('/post'));
  const picture = boots(page);
  await picture.focus();
  await page.keyboard.press('Enter');
  await expect(button(picture, 'Move: drag, or use the arrow keys')).toBeFocused();
  await page.keyboard.press('ArrowDown');
  expect(await order(page)).toEqual(['h1', 'p', 'p', 'picture', 'picture', 'h2', 'p', 'picture', 'p']);
  await expect(page.locator('[data-announce]')).toHaveText('Moved');
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowRight');
  await expect(button(picture, 'Wider than the text')).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(button(picture, 'Wider than the text')).toHaveAttribute('aria-pressed', 'true');
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('Enter');
  await expect(picture.getByRole('textbox', { name: 'Description' })).toBeFocused();
  await accessible(page);
  await picture.focus();
  await page.keyboard.press('Delete');
  await expect(picture).toHaveCount(0);
  await button(page.locator('.toast'), 'Undo').click();
  await expect(picture).toBeFocused();
});

test('a new picture comes from the library, or from a file', async ({ page }) => {
  await page.goto(at('/post'));
  await button(page, 'Picture').click();
  const empty = page.locator('[data-blocks] .picture[data-state="empty"]');
  await expect(empty).toBeFocused();
  await button(empty, 'From the library').click();
  const picker = page.getByRole('dialog', { name: 'Choose a picture' });
  await expect(button(picker, 'Use it')).toBeDisabled();
  await accessible(page);
  await picker.getByRole('searchbox').fill('satchel');
  await expect(picker.getByRole('radio')).toHaveCount(1);
  await picker.getByRole('radio', { name: 'The brown satchel' }).check({ force: true });
  await button(picker, 'Use it').click();
  // Its description comes along.
  await expect(page.getByRole('figure', { name: 'Picture: A brown leather satchel with two brass buckles.' })).toBeFocused();
  await button(page, 'Picture').click();
  await empty.getByLabel('Choose a file').setInputFiles(file('new.webp'));
  const uploading = page.locator('.picture[data-state="uploading"]');
  await expect(uploading.getByRole('progressbar')).toBeVisible();
  await expect(uploading).toHaveCount(0);
  await expect(page.getByRole('button', { name: '2 without a description' })).toBeVisible();
});

test('publishing asks for the descriptions that are missing, and never demands them', async ({ page }) => {
  await page.goto(at('/post'));
  await button(page, 'Publish').click();
  const reminder = page.getByRole('dialog', { name: '1 picture has no description' });
  await expect(button(reminder, 'Publish anyway')).toBeEnabled();
  await accessible(page);
  await reminder.getByRole('textbox', { name: 'Description' }).fill('Buttons in many colors.');
  await button(reminder, 'Publish').click();
  await expect(page.locator('.toast')).toHaveText('The post is published');
  await expect(page.getByRole('figure', { name: 'Picture: Buttons in many colors.' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'All have a description' })).toBeDisabled();
  // Nothing is missing now, so nothing is asked.
  await button(page, 'Publish').click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
});

test('the main picture is what a shared link shows, and can be taken away', async ({ page }) => {
  await page.goto(at('/post'));
  const main = page.getByRole('figure', { name: /^Main picture/ });
  await main.click({ position: { x: 40, y: 200 } });
  await button(main, 'Remove the picture').click();
  await expect(main).toHaveAttribute('data-state', 'empty');
  await expect(page.locator('[data-shared] img')).toHaveCount(0);
  await button(page.locator('.toast'), 'Undo').click();
  await expect(main).toHaveAttribute('data-state', 'placed');
  await expect(page.locator('[data-shared] img')).toHaveCount(1);
});

test('a moving picture stands still for those who asked for it, until they press Play', async ({ page }) => {
  await page.goto(at('/picture/snow'));
  const image = page.locator('.look-view img');
  await expect.poll(() => image.evaluate((element) => element.currentSrc)).toContain('snow-still.webp');
  await button(page, 'Play').click();
  await expect.poll(() => image.evaluate((element) => element.currentSrc)).toContain('/snow.webp');
  await button(page, 'Stop the movement').click();
  await expect.poll(() => image.evaluate((element) => element.currentSrc)).toContain('snow-still.webp');
});

test('on a phone, pictures come from the camera or the album', async ({ page }) => {
  await page.setViewportSize(PHONE);
  await page.goto(at('/library'));
  await button(page, 'Upload').click();
  await expect(page.getByRole('menuitem')).toHaveText(['Take a photo', 'Choose from the album']);
  await page.keyboard.press('Escape');
  await page.goto(at('/post'));
  await button(page, 'Picture').click();
  const empty = page.locator('[data-blocks] .picture[data-state="empty"]');
  await expect(empty.getByLabel('Take a photo')).toHaveAttribute('capture', 'environment');
  await expect(empty.getByLabel('Choose from the album')).toBeVisible();
  // The tools of a picture that is selected are big enough for a finger, and inside the window.
  await boots(page).locator('.picture-shot').click();
  for (const tool of await boots(page).getByRole('toolbar').getByRole('button').all()) {
    const { x, width, height } = await tool.boundingBox();
    expect(Math.min(width, height)).toBeGreaterThanOrEqual(43.5);
    expect(x >= 0 && x + width <= PHONE.width).toBe(true);
  }
});

test.describe('without scripts', () => {
  test.use({ javaScriptEnabled: false });

  test('everything can be read', async ({ page }) => {
    await page.goto(at('/library'));
    await page.getByRole('link', { name: 'Boots, mended' }).click();
    await expect(page.getByRole('img', { name: 'Two brown leather boots' })).toBeVisible();
    await expect(page.getByRole('link', { name: 'Take care of leather shoes' })).toBeVisible();
    await page.goto(at('/post'));
    await expect(page.getByRole('img', { name: 'Snow falls over a red cabin' })).toBeVisible();
    await expect(page.getByText('The door is open all evening.')).toBeVisible();
    await page.goto(at('/trash'));
    await expect(page.getByText('1 day left')).toBeVisible();
  });
});
