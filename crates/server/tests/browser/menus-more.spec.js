// Everything that an item can have besides a name and a place to lead to (record 0013): headings, wide panels, icons,
// pictures, a tab of its own, and who sees it. All tests share one site, so each looks at the preview of its own menu.
import { photo, put } from './pictures.js';
import { check, expect, join, PHONE, reach, test } from './support.js';

const api = (page, method, path, body) => page.evaluate(async ([method, path, body]) => {
  const headers = body ? { 'content-type': 'application/json' } : {};
  const answer = await fetch(`/api/v1${path}`, { method, headers, body: body && JSON.stringify(body) });
  return answer.json();
}, [method, path, body]);
const own = (name, address, items = [], more = {}) => ({ address, names: { en: name }, items, ...more });
const heading = (name, items = [], more = {}) => ({ heading: true, names: { en: name }, items, ...more });

/** Someone with a menu of their own that is open. */
async function open(page, browserName, items) {
  await join(page, browserName, 'editor', 'Mia Menu');
  await page.goto('/dashboard/menus');
  const menu = await api(page, 'POST', '/menus', { name: `Menu ${crypto.randomUUID().slice(0, 8)}`, items });
  expect(menu.error).toBeUndefined();
  await page.goto(`/dashboard/menus/${menu.id}`);
  return menu;
}

/** The window that an item is edited in, with everything in it. */
async function edit(page, name) {
  const row = page.locator('.tree-item').filter({ has: page.locator('b').getByText(name, { exact: true }) });
  await row.locator('.tree-open').click();
  const dialog = page.getByRole('dialog', { name: `Edit ${name}` });
  return dialog;
}

const shop = () => heading('Shop', [
  own('Bread', '/bread', [own('Rye', '/rye', [], { about: { en: 'Dark and dense' } }), own('Wheat', '/wheat')], { about: { en: 'Baked every morning' } }),
  heading('Cakes', [own('Tarts', '/tarts')]),
  own('Opening hours', '/hours', [], { icon: 'clock' }),
  own('Gift cards', '/gift', [], { icon: 'gift', new_tab: true }),
], { opens: 'panel' });
const nav = (page) => page.getByRole('navigation', { name: 'Main menu' });
const isInside = (box, { width, height }) => box.x >= 0 && box.y >= 0 && box.x + box.width <= width && box.y + box.height <= height;

test('a wide panel opens by keyboard and by pressing, below the header and as wide', async ({ page, browserName }) => {
  const menu = await open(page, browserName, [shop(), own('Contact', '/contact'), own('Cart', '/cart', [], { icon: 'cart', icon_only: true })]);
  const size = { width: 1280, height: 800 };
  await page.setViewportSize(size);
  await page.goto(`/dashboard/menus/${menu.id}/preview`);
  const button = nav(page).getByRole('button', { name: 'Shop', exact: true });
  const rye = nav(page).getByRole('link', { name: 'Rye' });
  await expect(rye).toBeHidden();
  await button.focus();
  await page.keyboard.press('Enter');
  await expect(rye).toBeVisible();
  const [panel, header] = [await page.locator('.panel').boundingBox(), await page.locator('body > header').boundingBox()];
  expect(isInside(panel, size)).toBe(true);
  expect(panel.y).toBeGreaterThanOrEqual((await button.boundingBox()).y + 30);
  expect(Math.abs(panel.x - header.x)).toBeLessThan(8);
  expect(Math.abs(panel.width - header.width)).toBeLessThan(16);
  // The header is wider on a page from the builder.
  await page.evaluate(() => document.body.classList.add('is-built'));
  const [wide, last] = [await page.locator('.panel').boundingBox(), await nav(page).getByRole('link', { name: 'Cart' }).boundingBox()];
  const name = await page.locator('body > header .name').boundingBox();
  expect(wide.width).toBeGreaterThan(panel.width + 100);
  expect(Math.abs(wide.x - name.x)).toBeLessThan(8);
  expect(Math.abs(wide.x + wide.width - last.x - last.width)).toBeLessThan(24);
  expect(wide.y).toBeGreaterThanOrEqual((await button.boundingBox()).y + 30);
  await page.evaluate(() => document.body.classList.remove('is-built'));
  // Only what leads somewhere is a link, and the others are words.
  await expect(nav(page).getByRole('link', { name: 'Cakes' })).toHaveCount(0);
  await expect(page.locator('.panel')).toContainText('Baked every morning');
  await expect(nav(page).getByRole('link', { name: 'Gift cards (opens in a new tab)' })).toHaveAttribute('rel', 'noopener');
  await expect(nav(page).getByRole('link', { name: 'Cart' })).toHaveAttribute('title', 'Cart');
  // What is in it comes next, and Escape goes back to the button. WebKit walks to links only with another key.
  if (browserName !== 'webkit') {
    await page.keyboard.press('Tab');
    await expect(nav(page).getByRole('link', { name: 'Bread' })).toBeFocused();
  }
  await page.keyboard.press('Escape');
  await expect(rye).toBeHidden();
  await expect(button).toBeFocused();
  await button.click();
  await expect(rye).toBeVisible();
  await check(page, 'header-panel', { widths: [1440] });
  await page.mouse.click(640, 790);
  await expect(rye).toBeHidden();
});

