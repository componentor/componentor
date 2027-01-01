// The page Menus, and what a menu becomes for visitors (record 0013). All tests share one site, so each looks at a menu
// of its own, and at the preview of it rather than at the header that everyone sees.
import { check, expect, forgetLostRequests, join, PHONE, press, test, unheard } from './support.js';

/** Ask the API as the person who is signed in on this page. */
const api = (page, method, path, body) => page.evaluate(async ([method, path, body]) => {
  const headers = body ? { 'content-type': 'application/json' } : {};
  const answer = await fetch(`/api/v1${path}`, { method, headers, body: body && JSON.stringify(body) });
  return answer.json();
}, [method, path, body]);

const own = (name, address = '/', items = []) => ({ address, names: { en: name }, items });
const list = (page) => page.locator('[data-tree]');
const row = (page, name) => list(page).locator('.tree-item').filter({ has: page.locator('b').getByText(name, { exact: true }) });
/** The button that opens an item. */
const openOf = (page, name) => row(page, name).locator('.tree-open');
const grip = (page, name) => page.getByRole('button', { name: `Move ${name}`, exact: true });
/** The items as the page has them, with a dash for each level. */
const shown = (page) => list(page).locator('.tree-item').evaluateAll((rows) => rows.map((row) => '-'.repeat(row.dataset.level) + row.dataset.name));
const looksLike = (page, ...expected) => expect.poll(() => shown(page)).toEqual(expected);
const said = (page, words) => expect(page.locator('[data-moved]')).toHaveText(words);

/** Someone with a menu of their own that is open. */
async function open(page, browserName, items, { name = `Menu ${crypto.randomUUID().slice(0, 8)}`, who = 'Mia Menu' } = {}) {
  await join(page, browserName, 'editor', who);
  await page.goto('/dashboard/menus');
  const menu = await api(page, 'POST', '/menus', { name, items });
  expect(menu.error).toBeUndefined();
  await page.goto(`/dashboard/menus/${menu.id}`);
  await expect(page.getByRole('heading', { level: 1 })).toHaveText(name);
  return menu;
}

const three = [own('Bread', '/bread'), own('Cakes', '/cakes'), own('Contact', '/contact')];

test('an item is dragged with a ghost, and sideways to go under another', async ({ page, browserName }) => {
  await open(page, browserName, [own('Bread', '/bread', [own('Rye', '/rye')]), own('Cakes', '/cakes'), own('Contact', '/contact')]);
  await looksLike(page, 'Bread', '-Rye', 'Cakes', 'Contact');
  await list(page).evaluate((list) => list.scrollIntoView({ block: 'center' }));
  const middle = async (name) => {
    const { x, y, width, height } = await grip(page, name).boundingBox();
    return { x: x + width / 2, y: y + height / 2, height };
  };
  const ghost = page.locator('.ghost');
  const line = page.locator('.drop-line');

  // Escape puts everything back.
  let from = await middle('Contact');
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.mouse.move(from.x + 8, from.y - 60, { steps: 3 });
  await expect(ghost.locator('b')).toHaveText('Contact');
  await expect(line).toBeVisible();
  const follows = await ghost.boundingBox();
  expect(Math.abs(follows.x - (from.x + 8))).toBeLessThan(40);
  await page.keyboard.press('Escape');
  await expect(ghost).toHaveCount(0);
  await expect(line).toHaveCount(0);
  await page.mouse.up();
  await looksLike(page, 'Bread', '-Rye', 'Cakes', 'Contact');

  // Under Cakes, one step to the right.
  from = await middle('Contact');
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.mouse.move(from.x + 34, from.y - 8, { steps: 4 });
  await expect(ghost.locator('small')).toHaveText('Under Cakes');
  await expect(page.locator('.is-parent')).toHaveAttribute('data-name', 'Cakes');
  await page.mouse.up();
  await looksLike(page, 'Bread', '-Rye', 'Cakes', '-Contact');
  await said(page, 'Contact: Number 1 of 1 under Cakes');
  await expect(grip(page, 'Contact')).toBeFocused();

  // An item takes those under it along.
  from = await middle('Cakes');
  const to = await middle('Bread');
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.mouse.move(to.x, to.y - 20, { steps: 5 });
  await expect(ghost.locator('b')).toHaveText(/Cakes\s*\+1/);
  await expect(ghost.locator('small')).toHaveText('On the first level');
  await page.mouse.up();
  await looksLike(page, 'Cakes', '-Contact', 'Bread', '-Rye');
  await page.reload();
  await looksLike(page, 'Cakes', '-Contact', 'Bread', '-Rye');
});

/** Where a ghost is in the window: whether all of it is, and how far the pointer is from it. */
const ghostIn = (page, x, y) => page.locator('.ghost').evaluate((ghost, [x, y]) => {
  const { left, right, top, bottom } = ghost.getBoundingClientRect();
  const { clientWidth, clientHeight } = document.documentElement;
  return { isWhole: left >= 0 && top >= 0 && right <= clientWidth && bottom <= clientHeight, away: Math.round(Math.max(left - x, x - right, top - y, y - bottom, 0)) };
}, [x, y]);

test('what is written right after an address and Enter is its name, however slow the answer is', async ({ page, browserName }) => {
  await open(page, browserName, three);
  await page.getByRole('link', { name: /^Add/ }).last().click();
  const picker = page.getByRole('dialog', { name: 'Add to the menu' });
  const search = picker.getByRole('searchbox');
  const field = picker.getByLabel('Name in the menu');
  await expect(search).toBeFocused();
  const added = async (name) => {
    await expect(picker.getByRole('status')).toHaveText(`${name} is in the menu.`);
    await expect(search).toBeFocused();
  };
  // The address is shown already, and the cursor moves with the same press.
  await page.keyboard.type('example.com/cakes');
  // The answer to all of it, and not to what was written until then: that one has a name to write too.
  await expect(picker.locator('.pick-address:has([name="address"]) [name="find"]')).toHaveValue('example.com/cakes');
  expect(await search.evaluate((search) => {
    search.form.requestSubmit();
    return document.activeElement.id;
  })).toBe('pick-name');
  await page.keyboard.type('Cakes');
  await expect(search).toHaveValue('example.com/cakes');
  await expect(field).toHaveValue('Cakes');
  await page.keyboard.press('Enter');
  await added('Cakes');
  await expect(search).toHaveValue('');

  // From here the answers wait until they're let go. In the page, since Chromium never answers a form that is
  // sent with `keepalive` and leads on to another page while a test holds requests itself.
  await page.evaluate(() => {
    const { fetch } = window;
    window.held = null;
    window.fetch = async (...asked) => {
      const answer = await fetch(...asked);
      if (String(asked[0]).includes('/pick?')) await window.held?.promise;
      return answer;
    };
  });
  const hold = () => page.evaluate(() => { window.held = Promise.withResolvers(); });
  const letGo = () => page.evaluate(() => window.held.resolve());
  await hold();
  await page.keyboard.type('example.com/bread');
  await page.keyboard.press('Enter');
  await page.keyboard.type('Bre');
  await letGo();
  await expect(field).toBeFocused();
  await expect(field).toHaveValue('Bre');
  await expect(search).toHaveValue('example.com/bread');
  await page.keyboard.type('ads');
  await expect(field).toHaveValue('Breads');
  await page.keyboard.press('Enter');
  await added('Breads');

  // All of it was written before the first answer, and what comes next too.
  await hold();
  await page.keyboard.type('example.com/tea');
  await page.keyboard.press('Enter');
  await page.keyboard.type('Tea');
  await page.keyboard.press('Enter');
  await page.keyboard.type('front');
  await letGo();
  await added('Tea');
  await expect(search).toHaveValue('front');
  await expect(picker.getByRole('button', { name: 'Add Front page' })).toBeVisible();

  // Words are no address, and what is written after them belongs to them. So does what is corrected.
  await hold();
  await search.fill('fro');
  await page.keyboard.press('Enter');
  await page.keyboard.type('nt');
  await letGo();
  await expect(picker.getByRole('button', { name: 'Add Front page' })).toBeVisible();
  await expect(search).toBeFocused();
  await expect(search).toHaveValue('front');
  await hold();
  await search.fill('example.com/jan');
  await page.keyboard.press('Enter');
  await page.keyboard.press('Backspace');
  await page.keyboard.type('m');
  await letGo();
  await expect(picker).toContainText('https://example.com/jam');
  await expect(search).toBeFocused();
  await expect(search).toHaveValue('example.com/jam');
  await looksLike(page, 'Bread', 'Cakes', 'Contact', 'Cakes', 'Breads', 'Tea');
});

