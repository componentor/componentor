// The header and the footer of a site, made in the builder and seen around every page. They are on every page of a site, so each
// browser has a site of its own here, and the tests wait for each other.
import { MOD, api, carry, element, go, hear, letGoLate, letters, live, on, publish as makePublic, visitor } from './building.js';
import { templatesPort } from './servers.js';
import { photo, put } from './pictures.js';
import { check, expect, join, notice, PHONE, press, test } from './support.js';

test.use({ baseURL: async ({}, use, info) => use(`http://localhost:${templatesPort(info)}`) });
test.describe.configure({ mode: 'default' });

const TYPE = '_template';

/** Nobody has made any template yet. */
async function begin(page, browserName, info) {
  await join(page, browserName, 'administrator', 'Kari Baker', templatesPort(info));
  for (const { id } of (await api(page, 'GET', `/content/${TYPE}`)).entries) await api(page, 'POST', `/entries/${id}/trash`, {});
  await letters(page);
  await live(page);
}

/** A page of the site that visitors have, with a name that the menu shows. */
async function publish(page, title) {
  const entry = await api(page, 'POST', '/content/page', { title, slug: `about-${crypto.randomUUID()}`, content: { root: [{ type: 'core/paragraph', props: { text: 'We bake at night.' } }] } });
  const { slug } = await api(page, 'POST', `/entries/${entry.id}/publish`, { version: entry.version });
  return `/${slug}`;
}

/** Start on a part from its page, and give what the tests of the builder use. */
async function make(page, part) {
  await page.goto('/dashboard/templates');
  await press(page, `Make your own ${part}`);
  await expect(page.locator('c-builder[data-ready]')).toBeAttached();
  return on(page, page.url().match(/entries\/([^/]+)/)[1]);
}

const start = (page, name) => page.locator('[data-start] .build-section', { hasText: name });
const publishIt = async (page) => {
  await press(page, 'Publish');
  await expect(page.getByRole('status').filter({ hasText: 'Published' }).first()).toBeAttached();
  await expect(page.locator('[data-do="publish"]')).toBeDisabled();
};

test('a header is made, dragged into, published and seen on every page', async ({ page, browserName }, info) => {
  await begin(page, browserName, info);
  const address = await publish(page, 'Our bread');
  await page.goto('/dashboard/templates');
  await check(page, 'templates-none');
  await page.setViewportSize({ width: 1440, height: 900 });
  const { canvas, tile, tree, panel, drag, saved, stored } = await make(page, 'header');
  await start(page, 'With a button').click();
  const part = canvas.locator('header [data-page]');
  await expect(part.locator('.c-logo')).toHaveText('Harbour Workshop');
  await expect(part.locator('.c-menu')).toContainText('Our bread');
  // Only the header can be changed here. What is under it is there to see it at its place.
  await expect(canvas.locator('main [data-block]')).toHaveCount(0);

  await drag(tile('Icon'), part.locator('.c-button'), { x: 0.02 });
  await expect(part.locator('.c-icon')).toBeVisible();
  await saved();
  expect(JSON.stringify(await stored())).toContain('"icon"');
  await page.keyboard.press(`${MOD}+z`);
  await expect(part.locator('.c-icon')).toHaveCount(0);

  await part.locator('.c-menu').click();
  await expect(panel.getByRole('heading', { level: 2 })).toHaveText('Menu');
  await panel.getByLabel('Menu', { exact: true }).selectOption({ label: 'Footer' });
  await expect(part.locator('.c-menu')).toContainText('There’s nothing in this menu');
  await panel.getByLabel('Menu', { exact: true }).selectOption({ label: 'Header' });
  await expect(part.locator('.c-menu')).toContainText('Our bread');
  await check(page, 'header-with-a-menu');
  // On a phone, the tools are at the bottom of the window, and what is still an example is said above them.
  const top = async (one) => (await one.boundingBox()).y;
  await expect(canvas.locator('.tools')).toBeVisible();
  await expect.poll(async () => (await top(canvas.locator('.tools'))) - (await top(page.locator('[data-missing]')))).toBeGreaterThan(44);
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.getByRole('tab', { name: 'Structure' }).click();
  await expect(tree.getByRole('treeitem', { name: 'Logo' })).toHaveCount(1);
  await saved();

  // Nobody sees a draft.
  await expect.poll(async () => (await page.request.get(address)).text()).not.toContain('c-logo');
  // The words on the button came with the design: before everybody reads them, somebody says that they're right.
  await press(page, 'Publish');
  const dialog = page.getByRole('dialog', { name: 'One text is still an example' });
  await expect(dialog).toContainText('Get in touch');
  await dialog.getByRole('button', { name: 'It’s right' }).click();
  await page.getByRole('dialog', { name: 'Everything is yours now' }).getByRole('button', { name: 'Publish', exact: true }).click();
  await expect(page.locator('[data-do="publish"]')).toBeDisabled();
  for (const path of ['/', address, '/nothing-here']) {
    await page.goto(path);
    await expect(page.locator('body > header.part .c-logo')).toHaveText('Harbour Workshop');
    await expect(page.locator('body > header')).toHaveCount(1);
    await expect(page.getByRole('heading', { level: 1 })).toHaveCount(1);
  }
  await page.goto(address);
  await expect(page.locator('header [aria-current="page"]')).toHaveText('Our bread');
  await check(page, 'header-seen');

  // On a phone the menu is behind a button, and Escape brings the focus back to it.
  const open = page.locator('header').getByRole('button', { name: 'Menu' });
  await open.focus();
  await page.keyboard.press('Enter');
  const link = page.locator('header .sheet').locator('[aria-current="page"]');
  await expect(link).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(link).toBeHidden();
  await expect(open).toBeFocused();
});