test('a panel stays inside a small window, a large text and a text from right to left', async ({ page, browserName }) => {
  const many = Array.from({ length: 9 }, (_, index) => own(`Column ${index + 1}`, '/x', [own('One', '/1'), own('Two', '/2'), own('Three', '/3')]));
  const menu = await open(page, browserName, [own('Contact', '/contact'), heading('Shop', many, { opens: 'panel' })]);
  // 200% of a window of 1536 × 864 is one of half of it.
  for (const [width, height, direction] of [[768, 432, 'ltr'], [768, 432, 'rtl'], [1280, 400, 'rtl']]) {
    await page.setViewportSize({ width, height });
    await page.goto(`/dashboard/menus/${menu.id}/preview`);
    await page.evaluate((direction) => { document.documentElement.dir = direction; }, direction);
    await nav(page).getByRole('button', { name: 'Shop' }).click();
    const panel = page.locator('.panel');
    await expect(panel).toBeVisible();
    expect(isInside(await panel.boundingBox(), { width, height }), `${width} ${direction}`).toBe(true);
    // The rest of it is reached by scrolling, and nothing is cut off beside it.
    const room = await panel.evaluate((one) => [one.scrollWidth - one.clientWidth, one.scrollHeight - one.clientHeight]);
    expect(room[0]).toBe(0);
    expect(room[1]).toBeGreaterThan(0);
    expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBeLessThanOrEqual(0);
    await panel.getByRole('link', { name: 'Three' }).last().scrollIntoViewIfNeeded();
    await expect(panel.getByRole('link', { name: 'Three' }).last()).toBeInViewport();
  }
});

test('on a phone, what has others under it opens and closes in the sheet', async ({ page, browserName, browser, baseURL }) => {
  const menu = await open(page, browserName, [
    shop(), own('About', '/about', [own('Front', '/', [own('Jobs', '/jobs')])]), own('Bakers', '/bakers', [own('Ann', '/ann')]),
    own('Cart', '/cart', [], { icon: 'cart', icon_only: true }),
  ]);
  // It's the same without scripts, for which there are none.
  const context = await browser.newContext({ baseURL, javaScriptEnabled: false, viewport: PHONE, storageState: await page.context().storageState() });
  const phone = await context.newPage();
  await phone.goto(`/dashboard/menus/${menu.id}/preview`);
  await phone.locator('.open-menu').click();
  const links = nav(phone).getByRole('link');
  // Only the branch of this page is open. What has only an icon elsewhere has its name here.
  await expect(links).toHaveText([/About/, /Front/, /Jobs/, /Bakers/, /Cart/]);
  expect((await nav(phone).getByText('Cart').boundingBox()).width).toBeGreaterThan(20);
  await nav(phone).locator('summary').filter({ hasText: 'Shop' }).click();
  await expect(links).toHaveText([/Bread/, /Rye/, /Wheat/, /Tarts/, /Opening hours/, /Gift cards/, /About/, /Front/, /Jobs/, /Bakers/, /Cart/]);
  await expect(nav(phone).getByText('Dark and dense')).toBeVisible();
  // The heading of a column stands out from what is under it, whether it leads somewhere or not.
  const look = (name) => nav(phone).getByText(name, { exact: true }).evaluate((one) => [getComputedStyle(one).fontWeight, getComputedStyle(one).color]);
  expect(await look('Bread')).toEqual(await look('Cakes'));
  expect(Number((await look('Bread'))[0])).toBeGreaterThan(Number((await look('Rye'))[0]));
  // By keyboard too, and the name of the button says what it opens.
  const bakers = nav(phone).locator('summary[aria-label="More under Bakers"]');
  await bakers.press('Enter');
  await expect(nav(phone).getByRole('link', { name: 'Ann' })).toBeVisible();
  await bakers.press('Enter');
  await expect(nav(phone).getByRole('link', { name: 'Ann' })).toBeHidden();
  for (const one of [...await links.all(), ...await nav(phone).locator('summary').all()]) expect((await one.boundingBox()).height).toBeGreaterThanOrEqual(44);
  await context.close();

  await page.setViewportSize(PHONE);
  await page.goto(`/dashboard/menus/${menu.id}/preview`);
  await page.locator('.open-menu').click();
  await check(page, 'header-sheet-closed', { widths: [PHONE.width, 320] });
  await nav(page).locator('summary').filter({ hasText: 'Shop' }).click();
  await check(page, 'header-sheet-open', { widths: [PHONE.width, 320] });
});