test('one quick move is a drag, and one that was let go unheard is over', async ({ page, browserName }) => {
  await open(page, browserName, three);
  const middle = async (name) => {
    const { x, y, width, height } = await row(page, name).boundingBox();
    return [x + width / 2, y + height / 2];
  };
  const ghost = page.locator('.ghost');
  await page.mouse.move(...await middle('Contact'));
  await page.mouse.down();
  const [x, y] = await middle('Bread');
  await page.mouse.move(x, y - 12);
  await expect(ghost).toBeVisible();
  await page.mouse.up();
  await looksLike(page, 'Contact', 'Bread', 'Cakes');
  const from = await middle('Cakes');
  await unheard(page.locator('body'));
  await page.mouse.move(...from);
  await page.mouse.down();
  await page.mouse.move(from[0], from[1] - 60);
  await expect(ghost).toBeVisible();
  await page.mouse.up();
  await page.mouse.move(from[0], from[1] - 70);
  await expect(ghost).toHaveCount(0);
  await looksLike(page, 'Contact', 'Bread', 'Cakes');
});

test('an address is written, named and added with Enter, and then the next thing', async ({ page, browserName }) => {
  await open(page, browserName, three);
  await page.getByRole('link', { name: /^Add/ }).last().click();
  const picker = page.getByRole('dialog', { name: 'Add to the menu' });
  const search = picker.getByRole('searchbox');
  await expect(search).toBeFocused();
  for (const [address, name] of [['example.com', 'example.com'], ['/our-history', 'Our history']]) {
    await page.keyboard.type(address);
    await page.keyboard.press('Enter');
    const field = picker.getByLabel('Name in the menu');
    await expect(field).toBeFocused();
    await expect(field).toHaveValue(name);
    expect(await field.evaluate(({ value, selectionStart, selectionEnd }) => value.slice(selectionStart, selectionEnd))).toBe(name);
    await page.keyboard.type(`To ${name}`);
    await page.keyboard.press('Enter');
    await expect(picker.getByRole('status')).toHaveText(`To ${name} is in the menu.`);
    await expect(search).toBeFocused();
    await expect(search).toHaveValue('');
  }
  await looksLike(page, 'Bread', 'Cakes', 'Contact', 'To example.com', 'To Our history');
  // Words are looked for, and what is chosen with the pointer brings the cursor back too.
  await page.keyboard.type('front');
  await page.keyboard.press('Enter');
  await expect(search).toBeFocused();
  await picker.getByRole('button', { name: 'Add Front page' }).click();
  await expect(picker.getByRole('status')).toHaveText('Home is in the menu.');
  await expect(search).toBeFocused();
  await picker.getByRole('button', { name: 'Done' }).click();

  // For an item that's there, Enter takes the address.
  await openOf(page, 'Bread').click();
  const dialog = page.getByRole('dialog', { name: 'Edit Bread' });
  await dialog.getByRole('link', { name: /^Change.*Leads to/ }).click();
  await page.getByRole('dialog', { name: 'Leads to' }).getByRole('searchbox').fill('example.org');
  await page.keyboard.press('Enter');
  await expect(dialog.getByLabel('Address', { exact: true })).toHaveValue('https://example.org');
});

for (const [name, size] of [['a wide screen', { width: 1280, height: 800 }], ['a phone', PHONE]]) {
  test(`the ghost is seen wherever the pointer is on ${name}, also while the page scrolls`, async ({ page, browserName }) => {
    const many = Array.from({ length: 30 }, (_, index) => own(`Item ${index + 1}`, `/${index}`));
    await open(page, browserName, many);
    await page.setViewportSize(size);
    await grip(page, 'Item 1').evaluate((grip) => grip.scrollIntoView({ block: 'center' }));
    const from = await grip(page, 'Item 1').boundingBox();
    await page.mouse.move(from.x + 20, from.y + 20);
    await page.mouse.down();
    const { width, height } = size;
    for (const [x, y] of [[width / 2, height / 2], [width - 2, height / 2], [2, height / 2], [width / 2, 2], [2, 2], [width - 2, 2], [width - 2, height - 2]]) {
      await page.mouse.move(x, y, { steps: 3 });
      await expect(page.locator('.ghost')).toHaveCount(1);
      expect(await ghostIn(page, x, y), `${x}, ${y}`).toEqual({ isWhole: true, away: expect.any(Number) });
      expect((await ghostIn(page, x, y)).away).toBeLessThan(24);
    }
    // At the bottom, the page scrolls by itself until its end.
    const top = await page.evaluate(() => scrollY);
    await expect.poll(() => page.evaluate(() => scrollY)).toBeGreaterThan(top + 100);
    expect((await ghostIn(page, width - 2, height - 2)).isWhole).toBe(true);
    await page.keyboard.press('Escape');
    await page.mouse.up();
    await expect(page.locator('.ghost')).toHaveCount(0);
  });
}

/** Where a finger begins and ends, with Contact above Bread. */
async function above(page) {
  await grip(page, 'Cakes').evaluate((grip) => grip.scrollIntoView({ block: 'center' }));
  const [from, to] = [await grip(page, 'Contact').boundingBox(), await grip(page, 'Bread').boundingBox()];
  return [[from.x + 20, from.y + 20], [from.x + 20, from.y - 20], [to.x + 20, to.y + 4]];
}

test('a finger drags an item, and the page doesn’t scroll instead', async ({ page, browserName }) => {
  test.skip(browserName !== 'chromium', 'Only the driver of Chromium has a finger that moves.');
  await page.setViewportSize(PHONE);
  await open(page, browserName, three);
  const ways = await above(page);
  const session = await page.context().newCDPSession(page);
  const touch = (type, at) => session.send('Input.dispatchTouchEvent', { type, touchPoints: at ? [{ x: at[0], y: at[1] }] : [] });
  const top = await page.evaluate(() => scrollY);
  await touch('touchStart', ways[0]);
  for (const at of ways.slice(1)) await touch('touchMove', at);
  await expect(page.locator('.ghost b')).toHaveText('Contact');
  expect(await page.evaluate(() => scrollY)).toBe(top);
  await touch('touchEnd');
  await looksLike(page, 'Contact', 'Bread', 'Cakes');
  await expect(page.locator('.ghost')).toHaveCount(0);
});