test('a footer is written as code, and looked at before it is published', async ({ page, browserName }, info) => {
  await begin(page, browserName, info);
  const address = await publish(page, 'Our cakes');
  await page.setViewportSize({ width: 1440, height: 900 });
  const { canvas, code, saved, id } = await make(page, 'footer');
  await start(page, 'One line').click();
  await expect(canvas.locator('footer [data-page] .c-logo')).toBeInViewport();
  await page.getByRole('button', { name: 'Code' }).click();
  await code.fill('<section>\n  <paragraph>Open from 7 to 16</paragraph>\n  <menu menu="header" look="column"/>\n</section>');
  await expect(canvas.locator('footer [data-page]')).toContainText('Open from 7 to 16');
  await expect(canvas.locator('footer [data-page] .c-menu')).toContainText('Our cakes');
  // A menu that isn't there is said at its line, and nothing of it is saved.
  await code.fill('<section>\n  <menu menu="sidebar"/>\n</section>');
  await expect(page.locator('[data-problem]')).toBeVisible();
  // The places and the menus of the site are offered.
  await code.fill('');
  await code.pressSequentially('<menu menu="f');
  await expect(page.getByRole('option', { name: /footer/ })).toBeVisible();
  await page.keyboard.press('Escape');
  await code.fill('<section>\n  <paragraph>Open from 7 to 17</paragraph>\n</section>');
  await expect(page.locator('[data-problem]')).toBeHidden();
  await saved();
  await page.goto(`/dashboard/entries/${id}/preview`);
  await expect(page.locator('body > footer.part')).toContainText('Open from 7 to 17');
  await expect(page.locator('.preview')).toContainText('something from your site as an example');
  await check(page, 'footer-preview');
  await go(page, id);
  await publishIt(page);
  await page.goto(address);
  await expect(page.locator('body > footer.part')).toContainText('Open from 7 to 17');
  // The header is the one that every site has.
  await expect(page.locator('header .name')).toHaveText('Harbour Workshop');
  await check(page, 'footer-seen');

  await page.goto('/dashboard/templates');
  await expect(page.locator('.template', { hasText: 'Footer' })).toContainText('Visitors see this one.');
  await check(page, 'templates');
  await page.getByRole('button', { name: 'More for Footer' }).click();
  await page.getByRole('button', { name: 'Take off the site' }).click();
  // Leaving before the answer could break it off.
  await notice(page).toContainText('It’s off the site');
  await page.goto(address);
  await expect(page.locator('footer.part')).toHaveCount(0);
});

test('a header is made with the keyboard, and on a phone', async ({ page, browserName }, info) => {
  await begin(page, browserName, info);
  await page.setViewportSize(PHONE);
  const { canvas, saved, stored } = await make(page, 'header');
  await check(page, 'header-start', { widths: [PHONE.width] });
  await start(page, 'In the middle').focus();
  await page.keyboard.press('Enter');
  await expect(canvas.locator('header [data-page] .c-logo')).toBeVisible();
  await saved();
  // The arrows move what is chosen, as on any page.
  await canvas.locator('.c-logo').click();
  await page.keyboard.press('Alt+ArrowDown');
  await saved();
  await expect.poll(async () => (await stored())[0].filter(Array.isArray).map(([type]) => type)).toEqual(['menu', 'logo']);
});

/** A template that visitors see, without the builder. */
async function shown(page, part, root, fields = {}) {
  const { id, version } = await api(page, 'POST', `/content/${TYPE}`, { title: 'Ours', fields: { part, ...fields }, content: { root } });
  await api(page, 'POST', `/entries/${id}/publish`, { version });
  return id;
}

test('a text that came with a design gets to nobody without a question', async ({ page, browserName }, info) => {
  await begin(page, browserName, info);
  await page.setViewportSize({ width: 1440, height: 900 });
  const { canvas, saved, id } = await make(page, 'footer');
  await start(page, 'Columns').click();
  await saved();
  await expect(page.locator('[data-missing]')).toHaveText('4 texts are still examples');
  await press(page, 'Publish');
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByRole('listitem').filter({ hasText: 'Your street and town' })).toBeVisible();
  await check(page, 'examples');
  await page.setViewportSize({ width: 1440, height: 900 });
  // One is right as it is, and the focus goes on to the next.
  await dialog.getByRole('listitem').filter({ hasText: 'Your email address' }).getByRole('button', { name: 'It’s right' }).click();
  await expect(dialog.locator('.is-example')).toHaveCount(3);
  await expect(dialog.locator('.is-example').last().getByRole('button').first()).toBeFocused();
  await dialog.getByRole('listitem').filter({ hasText: 'Your street and town' }).getByRole('button', { name: 'Write my own' }).click();
  const street = canvas.locator('footer [contenteditable]');
  await expect(street).toBeFocused();
  await page.keyboard.press(`${MOD}+a`);
  await page.keyboard.type('Harbour Street 1');
  await page.keyboard.press('Escape');
  await expect(page.locator('[data-missing]')).toHaveText('2 texts are still examples');
  await saved();
  // Publishing from a list leads here first, with the question open.
  await page.goto(`/dashboard/entries/${id}/build?publish`);
  await expect(page.getByRole('dialog', { name: '2 texts are still examples' })).toBeVisible();
  await page.getByRole('dialog').getByRole('button', { name: 'Publish anyway' }).click();
  await expect(page.locator('[data-do="publish"]')).toBeDisabled();
  await page.goto('/');
  await expect(page.locator('footer.part')).toContainText('Harbour Street 1');
});

test('a second header says whose place it takes', async ({ page, browserName }, info) => {
  await begin(page, browserName, info);
  await shown(page, 'header', [element('section', null, [element('logo')])]);
  // The page offers to make the first one only, so a second is a copy or comes from here.
  const { id } = await api(page, 'POST', `/content/${TYPE}`, { title: 'Summer', fields: { part: 'header' }, content: { root: [element('section', null, [element('menu')])] } });
  await page.setViewportSize({ width: 1440, height: 900 });
  await go(page, id);
  await press(page, 'Publish');
  const dialog = page.getByRole('dialog', { name: 'It takes the place of “Ours”' });
  await expect(dialog).toContainText('“Ours” isn’t lost');
  await dialog.getByRole('button', { name: 'Publish', exact: true }).click();
  await expect(page.locator('[data-do="publish"]')).toBeDisabled();
  await page.goto('/');
  await expect(page.locator('header.part .c-logo')).toHaveCount(0);
  await expect(page.locator('header.part .c-menu')).toHaveCount(1);
});