test('a panel works without scripts', async ({ page, browserName, browser, baseURL }) => {
  const menu = await open(page, browserName, [shop()]);
  const context = await browser.newContext({ baseURL, javaScriptEnabled: false, storageState: await page.context().storageState() });
  const plain = await context.newPage();
  await plain.goto(`/dashboard/menus/${menu.id}/preview`);
  await nav(plain).getByRole('button', { name: 'Shop' }).click();
  await expect(nav(plain).getByRole('link', { name: 'Tarts' })).toBeVisible();
  // And so does everything that makes one.
  await plain.goto(`/dashboard/menus/${menu.id}`);
  await plain.getByRole('button', { name: 'Edit Bread' }).click();
  await plain.getByRole('dialog').getByRole('link', { name: /^Change.*Icon/ }).click();
  await plain.getByRole('searchbox', { name: 'Search for an icon' }).fill('bak');
  await plain.getByRole('button', { name: 'Show' }).click();
  await plain.locator('.pick-tiles button').first().click();
  await expect(plain.locator('.tree-item').nth(1).locator('.tree-open > svg path')).toHaveCount(1);
  await context.close();
});

test('a heading gathers items, and never leads anywhere', async ({ page, browserName }) => {
  const menu = await open(page, browserName, [own('Bread', '/bread')]);
  await page.getByRole('link', { name: /^Add/ }).last().click();
  const picker = page.getByRole('dialog', { name: 'Add to the menu' });
  await picker.getByLabel('Name of the heading').fill('Our bakery');
  await picker.getByRole('button', { name: 'Add the heading' }).click();
  await expect(picker.getByRole('status')).toContainText('Our bakery');
  await page.keyboard.press('Escape');
  const row = page.locator('.tree-item').filter({ hasText: 'Our bakery' });
  await expect(row).toContainText('Only a heading');
  await expect(row).toContainText('Nothing is under it, so visitors don’t see it.');
  await page.goto(`/dashboard/menus/${menu.id}/preview`);
  await expect(nav(page).getByText('Our bakery')).toHaveCount(0);

  // An item that leads somewhere becomes one, and back again, with the name that it had.
  await page.goto(`/dashboard/menus/${menu.id}`);
  const dialog = await edit(page, 'Bread');
  await dialog.getByRole('link', { name: /^Change.*Leads to/ }).click();
  await page.getByRole('dialog', { name: 'Leads to' }).getByRole('button', { name: /Only a heading/ }).click();
  await expect(dialog.locator('.chosen').first()).toContainText('Only a heading');
  await expect(dialog.getByRole('switch', { name: 'Open in a new tab' })).toBeHidden();
  await dialog.getByRole('button', { name: 'Save' }).click();
  await expect(dialog).toBeHidden();
  const item = (await api(page, 'GET', `/menus/${menu.id}`)).items[0];
  expect([item.heading, item.address, item.names.en]).toEqual([true, undefined, 'Bread']);
});