test('a finger lifts a row by holding it, scrolls when it moves at once, and a tap opens it', async ({ page, browserName }) => {
  test.skip(browserName !== 'chromium', 'Only the driver of Chromium has a finger that moves.');
  await page.setViewportSize({ width: 320, height: 640 });
  const many = Array.from({ length: 20 }, (_, index) => own(`Item ${index + 1}`, `/${index}`));
  await open(page, browserName, many);
  const session = await page.context().newCDPSession(page);
  const touch = (type, at) => session.send('Input.dispatchTouchEvent', { type, touchPoints: at ? [{ x: at[0], y: at[1] }] : [] });
  const at = async (name) => {
    const { x, y } = await openOf(page, name).boundingBox();
    return [x + 60, y + 20];
  };
  await openOf(page, 'Item 5').evaluate((button) => button.scrollIntoView({ block: 'center' }));
  // It moves at once, so the page scrolls.
  const top = await page.evaluate(() => scrollY);
  let [x, y] = await at('Item 5');
  await touch('touchStart', [x, y]);
  for (const by of [15, 60, 120]) await touch('touchMove', [x, y - by]);
  await touch('touchEnd');
  await expect.poll(() => page.evaluate(() => scrollY)).toBeGreaterThan(top + 50);
  // It goes on by itself for a while.
  await page.evaluate(() => new Promise((done) => {
    let [last, times] = [scrollY, 0];
    const look = () => {
      [times, last] = [scrollY === last ? times + 1 : 0, scrollY];
      if (times > 10) done();
      else requestAnimationFrame(look);
    };
    look();
  }));
  await expect(page.locator('.ghost')).toHaveCount(0);
  await expect(page.getByRole('dialog')).toHaveCount(0);
  // It's held first.
  await openOf(page, 'Item 5').evaluate((button) => button.scrollIntoView({ block: 'center' }));
  [x, y] = await at('Item 5');
  await touch('touchStart', [x, y]);
  await expect(page.locator('.ghost b')).toHaveText('Item 5');
  const before = await page.evaluate(() => scrollY);
  const [, above] = await at('Item 4');
  await touch('touchMove', [x, above - 30]);
  expect(await page.evaluate(() => scrollY)).toBe(before);
  await touch('touchEnd');
  await expect.poll(async () => (await shown(page)).slice(2, 5)).toEqual(['Item 3', 'Item 5', 'Item 4']);
  await expect(page.getByRole('dialog')).toHaveCount(0);
  [x, y] = await at('Item 5');
  await touch('touchStart', [x, y]);
  await touch('touchEnd');
  await expect(page.getByRole('dialog', { name: 'Edit Item 5' })).toBeVisible();
});

test('events of a finger that a script makes drag an item', async ({ page, browserName }) => {
  await page.setViewportSize(PHONE);
  await open(page, browserName, three);
  await expect(grip(page, 'Contact')).toHaveCSS('touch-action', 'none');
  const [from, ...ways] = await above(page);
  const touch = (type, [x, y]) => grip(page, 'Contact').evaluate((grip, [type, clientX, clientY]) => grip.dispatchEvent(
    new PointerEvent(type, { pointerId: 7, pointerType: 'touch', isPrimary: true, button: type === 'pointermove' ? -1 : 0, buttons: type === 'pointerup' ? 0 : 1, clientX, clientY, bubbles: true, cancelable: true }),
  ), [type, x, y]);
  await touch('pointerdown', from);
  for (const at of ways) await touch('pointermove', at);
  await expect(page.locator('.ghost b')).toHaveText('Contact');
  await touch('pointerup', ways.at(-1));
  await looksLike(page, 'Contact', 'Bread', 'Cakes');
});

test('the keyboard moves an item, and it says where it is', async ({ page, browserName }) => {
  const menu = await open(page, browserName, three);
  await grip(page, 'Contact').focus();
  await page.keyboard.press('ArrowUp');
  await looksLike(page, 'Bread', 'Contact', 'Cakes');
  await said(page, 'Contact: Number 2 of 3');
  await expect(grip(page, 'Contact')).toBeFocused();
  // Two at once are done one after the other.
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowLeft');
  await page.keyboard.press('ArrowRight');
  await looksLike(page, 'Bread', '-Contact', 'Cakes');
  await said(page, 'Contact: Number 1 of 1 under Bread');
  await expect(grip(page, 'Contact')).toBeFocused();

  const more = page.getByRole('button', { name: 'More about Contact', exact: true });
  await more.focus();
  await page.keyboard.press('Enter');
  await check(page, 'menu-items');
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.locator('.menu:popover-open').getByText('Move out').click();
  await looksLike(page, 'Bread', 'Contact', 'Cakes');
  await press(page, 'Undo');
  await looksLike(page, 'Bread', '-Contact', 'Cakes');
  // It's on the screen before it's stored.
  await expect.poll(async () => (await api(page, 'GET', `/menus/${menu.id}`)).items[0].items?.[0]?.names.en).toBe('Contact');
});