const WIDTHS = [1440, 900, PHONE.width];

test('a header that stays covers nothing that a link leads to', async ({ page, browserName }, info) => {
  test.setTimeout(120_000);
  await begin(page, browserName, info);
  await publish(page, 'Our bread');
  const long = Array.from({ length: 40 }, () => element('paragraph', { text: 'We bake at night, and the bread is warm at seven.' }));
  const { id, version, slug } = await api(page, 'POST', '/content/page', { title: 'Long', slug: `long-${crypto.randomUUID()}`, content: { root: [...long, element('heading', { text: 'Opening hours', level: 2 }), ...long] } });
  await api(page, 'POST', `/entries/${id}/publish`, { version });
  for (const name of ['One line', 'With a button', 'In the middle', 'Dark']) {
    await page.setViewportSize({ width: 1440, height: 900 });
    const it = await make(page, 'header');
    await start(page, name).click();
    await it.saved();
    const made = await api(page, 'GET', `/entries/${it.id}`);
    const { entry: { version } } = await api(page, 'POST', `/entries/${it.id}/edits`, { version: made.version, edits: [{ do: 'set_field', field: 'stays', value: true }] });
    await api(page, 'POST', `/entries/${it.id}/publish`, { version });
    for (const width of WIDTHS) {
      await page.setViewportSize({ width, height: 844 });
      await page.goto(`/${slug}`);
      const { bottom, top, room } = await page.evaluate(async () => {
        const target = document.querySelector('h2');
        target.id = 'hours';
        document.documentElement.style.scrollBehavior = 'auto';
        location.hash = 'hours';
        await new Promise((seen) => requestAnimationFrame(() => requestAnimationFrame(seen)));
        const header = document.querySelector('header.part').getBoundingClientRect();
        return { bottom: header.bottom, top: target.getBoundingClientRect().top, room: header.height };
      });
      expect(room, `${name} ${width} is there`).toBeGreaterThan(40);
      expect(bottom, `${name} ${width} stays`).toBeCloseTo(room, 0);
      expect(top, `${name} ${width} covers it`).toBeGreaterThanOrEqual(bottom);
      expect(top - bottom, `${name} ${width} is far from it`).toBeLessThan(90);
    }
    await page.goto('/dashboard/templates');
    await api(page, 'POST', `/entries/${it.id}/trash`, {});
  }
});

test('a footer stands at the bottom of the window, also where it is made', async ({ page, browserName }, info) => {
  await begin(page, browserName, info);
  const address = await publish(page, 'Our bread');
  const id = await shown(page, 'footer', [element('section', null, [element('logo')])]);
  const under = (frame) => frame.evaluate(() => innerHeight - document.querySelector('footer.part').getBoundingClientRect().bottom);
  for (const width of WIDTHS) {
    await page.setViewportSize({ width, height: 1000 });
    await page.goto(address);
    expect(Math.abs(await under(page)), `${width}`).toBeLessThan(1);
  }
  await page.setViewportSize({ width: 1440, height: 1000 });
  await go(page, id);
  const canvas = await (await page.locator('.build-frame').elementHandle()).contentFrame();
  await expect.poll(async () => Math.abs(await under(canvas))).toBeLessThan(1);
});

test('a menu that has no room is behind a button, for fingers, keys and those who listen', async ({ page, browserName }, info) => {
  await begin(page, browserName, info);
  const names = ['Bread and rolls', 'Cakes for parties', 'About the bakery', 'Opening hours', 'Contact'];
  const menu = await api(page, 'POST', '/menus', { name: `Menu ${crypto.randomUUID().slice(0, 8)}`, items: names.map((en) => ({ address: `/${en.toLowerCase().replaceAll(' ', '-')}`, names: { en } })) });
  await api(page, 'POST', `/menus/${menu.id}/publish`, { version: menu.version });
  await shown(page, 'header', [element('section', null, [element('container', null, [element('logo'), element('menu', { menu: menu.id })], { base: { direction: 'row', justify: 'between', align: 'center' } })], { base: { paddingBlockStart: 'space.4', paddingBlockEnd: 'space.4' } })]);
  await page.setViewportSize(PHONE);
  await page.goto('/');
  const nav = page.locator('header.part');
  const open = nav.getByRole('button', { name: 'Menu' });
  await expect(open).toHaveAttribute('popovertarget', /.+/);
  await expect(nav.getByRole('link', { name: 'Contact' })).toBeHidden();
  await open.focus();
  await page.keyboard.press('Enter');
  await expect(nav.getByRole('link', { name: 'Contact' })).toBeVisible();
  await expect(nav.getByRole('button', { name: 'Close' })).toBeFocused();
  await check(page, 'menu-on-a-phone', { widths: [PHONE.width] });
  await page.keyboard.press('Escape');
  await expect(open).toBeFocused();
  // Where there's room it's a line, and never two of them.
  for (const width of [768, 1024, 1280, 1440]) {
    await page.setViewportSize({ width, height: 844 });
    const lines = await nav.evaluate((header) => new Set([...header.querySelectorAll('ul > li > a')].filter((link) => link.checkVisibility()).map((link) => Math.round(link.getBoundingClientRect().top))).size);
    expect(lines, `${width}`).toBeLessThanOrEqual(1);
  }
  await expect(nav.getByRole('link', { name: 'Contact' })).toBeVisible();
});