const inPanel = () => [own('Shop', '/shop', [own('Bread', '/bread', [], { icon: 'cake' })], { opens: 'panel' }), own('Contact', '/contact')];

test('an icon and a picture are chosen from drawings, and saved with the rest', async ({ page, browserName }) => {
  const menu = await open(page, browserName, inPanel());
  const name = `rye-${crypto.randomUUID().slice(0, 8)}.png`;
  await put(page, photo(name));
  const dialog = await edit(page, 'Bread');
  await dialog.getByRole('link', { name: /^Change.*Icon/ }).click();
  const icons = page.getByRole('dialog', { name: 'Choose an icon' });
  await expect(icons.locator('.pick-tiles button')).not.toHaveCount(0);
  expect(await icons.locator('.pick-tiles button').count()).toBeGreaterThan(80);
  await expect(icons.getByText('Upload a new one')).toBeHidden();
  await check(page, 'menu-icons', { widths: [1440, PHONE.width, 320] });
  await icons.getByRole('searchbox').fill('trolley');
  await expect(icons.locator('.pick-tiles button')).toHaveCount(1);
  const cart = await icons.getByRole('button', { name: 'Cart' }).locator('path').getAttribute('d');
  await icons.getByRole('button', { name: 'Cart' }).click();
  await expect(icons).toBeHidden();
  await dialog.getByRole('switch', { name: 'Show only the icon' }).check();
  await dialog.getByRole('link', { name: /^Change.*Picture/ }).click();
  const pictures = page.getByRole('dialog', { name: 'Choose a picture' });
  // The window opens at once, and what it's called comes with what there is to choose.
  await expect(pictures.getByRole('button', { name })).toBeVisible();
  await check(page, 'menu-pictures', { widths: [1440, PHONE.width, 320] });
  await pictures.getByRole('searchbox').fill(name);
  await pictures.getByRole('button', { name }).click();
  await dialog.getByLabel('Short description').fill('Baked every morning');
  await dialog.getByRole('switch', { name: 'Open in a new tab' }).check();
  await check(page, 'menu-more', { widths: [1440, PHONE.width, 320] });
  await dialog.getByRole('button', { name: 'Save' }).click();
  await expect(dialog).toBeHidden();
  const item = (await api(page, 'GET', `/menus/${menu.id}`)).items[0].items[0];
  expect(item).toMatchObject({ icon: 'cart', icon_only: true, new_tab: true, about: { en: 'Baked every morning' }, picture: expect.any(String) });
  await expect(page.locator('.tree-open > svg path').nth(0)).toHaveAttribute('d', cart);
  // Taken away again, and changed back by Cancel.
  await edit(page, 'Bread');
  await dialog.getByRole('link', { name: /^Change.*Icon/ }).click();
  await icons.getByRole('button', { name: 'No icon' }).click();
  const icon = dialog.locator('[data-chosen]').filter({ has: page.locator('[name=icon]') });
  await expect(icon).toContainText('No icon');
  await expect(dialog.getByRole('switch', { name: 'Show only the icon' })).toBeHidden();
  await dialog.getByRole('button', { name: 'Cancel' }).click();
  await edit(page, 'Bread');
  await expect(icon).toContainText('Cart');
});

test('everything that an item can have is in sight at once, and the window scrolls', async ({ page, browserName }) => {
  await open(page, browserName, inPanel());
  const dialog = await edit(page, 'Shop');
  for (const field of [dialog.getByLabel('How it opens'), dialog.getByRole('link', { name: /^Change.*Icon/ }), dialog.getByRole('switch', { name: 'Open in a new tab' }), dialog.getByLabel('Who sees it')]) {
    await expect(field).toBeVisible();
  }
  await page.setViewportSize({ width: 390, height: 500 });
  await dialog.getByLabel('Who sees it').scrollIntoViewIfNeeded();
  await expect(dialog.getByLabel('Who sees it')).toBeInViewport();
  await expect(dialog.getByRole('button', { name: 'Save' })).toBeInViewport();
});