test('a menu is filled, named, published and shown', async ({ page, browserName }) => {
  await join(page, browserName, 'editor', 'Mia Menu');
  await page.goto('/dashboard/menus');
  const title = `Our bakery ${crypto.randomUUID().slice(0, 8)}`;
  const entry = await api(page, 'POST', '/content/page', { title });
  await api(page, 'POST', `/entries/${entry.id}/publish`, { version: entry.version });
  const name = `Bakery ${crypto.randomUUID().slice(0, 8)}`;
  await page.getByLabel('Name', { exact: true }).fill(name);
  // With the keyboard: the lists above grow while the other browsers make menus, and move what is under the pointer.
  const start = page.getByRole('checkbox', { name: 'Start with the pages that the site has' });
  await start.press('Space');
  await expect(start).not.toBeChecked();
  await page.getByRole('button', { name: 'Make the menu' }).press('Enter');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText(name);
  await expect(page.getByText('Add the first item')).toBeVisible();
  await check(page, 'menu-empty');
  await page.setViewportSize({ width: 1280, height: 800 });

  await page.getByRole('link', { name: 'Add the first item' }).click();
  const picker = page.getByRole('dialog', { name: 'Add to the menu' });
  const search = picker.getByRole('searchbox');
  await expect(picker).toContainText('Last in the menu');
  // The list follows what is typed.
  await search.fill(title);
  await expect(picker.getByRole('listitem')).toHaveCount(1);
  await check(page, 'menu-picker');
  await page.setViewportSize({ width: 1280, height: 800 });
  await picker.getByRole('button', { name: `Add ${title}` }).click();
  await expect(picker.getByRole('status')).toHaveText(`${title} is in the menu.`);
  await expect(picker.getByRole('listitem')).toContainText('In the menu');
  await search.fill('');
  await picker.getByRole('button', { name: 'Add Front page' }).click();
  // By the name that visitors see, with what it is under it.
  await looksLike(page, title, 'Home');
  await expect(openOf(page, 'Home').locator('small')).toHaveText('Front page');
  await search.fill('javascript:alert(1)');
  await expect(picker).toContainText('That address can’t be used.');
  await search.fill('example.com');
  await expect(picker.getByLabel('Name in the menu')).toHaveValue('example.com');
  await check(page, 'menu-picker-address');
  await page.setViewportSize({ width: 1280, height: 800 });
  await picker.getByLabel('Name in the menu').fill('Shop');
  await picker.getByRole('button', { name: 'Add the address' }).click();
  await looksLike(page, title, 'Home', 'Shop');
  // It was typed for this one.
  await expect(search).toHaveValue('');
  await picker.getByRole('button', { name: 'Done' }).click();

  await openOf(page, 'Shop').click();
  const dialog = page.getByRole('dialog', { name: 'Edit Shop' });
  await dialog.getByLabel('Name in the menu').fill('Webshop');
  await dialog.getByRole('button', { name: 'Save' }).click();
  await looksLike(page, title, 'Home', 'Webshop');
  await expect(page.getByRole('dialog')).toHaveCount(0);

  await grip(page, 'Webshop').press('ArrowRight');
  await looksLike(page, title, 'Home', '-Webshop');
  await check(page, 'menu-filled');
  await page.setViewportSize({ width: 1280, height: 800 });
  await press(page, 'Publish');
  await expect(page.locator('.menu-state .status')).toHaveText('Published');
  await expect(page.locator('.toast')).toHaveText('Published.');
  await expect(page.getByRole('heading', { level: 1 })).toBeFocused();
  await page.goto('/dashboard/menus');
  await expect(page.getByRole('link', { name })).toBeVisible();
  // The three browsers share the site, so what the footer shows in the end is up to the last one. Each hears that it's done.
  const footer = page.locator('.menu-place').filter({ hasText: 'Footer' }).getByRole('combobox');
  await footer.selectOption({ label: name });
  await expect(page.locator('.toast')).toHaveText(/Saved. Visitors see it now./);
  await check(page, 'menus');
});

/** Let the answer to the next step wait, as on a slow connection. The site has done it by then. */
async function holdStep(page) {
  let release;
  const held = new Promise((done) => (release = done));
  const done = Promise.withResolvers();
  await page.route('**/step', async (route) => {
    // The browser's own request says where it's from.
    const headers = { ...route.request().headers(), origin: new URL(page.url()).origin, 'sec-fetch-site': 'same-origin' };
    const response = await route.fetch({ headers });
    done.resolve();
    await held;
    await route.fulfill({ response });
  }, { times: 1 });
  return { release, isDone: done.promise };
}

test('what is pressed while a step is on its way comes after it, and isn’t lost', async ({ page, browserName }) => {
  const menu = await open(page, browserName, three);
  const url = page.url();
  const now = () => api(page, 'GET', `/menus/${menu.id}`);
  // Publishing.
  let step = await holdStep(page);
  await grip(page, 'Cakes').press('ArrowRight');
  await step.isDone;
  await looksLike(page, 'Bread', '-Cakes', 'Contact');
  await press(page, 'Publish');
  expect((await now()).state).toBe('draft');
  step.release();
  await expect(page.locator('.menu-state .status')).toHaveText('Published');
  expect((await now()).state).toBe('published');

  // A form that leads to another page.
  step = await holdStep(page);
  await grip(page, 'Cakes').press('ArrowLeft');
  await step.isDone;
  await press(page, `More about ${menu.name}`);
  await page.getByRole('menuitem', { name: 'Duplicate' }).click();
  expect(page.url()).toBe(url);
  step.release();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText(`Copy of ${menu.name}`);
  await looksLike(page, 'Bread', 'Cakes', 'Contact');

  // A link.
  await page.goto(url);
  step = await holdStep(page);
  await grip(page, 'Cakes').press('ArrowRight');
  await step.isDone;
  await page.locator('.crumbs').getByRole('link', { name: 'Menus', exact: true }).click();
  expect(page.url()).toBe(url);
  step.release();
  await page.waitForURL('**/dashboard/menus');
  expect((await now()).items[0].items[0].names.en).toBe('Cakes');
});

test('someone who leaves while a step is on its way gets where they go', async ({ page, browserName }) => {
  const menu = await open(page, browserName, three);
  const step = await holdStep(page);
  await grip(page, 'Cakes').press('ArrowRight');
  await step.isDone;
  // As a bookmark does.
  await page.evaluate(() => location.assign('/dashboard/settings'));
  await page.waitForURL(/dashboard\/settings/);
  step.release();
  await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
  expect(page.url()).toContain('/dashboard/settings');
  expect((await api(page, 'GET', `/menus/${menu.id}`)).items[0].items[0].names.en).toBe('Cakes');
});

const more = async (page, name, what) => {
  await press(page, `More about ${name}`);
  await page.getByRole('menuitem', { name: what, exact: true }).click();
};

test('something is added where one asks, and shows itself', async ({ page, browserName }) => {
  const many = Array.from({ length: 30 }, (_, index) => own(`Item ${index + 1}`, `/${index}`));
  await open(page, browserName, many);
  const picker = page.getByRole('dialog', { name: 'Add to the menu' });
  const add = async (address) => {
    await picker.getByRole('searchbox').fill(address);
    await picker.getByLabel('Name in the menu').press('Enter');
  };
  // After the last one, from the way to add above all of them: it goes first, and the next after it.
  await page.getByRole('link', { name: 'Add First in the menu' }).click();
  await add('/one');
  await expect(picker.getByRole('status')).toHaveText('One is in the menu.');
  await expect(picker).toContainText('After One');
  await add('/two');
  await expect(picker.getByRole('status')).toHaveText('Two is in the menu.');
  await expect.poll(async () => (await shown(page)).slice(0, 3)).toEqual(['One', 'Two', 'Item 1']);
  // Taking it back there is about the last one.
  await picker.getByRole('button', { name: 'Undo' }).click();
  await expect.poll(async () => (await shown(page)).slice(0, 2)).toEqual(['One', 'Item 1']);
  await picker.getByRole('button', { name: 'Done' }).click();
  await expect(row(page, 'One')).toHaveClass(/is-new/);
  await expect(row(page, 'One')).toBeInViewport({ ratio: 1 });
  await expect(openOf(page, 'One')).toBeFocused();
  await expect(row(page, 'One')).not.toHaveClass(/is-new/);

  // At the end of a long menu.
  await page.evaluate(() => scrollTo(0, 0));
  await page.getByRole('link', { name: 'Add Last in the menu' }).click();
  await add('/end');
  // Closed at once, before the answer is there.
  await page.keyboard.press('Escape');
  await expect(row(page, 'End')).toBeInViewport({ ratio: 1 });

  await more(page, 'Item 3', 'Add under');
  await expect(picker).toContainText('Under Item 3');
  await add('/deep');
  await expect(row(page, 'Deep')).toHaveAttribute('data-level', '1');
});