/** Where the links lead that somebody can see. */
const seen = (menu) => menu.getByRole('link').evaluateAll((links) => links.filter((link) => link.checkVisibility({ visibilityProperty: true })).map((link) => link.getAttribute('href')));

test('on a phone, a menu in a header has all that it has on a wide screen', async ({ page, browserName, browser, baseURL }, info) => {
  await begin(page, browserName, info);
  const bread = await publish(page, 'Our bread');
  const item = (name, address, more = {}) => ({ address, names: { en: name }, ...more });
  const made = await api(page, 'POST', '/menus', { name: `Menu ${crypto.randomUUID().slice(0, 8)}`, items: [
    { heading: true, names: { en: 'Shop' }, icon: 'wheat', opens: 'panel', items: [
      item('Our bread', bread, { about: { en: 'Baked every morning' } }),
      { heading: true, names: { en: 'Cakes' }, items: [item('Tarts', '/tarts')] },
      item('Gift cards', '/gift', { icon: 'gift', new_tab: true }),
    ] },
    item('Bakers', '/bakers', { items: [item('Ann', '/ann')] }),
    item('Cart', '/cart', { icon: 'cart', icon_only: true }),
    item('Members', '/members', { seen_by: 'signed_in' }),
    item('Join', '/join', { seen_by: 'signed_out' }),
  ] });
  await api(page, 'POST', `/menus/${made.id}/publish`, { version: made.version });
  await shown(page, 'header', [element('section', null, [element('container', null, [element('logo'), element('menu', { menu: made.id })], { base: { direction: 'row', justify: 'between', align: 'center' } })])]);
  const shop = [bread, '/tarts', '/gift'];

  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto(bread);
  const menu = page.locator('header.part .c-menu');
  await expect(menu.getByRole('button', { name: 'Menu', exact: true })).toBeHidden();
  expect(await seen(menu)).toEqual(['/bakers', '/cart', '/members']);
  await menu.getByRole('button', { name: 'Shop' }).click();
  await expect(menu.getByText('Baked every morning')).toBeVisible();
  expect(await seen(menu)).toEqual([...shop, '/bakers', '/cart', '/members']);
  // On a line, an icon says enough. Those who listen hear its name.
  await expect(menu.getByRole('link', { name: 'Cart' })).toBeVisible();
  expect((await menu.getByText('Cart', { exact: true }).boundingBox()).width).toBeLessThan(2);

  await page.setViewportSize(PHONE);
  await page.goto(bread);
  const open = menu.getByRole('button', { name: 'Menu', exact: true });
  const isWide = () => page.evaluate(() => document.documentElement.scrollWidth > document.documentElement.clientWidth);
  expect(await isWide()).toBe(false);
  expect(await seen(menu)).toEqual([]);
  await open.focus();
  await page.keyboard.press('Enter');
  await expect(menu.locator('.sheet:popover-open')).toBeVisible();
  // What this page is under is open already, and the rest folds out where it is.
  await expect(menu.locator('[aria-current="page"]')).toHaveText('Our bread');
  await expect(menu.locator('[aria-current="page"]')).toBeVisible();
  await expect(menu.getByText('Baked every morning')).toBeVisible();
  expect(await seen(menu)).toEqual([...shop, '/bakers', '/cart', '/members']);
  const bakers = menu.locator('summary[aria-label="More under Bakers"]');
  await bakers.press('Enter');
  await expect(menu.getByRole('link', { name: 'Ann' })).toBeVisible();
  expect(await seen(menu)).toEqual([...shop, '/bakers', '/ann', '/cart', '/members']);
  expect((await menu.getByText('Cart', { exact: true }).boundingBox()).width).toBeGreaterThan(20);
  await expect(menu.getByRole('link', { name: 'Gift cards' })).toHaveAttribute('target', '_blank');
  for (const one of [...await menu.getByRole('link').all(), ...await menu.locator('summary').all()]) {
    if (await one.isVisible()) expect((await one.boundingBox()).height).toBeGreaterThanOrEqual(44);
  }
  expect(await isWide()).toBe(false);
  await check(page, 'menu-with-everything-on-a-phone', { widths: [PHONE.width, 320] });
  await page.setViewportSize(PHONE);
  await menu.locator('summary').filter({ hasText: 'Shop' }).press('Enter');
  await expect(menu.getByRole('link', { name: 'Tarts' })).toBeHidden();
  await page.keyboard.press('Escape');
  await expect(menu.locator('.sheet:popover-open')).toHaveCount(0);
  await expect(open).toBeFocused();

  // Somebody who isn't signed in gets what is for them, and no trace of the rest.
  const context = await browser.newContext({ baseURL, viewport: PHONE, reducedMotion: 'reduce' });
  const visitor = await context.newPage();
  await visitor.goto('/');
  const theirs = visitor.locator('header.part .c-menu');
  await theirs.getByRole('button', { name: 'Menu', exact: true }).click();
  await expect(theirs.getByRole('link', { name: 'Join' })).toBeVisible();
  expect(await seen(theirs)).toEqual(['/bakers', '/cart', '/join']);
  expect(await visitor.content()).not.toContain('/members');
  await context.close();
});

test('a logo can be a picture, with words for those who listen, and nothing jumps when it comes', async ({ page, browserName }, info) => {
  await begin(page, browserName, info);
  const { id } = await put(page, photo('logo.png', { width: 640, height: 160 }));
  await shown(page, 'header', [element('section', null, [element('logo', { picture: id, label: 'Harbour Workshop, front page' })])]);
  let go;
  const later = new Promise((done) => { go = done; });
  await page.route(/\/files\//, async (route) => {
    await later;
    await route.continue();
  });
  await page.goto('/', { waitUntil: 'commit' });
  const logo = page.getByRole('link', { name: 'Harbour Workshop, front page' });
  await expect(logo).toBeVisible();
  const before = await logo.boundingBox();
  go();
  await expect.poll(() => logo.locator('img').evaluate((img) => img.complete && img.naturalWidth > 0)).toBe(true);
  expect(await logo.boundingBox()).toEqual(before);
  expect(before.width).toBeGreaterThan(120);
  await check(page, 'logo-picture');
});