test('on a phone, the window for icons stays in place when the last one is reached', async ({ page, browserName }) => {
  await page.setViewportSize(PHONE);
  await open(page, browserName, inPanel());
  const dialog = await edit(page, 'Bread');
  await dialog.getByRole('link', { name: /^Change.*Icon/ }).click();
  const icons = page.getByRole('dialog', { name: 'Choose an icon' });
  await expect(icons.locator('.pick-tiles button')).not.toHaveCount(0);
  await reach(icons, icons.locator('.pick-tiles button').last());
  await expect(icons.getByRole('searchbox')).toBeInViewport();
});

test('an item is only asked for what does something where it is, and keeps the rest', async ({ page, browserName }) => {
  const [shop, contact] = inPanel();
  Object.assign(shop.items[0], { about: { en: 'Baked every morning' } });
  const menu = await open(page, browserName, [shop, contact]);
  const top = await edit(page, 'Shop');
  await expect(top.locator('.item-more').getByRole('combobox').first()).toHaveAccessibleName('How it opens');
  await expect(top.getByLabel('Short description')).toHaveCount(0);
  await expect(top.getByRole('link', { name: /^Change.*Picture/ })).toHaveCount(0);
  await top.getByRole('button', { name: 'Cancel' }).click();
  const bread = await edit(page, 'Bread');
  await expect(bread.getByLabel('How it opens')).toHaveCount(0);
  await expect(bread.getByLabel('Short description')).toHaveValue('Baked every morning');
  await bread.getByRole('button', { name: 'Cancel' }).click();
  // Out of the panel, it can be changed without losing what it had there.
  await page.getByRole('button', { name: 'More about Bread', exact: true }).click();
  await page.locator('.menu:popover-open').getByText('Move out').click();
  await expect(page.locator('.tree-item').nth(1)).toHaveAttribute('data-level', '0');
  await edit(page, 'Bread');
  await expect(bread.getByLabel('Short description')).toHaveCount(0);
  await bread.getByRole('switch', { name: 'Open in a new tab' }).check();
  await bread.getByRole('button', { name: 'Save' }).click();
  await expect(bread).toBeHidden();
  expect((await api(page, 'GET', `/menus/${menu.id}`)).items[1]).toMatchObject({ new_tab: true, about: { en: 'Baked every morning' } });
});

/** Drop files over the middle of the window, as from a folder. */
const drop = (page, { name, buffer }) => page.evaluate(([name, bytes]) => {
  const dataTransfer = new DataTransfer();
  dataTransfer.items.add(new File([Uint8Array.from(atob(bytes), (letter) => letter.charCodeAt(0))], name, { type: 'image/png' }));
  const [clientX, clientY] = [innerWidth / 2, innerHeight / 2];
  const over = document.elementFromPoint(clientX, clientY);
  const event = (type) => new DragEvent(type, { bubbles: true, cancelable: true, dataTransfer, clientX, clientY });
  over.dispatchEvent(event('dragover'));
  const ghost = document.querySelector('.ghost-files');
  const seen = ghost ? { text: ghost.textContent, isAbove: Boolean(ghost.closest('dialog:modal')) } : null;
  over.dispatchEvent(event('drop'));
  return seen;
}, [name, buffer.toString('base64')]);