test('an item is duplicated with those under it, and removing one can be taken back there', async ({ page, browserName }) => {
  await open(page, browserName, [own('Bread', '/bread', [own('Rye', '/rye')]), own('Cakes', '/cakes')]);
  await more(page, 'Bread', 'Duplicate');
  await looksLike(page, 'Bread', '-Rye', 'Bread', '-Rye', 'Cakes');
  await expect(list(page).locator('.is-new')).toHaveCount(1);
  await expect(row(page, 'Bread').nth(1)).toHaveClass(/is-new/);
  await expect(openOf(page, 'Bread').nth(1)).toBeFocused();
  await more(page, 'Cakes', 'Remove from the menu');
  await looksLike(page, 'Bread', '-Rye', 'Bread', '-Rye');
  const toast = page.locator('.toast');
  await expect(toast).toContainText('Cakes is removed from the menu.');
  await toast.getByRole('button', { name: 'Undo' }).click();
  await looksLike(page, 'Bread', '-Rye', 'Bread', '-Rye', 'Cakes');
});

/** The window where one chooses what `name` leads to, and an answer to it that waits until it's let go. */
async function choosing(page, name) {
  const picker = page.getByRole('dialog', { name: 'Leads to' });
  await openOf(page, name).click();
  await page.getByRole('dialog', { name: /^Edit/ }).getByRole('link', { name: /^Change.*Leads to/ }).click();
  let go;
  const held = new Promise((resolve) => (go = resolve));
  /** The next answer is on its way until `go`, and has come when `came` is. */
  const hold = async (words) => {
    const isIt = (address) => new URL(address).searchParams.get('find') === words;
    await page.route((url) => isIt(url), async (route) => {
      await held;
      await route.continue();
    });
    const asked = page.waitForRequest((request) => isIt(request.url()));
    const came = page.waitForResponse((answer) => isIt(answer.url())).then((answer) => answer.finished());
    await picker.getByRole('searchbox').fill(words);
    await asked;
    return { go, came };
  };
  return { picker, hold };
}

for (const way of ['a mouse', 'the keyboard', 'a finger']) {
  test(`what is pressed with ${way} counts, also when a new answer comes before it's let go`, async ({ page, browserName }) => {
    await open(page, browserName, [own('Bread', '/bread')]);
    const code = crypto.randomUUID().slice(0, 8);
    // The longer words find only the second, which is then where the first was.
    for (const title of [`Shop ${code} here`, `Shop ${code} there`]) await api(page, 'POST', '/content/page', { title });
    const { picker, hold } = await choosing(page, 'Bread');
    await picker.getByRole('searchbox').fill(`Shop ${code}`);
    await expect(picker.locator('.pick-row')).toHaveCount(2);
    const first = picker.locator('.pick-row').first();
    const pressed = await first.getAttribute('data-title');
    const other = pressed.endsWith('there') ? 'here' : 'there';
    const { go, came } = await hold(`Shop ${code} ${other}`);
    const { x, y, width, height } = await first.boundingBox();
    const at = [x + width / 2, y + height / 2];
    const touch = (type) => first.dispatchEvent(type, { pointerType: 'touch', pointerId: 7, isPrimary: true, bubbles: true, clientX: at[0], clientY: at[1] });
    if (way === 'a mouse') {
      await page.mouse.move(...at);
      await page.mouse.down();
    } else if (way === 'the keyboard') {
      await first.focus();
      await page.keyboard.down('Space');
    } else await touch('pointerdown');
    go();
    await came;
    await page.evaluate(() => new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve))));
    if (way === 'a mouse') await page.mouse.up();
    else if (way === 'the keyboard') await page.keyboard.up('Space');
    else {
      // The click after a touch comes later than the finger that is lifted.
      await touch('pointerup');
      await page.evaluate(([x, y]) => document.elementFromPoint(x, y).click(), at);
    }
    await expect(picker).toBeHidden();
    await expect(page.getByRole('dialog', { name: /^Edit/ }).locator('[data-chosen]:has([name=leads]) bdi')).toContainText(pressed);
  });
}

test('a press that comes to nothing lets the new answer in', async ({ page, browserName }) => {
  await open(page, browserName, [own('Bread', '/bread')]);
  const code = crypto.randomUUID().slice(0, 8);
  for (const title of [`Shop ${code} here`, `Shop ${code} there`]) await api(page, 'POST', '/content/page', { title });
  const { picker, hold } = await choosing(page, 'Bread');
  await picker.getByRole('searchbox').fill(`Shop ${code}`);
  await expect(picker.locator('.pick-row')).toHaveCount(2);
  const { go, came } = await hold(`Shop ${code} here`);
  await picker.locator('.pick-row').first().hover();
  await page.mouse.down();
  go();
  await came;
  await picker.getByRole('heading', { name: 'Leads to' }).hover();
  await expect(picker.locator('.pick-row')).toHaveCount(2);
  await page.mouse.up();
  await expect(picker.locator('.pick-row')).toHaveCount(1);
  await expect(picker).toBeVisible();
});

test('the window for choosing says what it is before its answer is there', async ({ page, browserName }) => {
  await open(page, browserName, [own('Bread', '/bread')]);
  let go;
  const held = new Promise((resolve) => (go = resolve));
  await page.route(/\/(pick|icon)\?/, async (route) => {
    await held;
    await route.continue();
  });
  const named = async (name, asks) => {
    const window = page.getByRole('dialog', { name, exact: true });
    await expect(window).toBeVisible();
    await expect(window.getByRole('searchbox', { name: asks, exact: true })).toBeVisible();
    await expect(window.getByRole('heading', { level: 2, name })).toBeVisible();
    await expect(window.locator('.pick-row')).toHaveCount(0);
    await window.getByRole('button', { name: 'Close' }).click();
  };
  await page.locator('.tree-add').last().click();
  await named('Add to the menu', 'Search, or write an address');
  await openOf(page, 'Bread').click();
  const dialog = page.getByRole('dialog', { name: /^Edit/ });
  await dialog.getByRole('link', { name: /^Change.*Leads to/ }).click();
  await named('Leads to', 'Search, or write an address');
  await dialog.getByRole('link', { name: /^Change.*Icon/ }).click();
  await named('Choose an icon', 'Search for an icon');
  go();
});

test('an item that leads to something else has its new title, also when the page has it before the window is closed', async ({ page, browserName }) => {
  await open(page, browserName, [{ front: true }]);
  const title = `History ${crypto.randomUUID().slice(0, 8)}`;
  await api(page, 'POST', '/content/page', { title });
  const dialog = page.getByRole('dialog', { name: /^Edit/ });
  const picker = page.getByRole('dialog', { name: 'Leads to' });
  await openOf(page, 'Home').click();
  await dialog.getByRole('link', { name: /^Change.*Leads to/ }).click();
  await picker.getByRole('searchbox').fill(title);
  await picker.getByRole('button', { name: title }).click();
  await expect(picker).toBeHidden();
  // A busy browser says late that the window is closed.
  await page.evaluate(() => addEventListener('close', (event) => {
    event.stopImmediatePropagation();
    window.sayClosed = () => event.target.dispatchEvent(new Event('close'));
  }, { capture: true, once: true }));
  await dialog.getByRole('button', { name: 'Save' }).click();
  await looksLike(page, title);
  // The browser itself can be late too.
  await page.waitForFunction(() => window.sayClosed);
  await page.evaluate(() => window.sayClosed());
  await openOf(page, title).click();
  await expect(dialog.locator('.follows strong')).toHaveText(title);
  await dialog.getByRole('button', { name: 'Write another' }).click();
  await expect(dialog.getByLabel('Name in the menu')).toHaveValue(title);
});