/** Something to read, with a picture, that visitors have. */
async function post(page, title, fields = {}) {
  const { id: picture } = await put(page, photo(`${title}.png`, { width: 1200, height: 800 }));
  const entry = await api(page, 'POST', '/content/post', { title, slug: `post-${crypto.randomUUID()}`, fields: { main_picture: { picture, description: 'A loaf' }, ...fields }, content: { root: [element('paragraph', { text: `This is ${title}.` })] } });
  const { slug } = await api(page, 'POST', `/entries/${entry.id}/publish`, { version: entry.version });
  return { id: entry.id, address: `/post/${slug}` };
}

/** Start on one of the parts that go around the content or instead of it. */
async function makeMain(page, part, name) {
  await page.goto('/dashboard/templates');
  await page.locator(`[data-key="${part}"]`).getByRole('button', { name, exact: true }).click();
  await expect(page.locator('c-builder[data-ready]')).toBeAttached();
  return on(page, page.url().match(/entries\/([^/]+)/)[1]);
}

test('what is around a post is made with values that fill themselves in', async ({ page, browserName }, info) => {
  await begin(page, browserName, info);
  const { address } = await post(page, 'Rye bread');
  await page.setViewportSize({ width: 1440, height: 900 });
  const { canvas, tile, panel, drag, saved } = await makeMain(page, 'single', 'Make a template');
  await start(page, 'Title, date and picture').click();
  const main = canvas.locator('main');
  await expect(main.locator('h1')).toHaveText('Rye bread');
  await expect(main.locator('figure img').first()).toBeVisible();
  // The post is there to see it at its place, and can't be changed here.
  await expect(main).toContainText('This is Rye bread.');

  // A value is dragged as anything else, with what it is under the pointer.
  await drag(tile('Author'), main.locator('h1'), { y: 0.9, drop: false });
  await expect(page.locator('.build-ghost')).toBeVisible();
  await page.mouse.up();
  await saved();
  const author = main.locator('p', { hasText: 'Kari Baker' });
  await expect(author).toBeVisible();
  await author.click();
  await panel.getByLabel('Before it').fill('By ');
  await expect(author).toHaveText('By Kari Baker');
  await panel.getByLabel('After it').fill('.');
  await expect(main.locator('p', { hasText: 'By Kari Baker.' })).toBeVisible();
  await saved();
  await check(page, 'around-a-post', { widths: [1440] });
  await page.setViewportSize({ width: 1440, height: 900 });

  // Only what fits is offered: a text for a text, and a picture for a picture.
  const offered = (setting) => panel.locator(`[data-setting="${setting}"]`).getByLabel('Fill in by itself', { exact: true }).locator('option:not([hidden])').allTextContents();
  expect(await offered('text')).toEqual(expect.arrayContaining(['Title', 'Author', 'Name of the site']));
  expect(await offered('text')).not.toContain('Main picture');
  await main.locator('figure').first().click();
  await expect.poll(() => offered('picture')).toContain('Main picture');
  expect(await offered('picture')).not.toContain('Author');

  await publishIt(page);
  await page.goto(address);
  await expect(page.locator('main h1')).toHaveText('Rye bread');
  await expect(page.getByRole('heading', { level: 1 })).toHaveCount(1);
  await expect(page.locator('main')).toContainText('By Kari Baker.');
  await expect(page.locator('main')).toContainText('This is Rye bread.');
  await check(page, 'post-in-its-template');
});

test('a value that there is none of gives what is written instead', async ({ page, browserName }, info) => {
  await begin(page, browserName, info);
  const made = async (title, fields) => {
    const { id, version, slug } = await api(page, 'POST', '/content/recipe', { title, slug: `cake-${crypto.randomUUID()}`, fields, content: { root: [] } });
    await api(page, 'POST', `/entries/${id}/publish`, { version });
    return `/recipe/${slug}`;
  };
  const [with_, without] = [await made('Carrot cake', { intro: 'Best on the second day' }), await made('Lemon cake', {})];
  const id = await shown(page, 'single', [element('section', null, [element('heading', { level: 1, text: '' }, null, { from: { text: '{entry.title}' } }), element('paragraph', { text: 'Good on any day' })]), element('content')], { where: [{ does: 'show', what: 'type', of: 'recipe' }] });
  await page.setViewportSize({ width: 1440, height: 900 });
  await go(page, id);
  const { canvas, panel, saved } = on(page, id);
  await canvas.locator('main p', { hasText: 'Good on any day' }).click();
  // With the keyboard only.
  const button = panel.getByRole('button', { name: /^Fill in by itself/ });
  await button.focus();
  await page.keyboard.press('Enter');
  const choice = panel.getByLabel('Fill in by itself', { exact: true }).last();
  await expect(choice).toBeFocused();
  await choice.selectOption({ label: 'Intro' });
  await panel.getByLabel('Before it').fill('Tip: ');
  await saved();
  await press(page, 'Publish changes');
  await expect(page.locator('[data-do="publish"]')).toBeDisabled();
  await page.goto(with_);
  await expect(page.locator('main')).toContainText('Tip: Best on the second day');
  await page.goto(without);
  await expect(page.locator('main')).toContainText('Good on any day');
  await expect(page.locator('main')).not.toContainText('Tip:');
});

