// Icon sets of the site's own (record 0014): bringing them, choosing one for an item of a menu, and what visitors see. All
// tests share one site, so each brings a set with a name of its own.
import { build, element, go, MOD, on } from './building.js';
import { check, expect, join, notice, PHONE, press, test } from './support.js';

const svg = (inside, name) => ({ name, mimeType: 'image/svg+xml', buffer: Buffer.from(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">${inside}</svg>`) });
const line = (name = 'Bread knife.svg') => svg('<path fill="none" stroke="#000" stroke-width="2" d="M4 20 20 4M12 4h8v8"/>', name);
const filled = (name = 'loaf_round.svg') => svg('<path d="M3 13a9 7 0 0 1 18 0v5H3z"/>', name);
const colors = (name = 'Sun-flower.svg') => svg('<linearGradient id="a"><stop stop-color="#c2410c"/><stop offset="1" stop-color="#eab308"/></linearGradient><circle cx="12" cy="12" r="9" fill="url(#a)"/><circle cx="12" cy="12" r="4" fill="#1e3a8a"/>', name);
const hostile = (name = 'free-icon.svg') => svg('<path d="M1 1h9z"/><script>top.wasRun = true</script>', name);

/** A ZIP file with these files, not packed. */
function zip(name, files) {
  const number = (size, value) => {
    const bytes = Buffer.alloc(size);
    bytes.writeUIntLE(value, 0, size);
    return bytes;
  };
  const [parts, list] = [[], []];
  let begins = 0;
  for (const file of files) {
    const path = Buffer.from(`icons/${file.name}`);
    const about = Buffer.concat([Buffer.from([20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]), number(4, file.buffer.length), number(4, file.buffer.length), number(2, path.length), number(2, 0)]);
    const part = Buffer.concat([Buffer.from('PK\x03\x04', 'latin1'), about, path, file.buffer]);
    list.push(Buffer.concat([Buffer.from('PK\x01\x02\x14\x00', 'latin1'), about, Buffer.alloc(10), number(4, begins), path]));
    parts.push(part);
    begins += part.length;
  }
  const all = Buffer.concat(list);
  const end = Buffer.concat([Buffer.from('PK\x05\x06\0\0\0\0', 'latin1'), number(2, files.length), number(2, files.length), number(4, all.length), number(4, begins), number(2, 0)]);
  return { name, mimeType: 'application/zip', buffer: Buffer.concat([...parts, all, end]) };
}

const api = (page, method, path, body) => page.evaluate(async ([method, path, body]) => {
  const headers = body ? { 'content-type': 'application/json' } : {};
  const answer = await fetch(`/api/v1${path}`, { method, headers, body: body && JSON.stringify(body) });
  return answer.json();
}, [method, path, body]);
const unique = () => `Bakery ${crypto.randomUUID().slice(0, 8)}`;

/** Drag these files over the page, and let go of them there. */
async function drop(page, files) {
  const sent = files.map(({ name, mimeType, buffer }) => ({ name, mimeType, base64: buffer.toString('base64') }));
  const dataTransfer = await page.evaluateHandle((files) => {
    const dataTransfer = new DataTransfer();
    for (const { name, mimeType, base64 } of files) dataTransfer.items.add(new File([Uint8Array.from(atob(base64), (letter) => letter.charCodeAt(0))], name, { type: mimeType }));
    return dataTransfer;
  }, sent);
  for (const type of ['dragenter', 'dragover']) await page.dispatchEvent('body', type, { dataTransfer, clientX: 300, clientY: 300 });
  await expect(page.locator('[data-drop-window]:visible')).toBeVisible();
  await page.dispatchEvent('body', 'drop', { dataTransfer, clientX: 300, clientY: 300 });
}

/** The window where the icon of the first item is chosen. */
async function choose(page) {
  await page.locator('.tree-open').first().click();
  const dialog = page.getByRole('dialog', { name: /^Edit/ });
  await dialog.getByRole('link', { name: /^Change.*Icon/ }).click();
  return { dialog, picker: page.getByRole('dialog', { name: 'Choose an icon' }) };
}

test('a ZIP file becomes a set, which is renamed and deleted', async ({ page, browserName }) => {
  await join(page, browserName, 'editor', 'Ida Icon');
  await page.goto('/dashboard/media');
  await page.getByRole('link', { name: 'Icons', exact: true }).click();
  const name = unique();
  await page.locator('[data-bring] [type=file]').setInputFiles(zip(`${name}.zip`, [line(), filled(), colors(), hostile()]));
  await expect(page.getByRole('heading', { level: 1 })).toHaveText(name);
  await notice(page).toContainText(`3 new icons are in “${name}”.`);
  await notice(page).toContainText('isn’t safe: free-icon.svg.');
  // It went well, so it doesn't look like something that went wrong.
  await expect(page.locator('.notice-danger')).toHaveCount(0);
  await expect(page.locator('.notice-but svg')).toBeVisible();
  const icons = page.locator('.icons-all li');
  await expect(icons.locator('span')).toHaveText(['Bread knife', 'loaf round', 'Sun flower']);
  await check(page, 'icon-set', { widths: [1440, PHONE.width, 320] });
  // Dropped on the page, into this set.
  await drop(page, [filled('Rye.svg')]);
  await expect(icons).toHaveCount(4);
  await page.getByRole('searchbox', { name: 'Search in this set' }).fill('sun');
  await page.keyboard.press('Enter');
  await expect(icons).toHaveCount(1);
  await page.getByLabel('Name of the set').fill(`${name} 2`);
  await press(page, 'Save');
  await notice(page).toContainText(`The set is now called “${name} 2”.`);
  await page.getByRole('link', { name: 'Icons', exact: true }).last().click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Icons');
  await check(page, 'icon-sets', { widths: [1440, PHONE.width, 320] });
  await page.getByRole('link', { name: `${name} 2` }).click();
  await page.getByRole('link', { name: 'Delete the set' }).click();
  await expect(page.locator('main')).toContainText('The set and its 4 icons are deleted for good.');
  await press(page, 'Delete for good');
  await notice(page).toContainText('is deleted.');
  await expect(page.getByRole('link', { name: `${name} 2` })).toHaveCount(0);
});

test('what somebody looks at while choosing an icon stays there when others bring theirs', async ({ page, context, browserName }) => {
  await join(page, browserName, 'editor', 'Ida Icon');
  await page.setViewportSize({ width: 1280, height: 800 });
  const menu = await api(page, 'POST', '/menus', { name: `Menu ${crypto.randomUUID().slice(0, 8)}`, items: [{ address: '/bread', names: { en: 'Bread' } }] });
  await page.goto(`/dashboard/menus/${menu.id}`);
  const { picker } = await choose(page);
  // Enough above it to go through, whatever else the site has.
  const [name, first] = [unique(), `A ${unique()}`];
  await drop(page, [zip(`${name}.zip`, [line(), filled(), colors()])]);
  const set = picker.getByRole('region', { name });
  await expect(set.getByRole('button')).toHaveCount(3);
  await expect(set).toBeInViewport({ ratio: 0.9 });
  // The other tests bring icons too, and then the list is made anew. So the set is found in the same step as it's measured.
  const [found, own] = [picker.locator('[data-found]'), `[aria-label="${name}"]`];
  await found.evaluate((list, own) => { list.scrollTop += list.querySelector(own).getBoundingClientRect().top - list.getBoundingClientRect().top; }, own);
  const top = () => found.evaluate((list, own) => Math.round(list.querySelector(own).getBoundingClientRect().top), own);
  const before = await top();
  const other = await context.newPage();
  await other.goto('/dashboard/icons');
  await other.locator('[data-bring] [type=file]').setInputFiles(zip(`${first}.zip`, [line(), filled(), colors()]));
  await expect(other.getByRole('heading', { level: 1 })).toHaveText(first);
  await expect(picker.getByRole('region', { name: first })).toBeAttached();
  // WebKit scrolls by whole points only.
  expect(Math.abs(await top() - before)).toBeLessThanOrEqual(1);
  await expect(set).toBeInViewport({ ratio: 0.9 });
});

test('files that are chosen before the page is ready go too', async ({ page, browserName }) => {
  await join(page, browserName, 'editor', 'Eva Early');
  let letGo;
  const isChosen = new Promise((done) => { letGo = done; });
  await page.route(/\/dashboard\/icons\.js/, async (route) => {
    await isChosen;
    await route.continue();
  });
  await page.goto('/dashboard/icons', { waitUntil: 'commit' });
  const name = unique();
  await page.locator('[data-bring] [type=file]').setInputFiles(zip(`${name}.zip`, [line(), filled()]));
  letGo();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText(name);
  // Back with the button of the browser, those that were sent from a page aren't sent once more.
  await page.goto('/dashboard/icons');
  await page.locator('[data-bring] [type=file]').setInputFiles(zip(`${name}.zip`, [line(), filled()]));
  await expect(page.getByRole('heading', { level: 1 })).toHaveText(name);
  await page.goBack();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Icons');
  await expect(page.locator('[data-reading]')).toHaveText('');
  expect(await page.locator('[data-bring] [type=file]').evaluate((field) => field.files.length)).toBe(0);
});

for (const [how, size] of [['wide screen', { width: 1280, height: 800 }], ['phone', PHONE]]) {
  test.describe(() => {
    // The page opens like this. Firefox has waited for ever for a page that got another size right after it opened.
    test.use({ viewport: size });

    test(`icons are brought where one is chosen, and shown to visitors, on a ${how}`, async ({ page, browserName }) => {
      await join(page, browserName, 'editor', 'Ida Icon');
      const items = [{ address: '/bread', names: { en: 'Bread' } }, { address: '/cart', names: { en: 'Cart' }, icon: 'cart' }];
      const menu = await api(page, 'POST', '/menus', { name: `Menu ${crypto.randomUUID().slice(0, 8)}`, items });
      await page.goto(`/dashboard/menus/${menu.id}`);
      const { dialog, picker } = await choose(page);
      const name = unique();
      const files = [zip(`${name}.zip`, [line(), filled(), colors()])];
      if (size === PHONE) await picker.locator('[data-if-icon] [type=file]').setInputFiles(files);
      else await drop(page, files);
      const said = picker.locator('[data-icons-said]');
      await expect(said).toHaveText(`3 new icons are in “${name}”.`);
      await expect(said.locator('.error')).toHaveCount(0);
      const set = picker.getByRole('region', { name });
      await expect(set.getByRole('button')).toHaveCount(3);
      await expect(set).toBeInViewport();
      // Theirs are before the built-in ones.
      await expect(picker.getByRole('region').last()).toHaveAccessibleName('Built-in');
      await check(page, 'menu-icons-own', { widths: [size.width] });
      await picker.getByRole('searchbox').fill('sun flo');
      await expect(set.getByRole('button')).toHaveCount(1);
      await set.getByRole('button', { name: 'Sun flower' }).click();
      await expect(picker).toBeHidden();
      await expect(dialog.locator('[data-chosen]').filter({ hasText: 'Icon' }).locator('bdi')).toHaveText('Sun flower');
      await dialog.getByRole('button', { name: 'Save' }).click();
      await expect(dialog).toBeHidden();
      await expect(page.locator('.tree-open').first().locator('circle')).toHaveCount(2);

      await page.goto(`/dashboard/menus/${menu.id}/preview`);
      if (size === PHONE) await page.locator('.open-menu').click();
      const link = page.getByRole('navigation', { name: 'Main menu' }).getByRole('link', { name: 'Bread' });
      await expect(link.locator('svg')).toBeVisible();
      // It has the colors that it came with, because its gradient has one name everywhere it's asked for.
      expect(await link.locator('svg').evaluate((icon) => {
        const [painted] = icon.querySelectorAll('circle');
        const id = getComputedStyle(painted).fill.match(/#([\w-]+)/)[1];
        return document.querySelectorAll(`[id="${id}"]`).length;
      })).toBe(1);
      const box = await link.locator('svg').boundingBox();
      expect(box.width).toBeGreaterThan(12);
      expect(Math.abs(box.width - box.height)).toBeLessThan(1);
      expect(await page.evaluate(() => window.wasRun)).toBeUndefined();

      // Without the icon, the item is its name.
      await page.goto('/dashboard/icons');
      const { sets } = await api(page, 'GET', '/icon-sets');
      const { id } = sets.find((one) => one.name === name);
      await page.goto(`/dashboard/icons/${id}/delete`);
      await expect(page.locator('.used')).toContainText(menu.name);
      await press(page, 'Delete for good');
      // Leaving before the answer could break it off.
      await expect(page).toHaveURL(/\/dashboard\/icons(\?|$)/);
      await page.goto(`/dashboard/menus/${menu.id}`);
      await expect(page.locator('.tree-open').first().locator('circle')).toHaveCount(0);
      await page.goto(`/dashboard/menus/${menu.id}/preview`);
      if (size === PHONE) await page.locator('.open-menu').click();
      await expect(link).toHaveText('Bread');
      await expect(link.locator('svg')).toHaveCount(0);
    });
  });
}

test('one color follows the text around it, in light and dark', async ({ page, browserName }) => {
  await join(page, browserName, 'editor', 'Ida Icon');
  const name = unique();
  await page.goto('/dashboard/icons');
  await page.locator('[data-bring] [type=file]').setInputFiles(zip(`${name}.zip`, [line(), filled()]));
  await expect(page.getByRole('heading', { level: 1 })).toHaveText(name);
  for (const colorScheme of ['light', 'dark']) {
    await page.emulateMedia({ colorScheme });
    const same = await page.locator('.icons-all li').evaluateAll((rows) => rows.map((row) => {
      const [text, path] = [getComputedStyle(row).color, getComputedStyle(row.querySelector('path'))];
      return [path.fill, path.stroke].map((color) => (color === 'none' ? 'none' : color === text));
    }));
    expect(same).toEqual([['none', true], [true, 'none']]);
  }
});

test('icons are brought without scripts', async ({ page, browserName, browser, baseURL }) => {
  await join(page, browserName, 'editor', 'Ida Icon');
  const context = await browser.newContext({ baseURL, javaScriptEnabled: false, storageState: await page.context().storageState() });
  const plain = await context.newPage();
  await plain.goto('/dashboard/icons');
  const name = unique();
  await plain.getByLabel('SVG files or a ZIP file').first().setInputFiles(zip(`${name}.zip`, [line(), hostile()]));
  await plain.locator('.icons-bring button').click();
  await expect(plain.getByRole('heading', { level: 1 })).toHaveText(name);
  await expect(plain.locator('.icons-all li')).toHaveCount(1);
  await context.close();
});

test('the website builder has the same built-in icons, with a search', async ({ page, browserName }) => {
  const built = await build(page, browserName, { root: [element('button', { text: 'Order', link: '/order', icon: 'basket' })] });
  await built.canvas.locator('a', { hasText: 'Order' }).click();
  // Pressed once more, the words are written in. The settings are beside it all the time.
  const field = built.panel.getByLabel('Icon', { exact: true });
  await expect(field).toHaveText('Basket');
  await field.click();
  const search = page.getByRole('searchbox', { name: 'Search for an icon' });
  await search.fill('trolley');
  const choices = page.locator('.build-icon-grid button:visible');
  await expect(choices).toHaveCount(1);
  await expect(field).toHaveText('Basket');
  await page.locator('.build-icon-grid').getByRole('button', { name: 'Cart' }).click();
  await expect(field).toHaveText('Cart');
  await built.saved();
  const { content } = await api(page, 'GET', `/entries/${built.id}`);
  expect(content.root[0].props.icon).toBe('cart');
});

for (const [how, size] of [['wide screen', { width: 1440, height: 900 }], ['phone', PHONE]]) {
  test.describe(() => {
    test.use({ viewport: size });

    test(`icons are brought and chosen in the website builder, on a ${how}`, async ({ page, browserName }) => {
      const isPhone = size === PHONE;
      const root = [element('button', { text: 'Order', link: '/order' }), element('icon', { icon: 'wheat', description: 'Baked today' })];
      const built = await build(page, browserName, { root });
      const order = built.canvas.locator('a', { hasText: 'Order' });
      const openPanel = () => isPhone && page.locator('[data-sheet-for="panel"]').click();
      await order.click();
      await openPanel();
      const field = built.panel.getByLabel('Icon', { exact: true });
      await expect(field).toHaveText('None');
      await field.click();
      const window = page.locator('.build-icons:popover-open');
      const name = unique();
      const files = [zip(`${name}.zip`, [line(), filled(), colors(), hostile()])];
      if (isPhone) await window.locator('[type=file]').setInputFiles(files);
      else {
        // In one go, because the pointer of the test isn't dragging anything, and a pointer that moves ends it.
        const ghost = await window.evaluate((place, [{ name: called, bytes }]) => {
          const dataTransfer = new DataTransfer();
          dataTransfer.items.add(new File([Uint8Array.from(atob(bytes), (letter) => letter.charCodeAt(0))], called));
          const { left, top } = place.getBoundingClientRect();
          const event = (type) => new DragEvent(type, { bubbles: true, cancelable: true, dataTransfer, clientX: left + 40, clientY: top + 40 });
          place.dispatchEvent(event('dragover'));
          const drawn = document.querySelector('.ghost-files');
          const seen = { isAbove: place.contains(drawn), isSeen: Boolean(drawn?.checkVisibility()) };
          place.dispatchEvent(event('drop'));
          return seen;
        }, files.map(({ name: called, buffer }) => ({ name: called, bytes: buffer.toString('base64') })));
        // What is dragged is seen, also over this window.
        expect(ghost).toEqual({ isAbove: true, isSeen: true });
        await expect(page.locator('.ghost')).toHaveCount(0);
      }
      const said = window.locator('[data-icons-said]');
      await expect(said).toContainText(`3 new icons are in “${name}”.`);
      await expect(said).toContainText('isn’t safe: free-icon.svg.');
      await expect(said.locator('.error')).toHaveCount(0);
      const set = window.getByRole('region', { name });
      await expect(set.getByRole('button')).toHaveCount(3);
      await expect(window.getByRole('region').last()).toHaveAccessibleName('Built-in');
      await check(page, 'build-icons-own', { widths: [size.width] });
      await window.getByRole('searchbox').fill('sun flo');
      await expect(set.getByRole('button')).toHaveCount(1);
      await expect(window.getByRole('region', { name: 'Built-in' })).toBeHidden();
      await window.getByRole('searchbox').fill('nothing like this');
      await expect(window).toContainText('Nothing found.');
      await window.getByRole('searchbox').fill('sun flo');
      await set.getByRole('button', { name: 'Sun flower' }).click();
      await expect(window).toBeHidden();
      await expect(field).toHaveText('Sun flower');
      await expect(field.locator('circle')).toHaveCount(2);
      // It's there in the frame before anything is saved, in its own colors.
      await expect(order.locator('circle')).toHaveCount(2);
      await built.saved();

      // Undo and redo know it too.
      if (!isPhone) {
        await page.keyboard.press('Escape');
        await page.getByRole('button', { name: 'Undo', exact: true }).click();
        await expect(order.locator('svg')).toHaveCount(0);
        await page.getByRole('button', { name: 'Redo', exact: true }).click();
        await expect(order.locator('circle')).toHaveCount(2);
        await built.saved();
        // The code names it by its id, and says what it's called.
        await page.keyboard.press(`${MOD}+e`);
        await expect(built.code).toHaveValue(/icon="[0-9a-f-]{36}"/);
      }

      // Opened again, it's known. When it's deleted, the words are left.
      await page.reload();
      await expect(page.locator('c-builder[data-ready]')).toBeAttached();
      await expect(order.locator('circle')).toHaveCount(2);
      const { sets } = await api(page, 'GET', '/icon-sets');
      const { id } = sets.find((one) => one.name === name);
      await page.goto(`/dashboard/icons/${id}/delete`);
      await expect(page.locator('.used')).toContainText('Our bakery');
      await press(page, 'Delete for good');
      // Leaving before the answer could break it off.
      await expect(page).toHaveURL(/\/dashboard\/icons(\?|$)/);
      await page.goto(`/dashboard/entries/${built.id}/build`);
      await expect(page.locator('c-builder[data-ready]')).toBeAttached();
      await expect(order).toHaveText('Order');
      await expect(order.locator('svg')).toHaveCount(0);
      await order.click();
      await openPanel();
      await expect(field).toHaveText('The icon is deleted');
    });
  });
}

test('an icon that is deleted while somebody builds with it leaves the words', async ({ page, browserName }) => {
  await join(page, browserName, 'administrator', 'Kari Baker');
  await page.goto('/dashboard/icons');
  const name = unique();
  const made = await api(page, 'POST', '/icon-sets', { name, icons: [{ name: 'bell', svg: line().buffer.toString() }] });
  const icon = made.new[0].id;
  const root = [element('icon', { icon, description: 'Baked today' }), element('icon', { icon }), element('button', { text: 'Order', link: '/order', icon })];
  const { id } = await api(page, 'POST', '/content/page', { title: 'Our bakery', slug: `built-${crypto.randomUUID()}`, content: { root } });
  await go(page, id);
  const built = on(page, id);
  const drawn = built.canvas.locator('.c-icon svg');
  await expect(drawn).toHaveCount(2);
  await page.evaluate((id) => fetch(`/api/v1/icon-sets/${id}?also_used=true`, { method: 'DELETE', headers: { 'content-type': 'application/json' }, body: '{}' }), made.set.id);
  // Nothing stops the work, and the page follows with the next thing that is saved.
  await built.canvas.locator('a', { hasText: 'Order' }).click();
  await built.panel.getByLabel('Text', { exact: true }).fill('Order now');
  await built.saved();
  await expect(drawn).toHaveCount(0);
  await expect(built.canvas.locator('.c-icon').first()).toHaveText('Baked today');
  // One that says nothing can still be found and chosen, to give it another icon.
  const empty = built.canvas.locator('.c-icon').nth(1);
  const box = await empty.boundingBox();
  expect(Math.min(box.width, box.height)).toBeGreaterThan(20);
});