test('an item leads to something else, and keeps its name when it has one of its own', async ({ page, browserName }) => {
  const menu = await open(page, browserName, [{ front: true }]);
  const title = `History ${crypto.randomUUID().slice(0, 8)}`;
  await api(page, 'POST', '/content/page', { title });
  const dialog = page.getByRole('dialog', { name: /^Edit/ });
  const picker = page.getByRole('dialog', { name: 'Leads to' });
  const field = dialog.getByLabel('Name in the menu');
  const save = () => dialog.getByRole('button', { name: 'Save' }).click();
  const change = async (find, choice) => {
    await dialog.getByRole('link', { name: /^Change.*Leads to/ }).click();
    await picker.getByRole('searchbox').fill(find);
    await picker.getByRole('button', { name: choice }).click();
    await expect(picker).toBeHidden();
  };
  // It follows the title, and says so.
  await openOf(page, 'Home').click();
  await expect(field).toBeHidden();
  await expect(dialog).toContainText('Follows the title');
  await change(title, title);
  await expect(dialog.locator('.follows strong')).toHaveText(title);
  await check(page, 'menu-item');
  await page.setViewportSize({ width: 1280, height: 800 });
  await save();
  await looksLike(page, title);
  // A name of its own, and back.
  await openOf(page, title).click();
  await dialog.getByRole('button', { name: 'Write another' }).click();
  await expect(field).toBeFocused();
  await expect(field).toHaveValue(title);
  await field.fill('Ours');
  await save();
  await looksLike(page, 'Ours');
  await openOf(page, 'Ours').click();
  await expect(field).toHaveValue('Ours');
  await change('example.com', 'Use this address');
  await expect(dialog.getByLabel('Address')).toHaveValue('https://example.com');
  await save();
  await expect(dialog).toHaveCount(0);
  await looksLike(page, 'Ours');
  await expect(row(page, 'Ours')).toContainText('https://example.com');
  await press(page, 'Undo');
  await expect(row(page, 'Ours')).not.toContainText('https://example.com');
  await openOf(page, 'Ours').click();
  await dialog.getByRole('button', { name: `Use the title: ${title}` }).click();
  await expect(dialog.getByRole('button', { name: 'Write another' })).toBeFocused();
  await save();
  await looksLike(page, title);
  // Without a name of its own, an address keeps the one that it showed.
  await openOf(page, title).click();
  await change('/there', 'Use this address');
  await expect(field).toHaveValue(title);
  // Cancelling forgets all of it.
  await dialog.getByRole('button', { name: 'Cancel' }).click();
  await openOf(page, title).click();
  await expect(field).toBeHidden();
  await expect(dialog.locator('.chosen').first()).toContainText(title);
  await dialog.getByRole('button', { name: 'Cancel' }).click();
  expect((await api(page, 'GET', `/menus/${menu.id}`)).items[0].names).toEqual({});
});

test('a row is dragged with the mouse, and pressing it opens it', async ({ page, browserName }) => {
  await open(page, browserName, three);
  const button = openOf(page, 'Contact');
  await button.evaluate((button) => button.scrollIntoView({ block: 'center' }));
  const [from, to] = [await button.boundingBox(), await grip(page, 'Bread').boundingBox()];
  await page.mouse.move(from.x + 90, from.y + 20);
  await page.mouse.down();
  await page.mouse.move(from.x + 90, to.y + 2, { steps: 5 });
  await page.mouse.up();
  await looksLike(page, 'Contact', 'Bread', 'Cakes');
  // Letting go of it wasn't pressing it.
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await button.click();
  await expect(page.getByRole('dialog', { name: 'Edit Contact' })).toBeVisible();
});

test('others see each change at once, and two people don’t undo each other', async ({ page, browserName, browser, problems }) => {
  const menu = await open(page, browserName, [...three, own('Jobs', '/jobs')]);
  const context = await browser.newContext({ reducedMotion: 'reduce' });
  const other = await context.newPage();
  await join(other, browserName, 'editor', 'Bo Beside');
  await other.goto(`/dashboard/menus/${menu.id}`);
  await looksLike(other, 'Bread', 'Cakes', 'Contact', 'Jobs');
  await grip(page, 'Contact').focus();
  await page.keyboard.press('ArrowUp');
  await looksLike(other, 'Bread', 'Contact', 'Cakes', 'Jobs');
  await expect(other.locator('.menu-last')).toContainText('1 moved');

  // Both at the same time, each with something else.
  await grip(other, 'Jobs').focus();
  await Promise.all([page.keyboard.press('ArrowRight'), other.keyboard.press('ArrowUp')]);
  for (const one of [page, other]) await looksLike(one, 'Bread', '-Contact', 'Jobs', 'Cakes');
  expect((await api(page, 'GET', `/menus/${menu.id}/history`)).changes).toHaveLength(4);

  // One drags while the other changes the list. Where it lands is where the line says, in the list as it is now.
  await list(page).evaluate((list) => list.scrollIntoView({ block: 'center' }));
  const from = await grip(page, 'Cakes').boundingBox();
  await page.mouse.move(from.x + 10, from.y + 10);
  await page.mouse.down();
  await page.mouse.move(from.x + 10, from.y - 20, { steps: 3 });
  await expect(page.locator('.ghost b')).toHaveText('Cakes');
  await grip(other, 'Jobs').press('ArrowUp');
  await looksLike(page, 'Jobs', 'Bread', '-Contact', 'Cakes');
  await expect(page.locator('.is-moving')).toHaveCount(1);
  const first = await grip(page, 'Jobs').boundingBox();
  await page.mouse.move(from.x + 10, first.y, { steps: 3 });
  await page.mouse.up();
  for (const one of [page, other]) await looksLike(one, 'Cakes', 'Jobs', 'Bread', '-Contact');
  await context.close();
  forgetLostRequests(problems);
});