test('the front page has a list of what the site has, and a page of its own for nothing', async ({ page, browserName }, info) => {
  await begin(page, browserName, info);
  await page.setViewportSize({ width: 1440, height: 900 });
  await post(page, 'Older bread');
  await post(page, 'Newer bread');
  const { canvas, panel, saved, stored } = await makeMain(page, 'list', 'Make your own list of posts');
  await start(page, 'Under each other').click();
  const titles = canvas.locator('main .c-entries h2');
  await expect(titles.first()).toHaveText('Newer bread');
  await expect(titles.nth(1)).toHaveText('Older bread');
  // The list itself is chosen in the structure, and its settings are followed at once.
  await page.getByRole('tab', { name: 'Structure' }).click();
  await page.getByRole('treeitem', { name: 'Content list' }).click();
  await panel.getByLabel('How many').fill('1');
  await expect(titles).toHaveCount(1);
  await panel.getByLabel('Order').selectOption({ label: 'Oldest first' });
  await expect(titles.first()).not.toHaveText('Newer bread');
  await panel.getByLabel('Order').selectOption({ label: 'Newest first' });
  await expect(titles.first()).toHaveText('Newer bread');
  await saved();
  expect(JSON.stringify(await stored())).toContain('entries');
  await publishIt(page);
  await page.goto('/');
  await expect(page.locator('main h2')).toHaveText('Newer bread');
  await expect(page.getByRole('heading', { level: 1 })).toHaveCount(1);
  await check(page, 'front-page');

  await page.setViewportSize({ width: 1440, height: 900 });
  await makeMain(page, 'not_found', 'Make your own');
  await page.locator('[data-start] .build-section').first().click();
  await on(page).saved();
  await publishIt(page);
  expect((await page.request.get('/nothing-here')).status()).toBe(404);
  await page.goto('/nothing-here');
  await expect(page.getByRole('heading', { level: 1 })).toHaveCount(1);
  await check(page, 'not-found');
});

test('a section with nothing in its list reaches nobody, and whoever builds is told why', async ({ page, browserName }, info) => {
  await begin(page, browserName, info);
  await page.setViewportSize({ width: 1440, height: 900 });
  // The site has no other post than this one.
  const others = async () => (await api(page, 'GET', '/content/post')).entries;
  for (const { id } of await others()) await api(page, 'POST', `/entries/${id}/trash`, {});
  const hidden = 'Visitors don’t see this section now, because the list is empty.';

  let made = await makeMain(page, 'not_found', 'Make your own');
  await start(page, 'With the newest posts').click();
  await expect(made.canvas.locator('main')).toContainText('The newest posts');
  await expect(made.canvas.locator('main .c-entries')).toContainText(hidden);
  await made.saved();
  await publishIt(page);
  await page.goto('/nothing-here');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Nothing here');
  await expect(page.locator('main')).not.toContainText('The newest posts');

  await page.goto('/dashboard');
  const first = await post(page, 'Rye bread');
  await page.goto('/nothing-here');
  await expect(page.locator('main')).toContainText('The newest posts');
  await expect(page.locator('main .c-entries')).toContainText('Rye bread');

  made = await makeMain(page, 'single', 'Make a template');
  await start(page, 'With more posts under it').click();
  await expect(made.canvas.getByRole('heading', { name: 'Read more' })).toBeVisible();
  await expect(made.canvas.locator('main .c-entries')).toContainText(hidden);
  await check(page, 'list-hidden');
  await page.setViewportSize({ width: 1440, height: 900 });
  await made.saved();
  await publishIt(page);
  await page.goto(first.address);
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Rye bread');
  await expect(page.locator('main')).not.toContainText('Read more');
  await expect(page.locator('main .c-entries')).toHaveCount(0);

  // It's a setting as any other.
  const again = async () => {
    await go(page, made.id);
    await page.getByRole('tab', { name: 'Structure' }).click();
    await page.getByRole('treeitem', { name: 'Content list' }).click();
  };
  await again();
  const setting = made.panel.getByLabel('Hide the section when the list is empty');
  await expect(setting).toBeChecked();
  await setting.uncheck();
  await expect(made.canvas.locator('main .c-entries')).toContainText('Visitors don’t see this list now, because it’s empty.');
  await made.saved();
  await press(page, 'Publish changes');
  await expect(page.locator('[data-do="publish"]')).toBeDisabled();
  await page.goto(first.address);
  await expect(page.getByRole('heading', { name: 'Read more' })).toBeVisible();

  // With one more post, there's something to read in both.
  await again();
  await setting.check();
  await expect(made.canvas.locator('main .c-entries')).toContainText(hidden);
  await made.saved();
  await press(page, 'Publish changes');
  await expect(page.locator('[data-do="publish"]')).toBeDisabled();
  await page.goto('/dashboard');
  await post(page, 'Oat bread');
  await page.goto(first.address);
  await expect(page.locator('main .c-entries')).toContainText('Oat bread');
  await expect(page.getByRole('heading', { name: 'Read more' })).toBeVisible();
});

test('a page that is made has no scrollbar to the side, where scrollbars take room', async ({ playwright, browserName, contextOptions, extraHTTPHeaders }, info) => {
  test.skip(browserName === 'firefox', 'Its scrollbars can’t be given a width');
  // A browser without a window hides them.
  const own = await playwright[browserName].launch(browserName === 'chromium' ? { ignoreDefaultArgs: ['--hide-scrollbars'] } : {});
  try {
    const page = await own.newPage({ ...contextOptions, extraHTTPHeaders, baseURL: `http://localhost:${templatesPort(info)}`, viewport: { width: 1721, height: 3000 } });
    await begin(page, browserName, info);
    const id = await shown(page, 'footer', [element('section', null, [element('heading', { level: 2, text: 'Come by' })])]);
    await go(page, id);
    const canvas = await (await page.locator('.build-frame').elementHandle()).contentFrame();
    await canvas.evaluate(() => {
      const bars = new CSSStyleSheet();
      bars.replaceSync('::-webkit-scrollbar { width: 15px; height: 15px; background: #ddd; }');
      document.adoptedStyleSheets = [...document.adoptedStyleSheets, bars];
    });
    const { canvas: seen, tree } = on(page, id);
    // Once what is over the page has been drawn again.
    const sides = () => canvas.evaluate(async () => {
      for (let frame = 0; frame < 4; frame += 1) await new Promise((done) => { requestAnimationFrame(done); });
      const { clientWidth, scrollWidth } = document.documentElement;
      return { upright: innerWidth - clientWidth, over: scrollWidth - clientWidth };
    });
    // It's chosen while the whole page fits, and drawn as wide as that.
    await page.getByRole('tab', { name: 'Structure' }).click();
    await tree.getByRole('treeitem', { name: 'Section' }).first().click();
    await expect.poll(sides).toEqual({ upright: 0, over: 0 });
    await page.setViewportSize({ width: 1721, height: 420 });
    await expect.poll(sides).toEqual({ upright: 15, over: 0 });
    await seen.getByRole('heading', { name: 'Come by' }).hover();
    await expect.poll(sides).toEqual({ upright: 15, over: 0 });
  } finally {
    await own.close();
  }
});