test('a picture is uploaded where it’s chosen, by the button and by dropping it', async ({ page, browserName }) => {
  const menu = await open(page, browserName, inPanel());
  const dialog = await edit(page, 'Bread');
  const [first, second] = ['wheat', 'spelt'].map((name, note) => photo(`${name}-${crypto.randomUUID().slice(0, 8)}.png`, { noise: true, note: note + 1 }));
  // Files have no place here before the window for pictures is open.
  expect(await drop(page, first)).toBeNull();
  const change = dialog.getByRole('link', { name: /^Change.*Picture/ });
  await change.click();
  const pictures = page.getByRole('dialog', { name: 'Choose a picture' });
  await pictures.getByLabel('Upload a new one').setInputFiles(first);
  await expect(pictures).toBeHidden();
  const chosen = dialog.locator('.chosen').last();
  await expect(chosen).toContainText(first.name);
  await expect.poll(() => chosen.locator('img').evaluate((image) => image.naturalWidth)).toBeGreaterThan(0);
  await change.click();
  await expect(pictures.locator('.pick-tiles button')).not.toHaveCount(0);
  expect(await drop(page, second)).toEqual({ text: '1 picture', isAbove: true });
  await expect(pictures).toBeHidden();
  await expect(chosen).toContainText(second.name);
  // The first one once more is the one that is there already.
  await change.click();
  await pictures.getByLabel('Upload a new one').setInputFiles({ ...first, name: 'again.png' });
  await expect(chosen).toContainText(first.name);
  // What isn't a picture is said there, and the window stays.
  await change.click();
  await pictures.getByLabel('Upload a new one').setInputFiles({ name: 'notes.txt', mimeType: 'text/plain', buffer: Buffer.from('no') });
  await expect(pictures.locator('.upload .error')).toBeVisible();
  await check(page, 'menu-upload-wrong', { widths: [1440, 320] });
  await page.keyboard.press('Escape');
  await dialog.getByRole('button', { name: 'Save' }).click();
  await expect(dialog).toBeHidden();
  const { picture } = (await api(page, 'GET', `/menus/${menu.id}`)).items[0].items[0];
  expect((await api(page, 'GET', `/media/${picture}`)).picture.name).toBe(first.name);
});

test('two people who change different things about an item keep both, and the same is a choice', async ({ page, browserName }) => {
  const menu = await open(page, browserName, inPanel());
  const theirs = async (more) => {
    const { version, items } = await api(page, 'GET', `/menus/${menu.id}`);
    const [shop, contact] = items;
    await api(page, 'POST', `/menus/${menu.id}/change`, { version, items: [{ id: shop.id, items: [{ id: shop.items[0].id, ...more }] }, { id: contact.id }] });
  };
  const dialog = await edit(page, 'Bread');
  await dialog.getByRole('switch', { name: 'Open in a new tab' }).check();
  await theirs({ about: { en: 'From them' } });
  await expect(dialog.getByLabel('Short description')).toHaveValue('From them');
  await expect(dialog.getByRole('switch', { name: 'Open in a new tab' })).toBeChecked();
  await dialog.getByLabel('Short description').fill('From me');
  await theirs({ about: { en: 'From them again' } });
  const notice = dialog.locator('.notice');
  await expect(notice).toContainText('From them again');
  await notice.getByRole('button', { name: 'Keep mine' }).click();
  await dialog.getByRole('button', { name: 'Save' }).click();
  await expect(dialog).toBeHidden();
  expect((await api(page, 'GET', `/menus/${menu.id}`)).items[0].items[0]).toMatchObject({ about: { en: 'From me' }, new_tab: true });
});

test('who sees an item is chosen in its window, and looked at in the preview', async ({ page, browserName }) => {
  const menu = await open(page, browserName, [own('Contact', '/contact'), own('Orders', '/orders', [own('Returns', '/returns')])]);
  const dialog = await edit(page, 'Orders');
  const who = dialog.getByLabel('Who sees it');
  await expect(dialog.getByRole('checkbox', { name: 'Editor' })).toBeHidden();
  await who.selectOption('Chosen roles');
  await dialog.getByRole('button', { name: 'Save' }).click();
  await expect(dialog.getByRole('alert')).toBeVisible();
  await dialog.getByRole('checkbox', { name: 'Editor' }).check();
  await expect(dialog).toContainText('This hides the link. The page itself is open to whoever has its address.');
  await check(page, 'menu-who', { widths: [1440, PHONE.width, 320] });
  await dialog.getByRole('button', { name: 'Save' }).click();
  await expect(page.locator('.tree-item').nth(1)).toContainText('Only Editor');
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto(`/dashboard/menus/${menu.id}/preview`);
  const as = page.getByRole('navigation', { name: 'Seen by' });
  await expect(as.getByRole('link')).toHaveText(['Signed out', 'Signed in', 'Editor']);
  await expect(page.getByRole('link', { name: 'Orders' })).toHaveCount(0);
  await as.getByRole('link', { name: 'Editor' }).click();
  await expect(as.getByRole('link', { name: 'Editor' })).toHaveAttribute('aria-current', 'true');
  await expect(nav(page).getByRole('link', { name: 'Orders' })).toBeVisible();
  await check(page, 'menu-preview-as', { widths: [1440, PHONE.width, 320] });
});