test('what someone else writes in the meantime is never written over without a choice', async ({ page, browserName, browser, problems }) => {
  const menu = await open(page, browserName, three);
  const context = await browser.newContext({ reducedMotion: 'reduce' });
  const other = await context.newPage();
  await join(other, browserName, 'editor', 'Bo Beside');
  await other.goto(`/dashboard/menus/${menu.id}`);
  /** What the other one does, at the version that is there now. */
  const change = async (names, edit = {}) => {
    const { version, items } = await api(other, 'GET', `/menus/${menu.id}`);
    const wanted = items.map(({ id }, index) => ({ id, names: names[index] ? { en: names[index] } : {} }));
    const answer = await api(other, 'POST', `/menus/${menu.id}/change`, { version, items: wanted, ...edit });
    expect(answer.error).toBeUndefined();
  };
  const names = async () => (await api(page, 'GET', `/menus/${menu.id}`)).items.map(({ names }) => names.en);
  const dialog = page.getByRole('dialog');
  const field = dialog.getByLabel('Name in the menu');

  // Both change the same name. Saving says no, and nothing that was typed is gone.
  await openOf(page, 'Bread').click();
  await field.fill('Rolls');
  await change(['Loaves']);
  await expect(page.locator('.tree-item b').first()).toHaveText('Loaves');
  const notice = dialog.locator('.notice');
  await expect(notice).toContainText('Someone else has changed this in the meantime');
  await expect(notice).toContainText('Name in the menu: Loaves');
  await dialog.getByRole('button', { name: 'Save' }).click();
  await expect(dialog.getByRole('alert').filter({ hasText: 'Someone has changed this' })).toBeVisible();
  expect(await names()).toEqual(['Loaves', 'Cakes', 'Contact']);
  await expect(field).toHaveValue('Rolls');
  await check(page, 'menu-meanwhile');
  await page.setViewportSize({ width: 1280, height: 800 });
  await notice.getByRole('button', { name: 'Keep mine' }).click();
  await expect(notice).toHaveCount(0);
  await expect(field).toHaveValue('Rolls');
  await expect(field).toBeFocused();
  await dialog.getByRole('button', { name: 'Save' }).click();
  await looksLike(page, 'Rolls', 'Cakes', 'Contact');
  await expect(dialog).toHaveCount(0);

  // The other way.
  await openOf(page, 'Rolls').click();
  await field.fill('Buns');
  await change(['Baguettes']);
  await notice.getByRole('button', { name: 'Use theirs' }).click();
  await expect(field).toHaveValue('Baguettes');
  await dialog.getByRole('button', { name: 'Cancel' }).click();

  // What was typed in a window that was closed is forgotten, and can't be saved later over what came after it.
  await openOf(page, 'Baguettes').click();
  await field.fill('Forgotten');
  await dialog.getByRole('button', { name: 'Cancel' }).click();
  await change(['Bread']);
  await openOf(page, 'Bread').click();
  await expect(field).toHaveValue('Bread');

  // Changes to something else are no reason to ask, also when they move what the window is about.
  await field.fill('Fresh bread');
  await grip(other, 'Bread').press('ArrowDown');
  await looksLike(page, 'Cakes', 'Bread', 'Contact');
  expect(await dialog.evaluate((dialog) => dialog.matches(':modal'))).toBe(true);
  await expect(notice).toHaveCount(0);
  await dialog.getByRole('button', { name: 'Save' }).click();
  await looksLike(page, 'Cakes', 'Fresh bread', 'Contact');

  // The name of the menu is no different.
  await press(page, `More about ${menu.name}`);
  await page.getByRole('menuitem', { name: 'Rename' }).click();
  await dialog.getByLabel('Name', { exact: true }).fill('Mine');
  await change([], { name: 'Theirs' });
  await expect(notice).toContainText('Theirs');
  await dialog.getByRole('button', { name: 'Save' }).click();
  await expect(dialog.getByRole('alert').filter({ hasText: 'Someone has changed this' })).toBeVisible();
  expect((await api(page, 'GET', `/menus/${menu.id}`)).name).toBe('Theirs');
  await notice.getByRole('button', { name: 'Keep mine' }).click();
  await dialog.getByRole('button', { name: 'Save' }).click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Mine');

  // What a window was about can be taken away.
  await openOf(page, 'Contact').click();
  await field.fill('Get in touch');
  const { version, items } = await api(other, 'GET', `/menus/${menu.id}`);
  await api(other, 'POST', `/menus/${menu.id}/change`, { version, items: items.slice(0, 2).map(({ id }) => ({ id })) });
  await expect(dialog).toContainText('What you had open isn’t there any more. Someone else has changed or removed it. What you wrote is still here, so you can copy it.');
  await expect(field).toHaveValue('Get in touch');
  await expect(dialog.getByRole('button', { name: 'Save' })).toHaveCount(0);
  await looksLike(page, 'Cakes', 'Fresh bread');
  await check(page, 'menu-gone');
  await page.setViewportSize({ width: 1280, height: 800 });
  await dialog.getByRole('button', { name: 'Cancel' }).click();
  await expect(dialog).toHaveCount(0);
  await looksLike(page, 'Cakes', 'Fresh bread');
  await context.close();
  forgetLostRequests(problems);
});

test('everything works without scripts', async ({ page, browserName, browser, baseURL }) => {
  const menu = await open(page, browserName, three);
  const context = await browser.newContext({ baseURL, javaScriptEnabled: false, storageState: await page.context().storageState() });
  const plain = await context.newPage();
  await plain.goto(`/dashboard/menus/${menu.id}`);
  await expect(plain.locator('.grip').first()).toBeHidden();
  await plain.getByRole('button', { name: 'More about Contact', exact: true }).click();
  await plain.locator('.menu:popover-open').getByText('Move up').click();
  await expect(plain.locator('.tree-item b')).toHaveText(['Bread', 'Contact', 'Cakes']);
  // Choosing is a page of its own, and what was added there can be taken back there.
  await plain.getByRole('link', { name: 'Add Last in the menu' }).click();
  await plain.getByRole('searchbox').fill('/jobs');
  await plain.getByRole('button', { name: 'Show' }).click();
  await plain.getByRole('button', { name: 'Add the address' }).click();
  await expect(plain.locator('.notice')).toContainText('Jobs is in the menu.');
  await plain.getByRole('button', { name: 'Undo' }).click();
  await plain.getByRole('button', { name: 'Add Front page' }).click();
  await plain.getByRole('link', { name: 'Done' }).click();
  await expect(plain.locator('.tree-item b')).toHaveText(['Bread', 'Contact', 'Cakes', 'Home']);
  await plain.goto(`/dashboard/menus/${menu.id}`);
  await plain.getByRole('button', { name: 'Edit Home' }).click();
  await expect(plain.getByRole('dialog').getByLabel('Name in the menu')).toBeVisible();
  await context.close();
});

const long = ['Bread and rolls', 'Cakes', 'Our history', 'Opening hours', 'Courses', 'Wholesale', 'Contact us', 'Jobs', 'Press'];

/** The same menu for a phone and a desk, with every level. */
const bakery = [{ front: true }, own('Bread', '/bread', [own('Rye', '/rye'), own('Wheat', '/wheat', [own('With seeds', '/seeds')])]), own('Contact', '/contact')];
/** The links that someone can see, with a dash for each level. */
const visible = (nav) => nav.getByRole('link').evaluateAll((links) => links.filter((link) => link.checkVisibility({ visibilityProperty: true })).map((link) => {
  let level = -1;
  for (let at = link.closest('ul'); at; at = at.parentElement.closest('ul')) level += 1;
  return `${'-'.repeat(level)}${link.textContent.trim()} ${link.getAttribute('href')}`;
}));

test('a phone and a wide screen show the same links', async ({ page, browserName }) => {
  const menu = await open(page, browserName, bakery);
  const all = ['Home /', 'Bread /bread', '-Rye /rye', '-Wheat /wheat', '--With seeds /seeds', 'Contact /contact'];
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto(`/dashboard/menus/${menu.id}/preview`);
  const nav = page.getByRole('navigation', { name: 'Main menu' });
  expect(await visible(nav)).toEqual(all.filter((link) => !link.startsWith('-')));
  await nav.getByRole('button', { name: 'More under Bread' }).click();
  await expect(nav.getByRole('link', { name: 'Rye' })).toBeVisible();
  const desk = await visible(nav);
  await page.setViewportSize(PHONE);
  await page.reload();
  await page.locator('.open-menu').click();
  await expect(nav.getByRole('link', { name: 'Contact' })).toBeVisible();
  await nav.locator('summary').click();
  const phone = await visible(nav);
  expect(phone).toEqual(desk);
  expect(phone).toEqual(all);
});