test('where a template is used is said in plain words, with the one that comes first', async ({ page, browserName }, info) => {
  await begin(page, browserName, info);
  const { address, id: bread } = await post(page, 'Bread with seeds');
  const { address: other } = await post(page, 'Bread without');
  const header = (words) => [element('section', null, [element('paragraph', { text: words })])];
  await shown(page, 'header', header('For everyone'));
  const { id } = await api(page, 'POST', `/content/${TYPE}`, { title: 'With seeds', fields: { part: 'header' }, content: { root: header('Only for seeds') } });
  await page.setViewportSize({ width: 1440, height: 900 });
  await go(page, id);
  const { saved } = on(page, id);
  const rules = page.locator('[data-kind="where"]');
  await rules.getByRole('button', { name: 'Add a place' }).click();
  await rules.getByLabel('Where', { exact: true }).selectOption({ label: 'One page or post' });
  const one = rules.getByLabel('Title of the page or post');
  await expect(one).toBeFocused();
  await one.fill('Bread with se');
  await expect(rules.locator('datalist option[value="Bread with seeds"]')).toBeAttached();
  await one.fill('Bread with seeds');
  await saved();
  const group = (await api(page, 'GET', `/entries/${bread}`)).translation_group;
  await expect.poll(async () => (await api(page, 'GET', `/entries/${id}`)).fields.where).toMatchObject([{ does: 'show', what: 'entry', of: group }]);
  await press(page, 'Publish');
  const dialog = page.getByRole('dialog', { name: 'it takes the place of “Ours”' });
  await expect(dialog).toContainText('It stays on the other pages.');
  await dialog.getByRole('button', { name: 'Publish', exact: true }).click();
  await expect(page.locator('[data-do="publish"]')).toBeDisabled();
  await page.goto(address);
  await expect(page.locator('header.part')).toHaveText('Only for seeds');
  await page.goto(other);
  await expect(page.locator('header.part')).toHaveText('For everyone');
  await page.goto('/dashboard/templates');
  await expect(page.locator('[data-key="header"]')).toContainText('they see “With seeds” instead, because it’s made for just that.');
  await check(page, 'templates-where');
  await go(page, id);
  await check(page, 'rules', { widths: [1440, PHONE.width] });
});

test('a template has a name, and says so where it’s missing', async ({ page, browserName }, info) => {
  await begin(page, browserName, info);
  const { id } = await api(page, 'POST', `/content/${TYPE}`, { title: '', fields: { part: 'header' }, content: { root: [element('section', null, [element('paragraph', { text: 'Hi' })])] } });
  await go(page, id);
  const [top, here] = [page.locator('.build-title'), page.locator('.build-page').getByLabel('Name', { exact: true })];
  await expect(here).toHaveAccessibleDescription('Only those who make the site see it.');
  await press(page, 'Publish');
  await expect(page.locator('c-toasts')).toContainText('It needs a name');
  await expect(top).toBeFocused();
  await page.keyboard.type('Plain');
  await expect(here).toHaveValue('Plain');
});

test('a page is built inside its template', async ({ page, browserName }, info) => {
  await begin(page, browserName, info);
  await shown(page, 'single', [element('section', null, [element('heading', { level: 1, text: '' }, null, { from: { text: '{entry.title}' } })]), element('content'), element('section', null, [element('paragraph', { text: 'Come and see us.' })])]);
  const { id } = await api(page, 'POST', '/content/page', { title: 'Our ovens', slug: `ovens-${crypto.randomUUID()}`, content: { root: [element('section', null, [element('paragraph', { text: 'Two of them.' })])] } });
  await page.setViewportSize({ width: 1440, height: 900 });
  await go(page, id);
  const { canvas, tree } = on(page, id);
  await expect(canvas.locator('h1')).toHaveText('Our ovens');
  await expect(canvas.locator('main')).toContainText('Come and see us.');
  // What is around it isn't part of the page.
  await page.getByRole('tab', { name: 'Structure' }).click();
  await expect(tree.getByRole('treeitem')).toHaveCount(2);
  await page.getByLabel('Title', { exact: true }).first().fill('Our new ovens');
  await expect(canvas.locator('h1')).toHaveText('Our new ovens');
});

test('a template is made on a phone with the keyboard', async ({ page, browserName }, info) => {
  await begin(page, browserName, info);
  await post(page, 'Rolls');
  await page.setViewportSize(PHONE);
  const { canvas, saved, stored } = await makeMain(page, 'single', 'Make a template');
  await start(page, 'Title, date and picture').focus();
  await page.keyboard.press('Enter');
  await expect(canvas.locator('main h1')).toHaveText('Rolls');
  await saved();
  await check(page, 'around-a-post-on-a-phone', { widths: [PHONE.width] });
  expect(JSON.stringify(await stored())).toContain('{entry.title}');
});

