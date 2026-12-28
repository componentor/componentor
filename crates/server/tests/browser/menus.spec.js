// The page Menus, and what a menu becomes for visitors (record 0013). All tests share one site, so each looks at a menu
// of its own, and at the preview of it rather than at the header that everyone sees.
import { check, expect, forgetLostRequests, join, PHONE, press, test } from './support.js';

/** Ask the API as the person who is signed in on this page. */
const api = (page, method, path, body) => page.evaluate(async ([method, path, body]) => {
  const headers = body ? { 'content-type': 'application/json' } : {};
  const answer = await fetch(`/api/v1${path}`, { method, headers, body: body && JSON.stringify(body) });
  return answer.json();
}, [method, path, body]);

const own = (name, address = '/', items = []) => ({ address, names: { en: name }, items });
const list = (page) => page.locator('[data-tree]');
const row = (page, name) => list(page).locator('.tree-item').filter({ has: page.locator('b').getByText(name, { exact: true }) });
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
  await expect(ghost).toHaveText('Contact');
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
  await expect(ghost).toBeVisible();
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
  await expect(ghost).toHaveText(/Cakes\s*\+1/);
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
  await expect(page.locator('.ghost')).toHaveText('Contact');
  expect(await page.evaluate(() => scrollY)).toBe(top);
  await touch('touchEnd');
  await looksLike(page, 'Contact', 'Bread', 'Cakes');
  await expect(page.locator('.ghost')).toHaveCount(0);
});

test('events of a finger that a script makes drag an item', async ({ page, browserName }) => {
  await page.setViewportSize(PHONE);
  await open(page, browserName, three);
  await expect(grip(page, 'Contact')).toHaveCSS('touch-action', 'none');
  const [from, ...ways] = await above(page);
  const touch = (type, [x, y]) => grip(page, 'Contact').evaluate((grip, [type, clientX, clientY]) => grip.dispatchEvent(
    new PointerEvent(type, { pointerId: 7, pointerType: 'touch', isPrimary: true, button: type === 'pointermove' ? -1 : 0, clientX, clientY, bubbles: true, cancelable: true }),
  ), [type, x, y]);
  await touch('pointerdown', from);
  for (const at of ways) await touch('pointermove', at);
  await expect(page.locator('.ghost')).toHaveText('Contact');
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
  const { items } = await api(page, 'GET', `/menus/${menu.id}`);
  expect(items[0].items[0].names.en).toBe('Contact');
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
  await expect(page.getByText('Nothing in this menu yet')).toBeVisible();
  await check(page, 'menu-empty');
  await page.setViewportSize({ width: 1280, height: 800 });

  await page.getByRole('searchbox').fill(title);
  // The list follows what is typed.
  await expect(page.locator('.menu-add').getByRole('checkbox')).toHaveCount(1);
  await page.getByRole('checkbox', { name: title }).press('Space');
  await expect(page.getByRole('checkbox', { name: title })).toBeChecked();
  await press(page, 'Add what you ticked');
  await looksLike(page, title);
  await press(page, 'Add the front page');
  await looksLike(page, title, 'Front page');
  const address = page.locator('.menu-own');
  await address.getByLabel('Address').fill('javascript:alert(1)');
  await address.getByLabel('Name in the menu').fill('Shop');
  await address.getByRole('button', { name: 'Add it' }).click();
  await expect(page.locator('.toast')).toContainText('That address can’t be used.');
  // What was typed is still there.
  await expect(address.getByLabel('Name in the menu')).toHaveValue('Shop');
  await address.getByLabel('Address').fill('example.com');
  await address.getByRole('button', { name: 'Add it' }).click();
  await looksLike(page, title, 'Front page', 'Shop');
  await expect(address.getByLabel('Address')).toHaveValue('');

  await press(page, 'Edit Shop');
  const dialog = page.getByRole('dialog', { name: 'Edit Shop' });
  await dialog.getByLabel('Name in the menu').fill('Webshop');
  await dialog.getByRole('button', { name: 'Save' }).click();
  await looksLike(page, title, 'Front page', 'Webshop');
  await expect(page.getByRole('dialog')).toHaveCount(0);

  await grip(page, 'Webshop').press('ArrowRight');
  await looksLike(page, title, 'Front page', '-Webshop');
  await check(page, 'menu-filled');
  await page.setViewportSize({ width: 1280, height: 800 });
  await press(page, 'Publish');
  await expect(page.locator('.menu-state .status')).toHaveText('Published');
  await page.goto('/dashboard/menus');
  await expect(page.getByRole('link', { name })).toBeVisible();
  // The three browsers share the site, so what the footer shows in the end is up to the last one. Each hears that it's done.
  const footer = page.locator('.menu-place').filter({ hasText: 'Footer' }).getByRole('combobox');
  await footer.selectOption({ label: name });
  await expect(page.locator('.toast')).toHaveText(/Saved. Visitors see it now./);
  await check(page, 'menus');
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
  await expect(page.locator('.ghost')).toHaveText('Cakes');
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
  await press(page, 'Edit Bread');
  await field.fill('Rolls');
  await change(['Loaves']);
  await expect(page.locator('.tree-item b').first()).toHaveText('Loaves');
  const notice = dialog.locator('.notice');
  await expect(notice).toContainText('Someone else has changed this in the meantime');
  await expect(notice).toContainText('Name in the menu: Loaves');
  await dialog.getByRole('button', { name: 'Save' }).click();
  await expect(page.locator('.toast')).toContainText('Someone has changed this');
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
  await press(page, 'Edit Rolls');
  await field.fill('Buns');
  await change(['Baguettes']);
  await notice.getByRole('button', { name: 'Use theirs' }).click();
  await expect(field).toHaveValue('Baguettes');
  await dialog.getByRole('button', { name: 'Cancel' }).click();

  // What was typed in a window that was closed is forgotten, and can't be saved later over what came after it.
  await press(page, 'Edit Baguettes');
  await field.fill('Forgotten');
  await dialog.getByRole('button', { name: 'Cancel' }).click();
  await change(['Bread']);
  await press(page, 'Edit Bread');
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
  await expect(page.locator('.toast')).toContainText('Someone has changed this');
  expect((await api(page, 'GET', `/menus/${menu.id}`)).name).toBe('Theirs');
  await notice.getByRole('button', { name: 'Keep mine' }).click();
  await dialog.getByRole('button', { name: 'Save' }).click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Mine');

  // What a window was about can be taken away.
  await press(page, 'Edit Contact');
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
    if (width === PHONE.width) await page.locator('.open-menu').click();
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
  // There's room for everything, so nothing in it has to be opened.
  await expect(nav.getByRole('link', { name: 'Rye' })).toBeVisible();
  await expect(nav.getByRole('button')).toHaveCount(1);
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