test('from right to left, the look of a site is the other way round', async ({ page, browserName }) => {
  const menu = await open(page, browserName, bakery);
  const nav = page.getByRole('navigation', { name: 'Main menu' });
  /** Where things are across the page, from its left. */
  const places = async (width) => {
    await page.setViewportSize({ width, height: 800 });
    if (width === PHONE.width) {
      await page.locator('.open-menu').click();
      if (await nav.locator('.fold:not([open])').count()) await nav.locator('summary').click();
    }
    else await nav.getByRole('button', { name: 'More under Bread' }).click();
    await expect(nav.getByRole('link', { name: 'With seeds' })).toBeVisible();
    const found = await page.evaluate(() => {
      const room = document.documentElement.clientWidth;
      const shown = [...document.querySelectorAll('#menu a, #menu button, #menu ul, .name')].filter((one) => one.checkVisibility({ visibilityProperty: true }));
      return { room, all: shown.map((one) => one.getBoundingClientRect()).map(({ left, right }) => [left, right]) };
    });
    await page.keyboard.press('Escape');
    return found;
  };
  for (const width of [1280, PHONE.width]) {
    await page.goto(`/dashboard/menus/${menu.id}/preview`);
    const { all, room } = await places(width);
    expect(all.length).toBeGreaterThan(5);
    await page.evaluate(() => { document.documentElement.dir = 'rtl'; });
    const other = await places(width);
    expect(other.room).toBe(room);
    other.all.forEach(([left, right], index) => {
      expect(Math.abs(room - right - all[index][0]), `${width}, ${index}`).toBeLessThan(2);
      expect(Math.abs(room - left - all[index][1]), `${width}, ${index}`).toBeLessThan(2);
    });
  }
});

test('visitors on a wide screen open a submenu by keyboard', async ({ page, browserName }) => {
  const menu = await open(page, browserName, bakery);
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto(`/dashboard/menus/${menu.id}/preview`);
  const nav = page.getByRole('navigation', { name: 'Main menu' });
  await expect(nav).toBeVisible();
  await expect(page.locator('.open-menu')).toBeHidden();
  await expect(nav.getByRole('link', { name: 'Home' })).toHaveAttribute('aria-current', 'page');
  await expect(nav.getByRole('link', { name: 'Rye' })).toBeHidden();
  const more = nav.getByRole('button', { name: 'More under Bread' });
  await more.focus();
  await page.keyboard.press('Enter');
  await expect(nav.getByRole('link', { name: 'Rye' })).toBeVisible();
  // It opens below its button, and inside the window.
  const [button, box] = [await more.boundingBox(), await page.locator('#menu-2').boundingBox()];
  expect(box.y).toBeGreaterThanOrEqual(button.y + button.height - 2);
  expect(box.y - button.y - button.height).toBeLessThan(24);
  expect(Math.abs(box.x + box.width / 2 - button.x)).toBeLessThan(box.width + 40);
  await page.keyboard.press('Escape');
  await expect(nav.getByRole('link', { name: 'Rye' })).toBeHidden();
  await expect(more).toBeFocused();
  await more.click();
  await check(page, 'header-submenu', { widths: [1440] });
});

test('visitors on a phone get the menu in a sheet', async ({ page, browserName }) => {
  const menu = await open(page, browserName, bakery);
  await page.setViewportSize(PHONE);
  await page.goto(`/dashboard/menus/${menu.id}/preview`);
  await check(page, 'header-closed');
  await page.setViewportSize(PHONE);
  const opens = page.locator('.open-menu');
  await expect(opens).toBeVisible();
  await expect(page.getByRole('link', { name: 'Contact' })).toBeHidden();
  await opens.focus();
  await page.keyboard.press('Enter');
  const nav = page.getByRole('navigation', { name: 'Main menu' });
  await expect(nav.getByRole('link', { name: 'Contact' })).toBeVisible();
  await expect(nav.getByRole('button', { name: 'Close' })).toBeFocused();
  await check(page, 'header-open', { widths: [PHONE.width] });
  await expect(nav.getByRole('link', { name: 'Rye' })).toBeHidden();
  await nav.locator('summary').click();
  await expect(nav.getByRole('link', { name: 'Rye' })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(nav).toBeHidden();
  await expect(opens).toBeFocused();
});

test('a long menu is a button on a wide screen too', async ({ page, browserName }) => {
  const menu = await open(page, browserName, long.map((name, index) => own(name, `/${index}`)));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto(`/dashboard/menus/${menu.id}/preview`);
  await expect(page.locator('.open-menu')).toBeVisible();
  await page.locator('.open-menu').click();
  const nav = page.getByRole('navigation', { name: 'Main menu' });
  await expect(nav.getByRole('link')).toHaveCount(9);
  await check(page, 'header-long', { widths: [1440] });
  await nav.getByRole('button', { name: 'Close' }).click();
  await expect(nav).toBeHidden();
});

for (const [name, size] of [['a wide screen', { width: 1280, height: 800 }], ['a phone', PHONE]]) test.describe(() => {
  test.use({ viewport: size, hasTouch: size === PHONE });
  test(`on ${name}, the second press of a double one on an item does nothing in the window that opened there, and doesn’t close it`, async ({ page, browserName }) => {
    test.setTimeout(120_000);
    await open(page, browserName, Array.from({ length: 10 }, (_, index) => own(`Item ${index}`, `/${index}`)));
    // Playwright has no touch in Firefox, and in WebKit its second touch is always a first one.
    const press = async (x, y, clickCount) => {
      if (size === PHONE && browserName === 'chromium') return page.touchscreen.tap(x, y);
      await page.mouse.move(x, y);
      await page.mouse.down({ clickCount });
      return page.mouse.up({ clickCount });
    };
    const window = page.locator('dialog[open]');
    /** Everything that is chosen or written in it. */
    const says = () => window.locator('form').evaluate((form) => JSON.stringify([...new FormData(form)]));
    for (let index = 0; index < 10; index += 1) {
      const item = openOf(page, `Item ${index}`);
      await item.scrollIntoViewIfNeeded();
      const { x, y, width, height } = await item.boundingBox();
      for (const part of [.04, .3, .5, .7]) {
        const at = [x + width * part, y + height / 2];
        const where = `item ${index}, ${part}`;
        await press(...at, 1);
        await expect(window, where).toHaveCount(1);
        const before = await says();
        const focused = await page.evaluate(() => document.activeElement.name ?? document.activeElement.nodeName);
        await press(...at, 2);
        // What a press does is done when the next one is.
        await page.evaluate(() => new Promise((done) => { requestAnimationFrame(() => requestAnimationFrame(done)); }));
        await expect(window, where).toHaveCount(1);
        expect(await says(), where).toBe(before);
        expect(await page.evaluate(() => document.activeElement.name ?? document.activeElement.nodeName), where).toBe(focused);
        await page.keyboard.press('Escape');
        await expect(window, where).toHaveCount(0);
      }
    }
  });
});