test('a drag that only the frame hears the end of lands in a template, and never in what is around it', async ({ page, browserName }, info) => {
  await begin(page, browserName, info);
  await post(page, 'Rye bread');
  await page.setViewportSize({ width: 1440, height: 900 });
  const ghost = page.locator('.build-ghost');
  /** The types of what is on the first level, each with those right in it. */
  const types = async (it) => (await it.stored()).map(([type, , ...inside]) => [type, ...inside.map(([one]) => one)]);
  const lands = async (it, ...all) => {
    await expect(ghost).toHaveCount(0);
    await expect.poll(() => types(it)).toEqual(all);
    await letGoLate(page);
    await it.saved();
    expect(await types(it)).toEqual(all);
  };
  const draft = async (part, root) => {
    const { id } = await api(page, 'POST', `/content/${TYPE}`, { title: 'Ours', fields: { part }, content: { root } });
    await go(page, id);
    return on(page, id);
  };

  // Around a post: over the post itself it lands beside that, in a section of its own, because the post isn't part of the template.
  const single = await draft('single', [element('section', null, [element('heading', { level: 1, text: '' }, null, { from: { text: '{entry.title}' } })]), element('content'), element('section', null, [element('paragraph', { text: 'Come and see us.' })])]);
  const words = single.canvas.getByText('This is Rye bread.');
  const before = [['section', 'heading'], ['content'], ['section', 'paragraph']];
  await expect(words).toBeVisible();
  await carry(page, single.tile('Quote'));
  await hear(words, [['pointermove', 0.5, 1], ['pointermove', 0.9, 1]]);
  await expect(single.canvas.locator('.line')).toBeVisible();
  await expect(ghost).toBeVisible();
  await hear(words, [['pointerup', 0.9, 0]]);
  await lands(single, ['section', 'heading'], ['content'], ['section', 'quote'], ['section', 'paragraph']);
  await expect(words).toHaveCount(1);
  // It was one step, and is taken back as one.
  await page.locator('[data-do="undo"]').click();
  await expect.poll(() => types(single)).toEqual(before);
  await single.saved();

  // From the structure, to beside a value that fills itself in.
  await page.getByRole('tab', { name: 'Structure' }).click();
  await carry(page, single.tree.getByRole('treeitem', { name: /Come and see us/ }).last());
  await hear(single.canvas.locator('main h1'), [['pointermove', 0.9, 1], ['pointerup', 0.9, 0]]);
  await lands(single, ['section', 'heading', 'paragraph'], ['content'], ['section']);
  await page.locator('[data-do="undo"]').click();
  await expect.poll(() => types(single)).toEqual(before);
  await single.saved();

  // In a header, what is under it only shows its place: there it lands last in the header.
  const header = await draft('header', [element('section', null, [element('logo'), element('paragraph', { text: 'Open every day' })])]);
  await carry(page, header.tile('Quote'));
  await hear(header.canvas.locator('header').getByText('Open every day'), [['pointermove', 0.5, 1], ['pointerup', 0.9, 0]]);
  await lands(header, ['section', 'logo', 'paragraph', 'quote']);
  await carry(page, header.tile('Button'));
  await hear(header.canvas.locator('main'), [['pointermove', 0.02, 1], ['pointerup', 0.02, 0]]);
  await lands(header, ['section', 'logo', 'paragraph', 'quote'], ['section', 'button']);
  await expect(header.canvas.locator('main [data-block]')).toHaveCount(0);
  await page.locator('[data-do="undo"]').click();
  await expect.poll(() => types(header)).toEqual([['section', 'logo', 'paragraph', 'quote']]);
  await header.saved();
});

test('a header stays at the top on every width, with a background that follows the scrolling', async ({ page, browser, browserName }, info) => {
  const css = `header { position: sticky; top: 0; z-index: 10; background: rgb(255, 255, 255); }
@supports (animation-timeline: scroll()) {
  header { background: rgb(255 255 255 / 0); animation: shown linear both; animation-timeline: scroll(); animation-range: 0 200px; }
  @keyframes shown { to { background: rgb(255, 255, 255); } }
}`;
  await begin(page, browserName, info);
  const text = (words, style) => element('paragraph', { text: words }, undefined, style);
  const section = (...inside) => element('section', { width: 'wide' }, inside);
  const colorOf = (header, name = 'backgroundColor') => header.evaluate((one, name) => getComputedStyle(one)[name], name);
  const lines = Array.from({ length: 12 }, (_, index) => text(`Line ${index}`, { base: { marginBlockEnd: '12rem' } }));
  const long = await api(page, 'POST', '/content/page', { title: 'Our bakery', slug: `long-${crypto.randomUUID()}`, content: { root: [section(...lines)] } });
  const { id } = await api(page, 'POST', '/content/_template', { title: 'Top', fields: { part: 'header' }, content: { root: [element('css', undefined, undefined, { css }), section(text('Our bakery'))] } });
  await makePublic(page, id);
  const address = await makePublic(page, long.id);
  for (const width of [390, 800, 1300]) {
    const { page: site, context } = await visitor(browser, info, { viewport: { width, height: 700 } });
    await site.goto(address);
    const header = site.locator('header');
    const hasTimeline = await site.evaluate(() => CSS.supports('animation-timeline: scroll()'));
    expect(await colorOf(header)).toMatch(hasTimeline ? /, 0\)$/ : /^rgb\(255, 255, 255\)$/);
    await site.evaluate(() => scrollTo({ top: 900, behavior: 'instant' }));
    expect(Math.round((await header.boundingBox()).y)).toBe(0);
    await expect.poll(() => colorOf(header)).toBe('rgb(255, 255, 255)');
    await context.close();
  }
  // Where somebody builds a page, and where they build the header itself.
  await go(page, long.id);
  const { canvas } = on(page, long.id);
  const header = canvas.locator('header');
  await canvas.getByText('Line 9').scrollIntoViewIfNeeded();
  await expect.poll(async () => header.evaluate((one) => Math.round(one.getBoundingClientRect().top))).toBe(0);
  await go(page, id);
  await expect.poll(() => colorOf(canvas.locator('header'), 'position')).toBe('sticky');
  await api(page, 'POST', `/entries/${id}/trash`, {});
});
