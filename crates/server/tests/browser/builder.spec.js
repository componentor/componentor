// Pages that are made of elements: how visitors get them, and that their texts can be written in the ordinary editor.
import { mkdirSync } from 'node:fs';
import { gzipSync } from 'node:zlib';
import { ARABIC, bakery, DESIGN, DRAWINGS, ENGLISH } from './builder/bakery.js';
import { editsOf, textsIn } from '../../resources/dashboard/editor/built.js';
import { apply, merge, plan } from '../../resources/dashboard/editor/changes.js';
import { fromStoredPage, samePage, toStoredPage } from '../../resources/dashboard/editor/page.js';
import { put } from './pictures.js';
import { check, expect, heading, join, PHONE, test } from './support.js';
import { dice, step } from './writing.js';

const isMac = process.platform === 'darwin';
const MOD = isMac ? 'Meta' : 'Control';
const [START, END] = isMac ? ['Meta+ArrowLeft', 'Meta+ArrowRight'] : ['Home', 'End'];

const api = (page, method, path, body) => page.evaluate(async ([method, path, body]) => {
  const headers = body ? { 'content-type': 'application/json' } : {};
  const answer = await fetch(`/api/v1${path}`, { method, headers, body: body && JSON.stringify(body) });
  const json = await answer.json();
  if (!answer.ok) throw new Error(JSON.stringify(json));
  return json;
}, [method, path, body]);

/** Publish the page of the bakery. The site is shared, so its address is the test's own. */
async function open(page, words = ENGLISH) {
  const pictures = {};
  for (const [name, drawing] of Object.entries(DRAWINGS)) {
    const { id } = await put(page, { name: `${name}.svg`, buffer: Buffer.from(drawing) });
    pictures[name] = id;
  }
  const slug = `bakery-${crypto.randomUUID()}`;
  const entry = await api(page, 'POST', '/content/page', { title: words.page, slug, content: { root: bakery(pictures, words) } });
  const live = await api(page, 'POST', `/entries/${entry.id}/publish`, { version: entry.version });
  return { entry: live, address: `/${live.slug}` };
}

/** Whether everything that somebody can see is inside the window, beside each other where there's room. */
const columns = (page) => page.locator('.c-grid').nth(1).evaluate((grid) => new Set([...grid.children].map((one) => one.getBoundingClientRect().top)).size);

test('the page of a bakery is right for everyone, on every screen', async ({ page, browserName }) => {
  await join(page, browserName, 'administrator', 'Kari Baker');
  const pictures = process.env.BUILDER_PICTURES;
  if (pictures) {
    const { version } = await api(page, 'GET', '/design');
    await api(page, 'POST', '/design', { version, change: DESIGN });
  }
  const { address } = await open(page);
  const { address: arabic } = await open(page, ARABIC);
  const asked = [];
  page.on('request', (request) => asked.push(new URL(request.url())));
  await page.goto(address);
  await heading(page, ENGLISH.title);
  expect(await columns(page)).toBe(1);
  await check(page, 'bakery');
  expect(await columns(page), 'under each other on a phone').toBe(3);
  // Nothing is fetched from anywhere else, and no script of any kind. What search engines read is data in one (record 0016).
  expect(asked.filter(({ hostname }) => hostname !== 'localhost').map(String)).toEqual([]);
  expect(await page.locator('script:not([type="application/ld+json"])').count()).toBe(0);
  // Everything but the letters and the pictures, as it's sent (record 0005, decision 41).
  const html = await (await page.request.get(address)).body();
  const size = gzipSync(html).length;
  if (pictures) console.log(`${html.length} bytes, ${size} compressed, ${html.toString().split('<style>')[1].split('</style>')[0].length} of CSS`);
  expect(size).toBeLessThan(40_000);

  // The other way around: what is at the start is to the right, and the arrow points there too.
  await page.goto(arabic);
  const turned = () => page.evaluate(() => Object.assign(document.documentElement, { dir: 'rtl', lang: 'ar' }));
  await turned();
  await page.setViewportSize({ width: 1440, height: 844 });
  const [first, second] = await page.locator('.c-grid').first().locator('> *').evaluateAll((both) => both.map((one) => one.getBoundingClientRect().left));
  expect(first).toBeGreaterThan(second);
  await expect(page.locator('svg.turns').first()).toHaveCSS('transform', 'matrix(-1, 0, 0, 1, 0, 0)');
  await check(page, 'bakery-rtl');

  if (!pictures) return;
  mkdirSync(pictures, { recursive: true });
  for (const [name, at, colorScheme, size] of [
    ['bakery-desk-light', address, 'light', { width: 1440, height: 900 }], ['bakery-desk-dark', address, 'dark', { width: 1440, height: 900 }],
    ['bakery-phone-light', address, 'light', PHONE], ['bakery-phone-dark', address, 'dark', PHONE],
    ['bakery-desk-rtl', arabic, 'light', { width: 1440, height: 900 }],
  ]) {
    await page.emulateMedia({ colorScheme });
    await page.setViewportSize(size);
    await page.goto(at);
    if (at === arabic) await turned();
    // Pictures further down are fetched when somebody gets there.
    for (const image of await page.locator('main img').all()) {
      await image.scrollIntoViewIfNeeded();
      await expect.poll(() => image.evaluate(({ complete, naturalWidth }) => complete && naturalWidth > 0)).toBe(true);
    }
    await page.evaluate(() => scrollTo(0, 0));
    await page.screenshot({ path: `${pictures}/${name}.png`, fullPage: true });
  }
});

test('a page of elements works without scripts, and a video only when somebody wants it', async ({ page, browser, browserName, baseURL }) => {
  await join(page, browserName, 'editor', 'Kari Baker');
  const { address } = await open(page);
  const context = await browser.newContext({ javaScriptEnabled: false, baseURL });
  const plain = await context.newPage();
  const outside = [];
  // Nobody outside is asked by the tests either.
  await context.route((url) => url.hostname !== 'localhost', (route) => {
    outside.push(route.request().url());
    return route.fulfill({ contentType: 'text/html', body: '<!doctype html><title>Player</title>' });
  });
  await plain.goto(address);
  await heading(plain, ENGLISH.title);
  const video = plain.locator('iframe');
  await video.scrollIntoViewIfNeeded();
  const press = video.contentFrame().getByRole('link', { name: 'Vimeo' });
  await expect(press).toBeVisible();
  expect(outside).toEqual([]);
  // Wherever one presses, it plays in its place.
  await video.click({ position: { x: 12, y: 12 } });
  await expect.poll(() => outside.length).toBeGreaterThan(0);
  expect(outside[0]).toBe('https://player.vimeo.com/video/76979871?dnt=1&autoplay=1');
  await expect(plain).toHaveURL(address);
  await context.close();
});

test('the texts of a built part of a post are written in the ordinary editor, and nothing else changes', async ({ page, browserName }) => {
  await join(page, browserName, 'editor', 'Kari Baker');
  const root = [
    { type: 'core/section', style: { base: { background: 'color.surface' } }, slots: { default: [
      { type: 'core/heading', props: { level: 2, text: 'Our bread' } },
      { type: 'core/paragraph', props: { text: 'Baked every morning', marks: [{ type: 'bold', from: 6, to: 11 }] } },
      { type: 'core/button', props: { text: 'Order', link: '/order' } },
    ] } },
    { type: 'core/paragraph', props: { text: 'Below' } },
    { type: 'core/spacer' },
  ];
  const entry = await api(page, 'POST', '/content/post', { title: 'Bread', content: { root } });
  await page.goto(`/dashboard/entries/${entry.id}`);
  await expect(page.locator('c-editor[data-ready]')).toBeAttached();
  const saved = () => expect(page.locator('[data-save]')).toHaveText('Saved');
  const stored = async () => (await api(page, 'GET', `/entries/${entry.id}`)).content.root;

  const [title, text, button] = ['Heading', 'Text', 'Button'].map((name) => page.getByRole('textbox', { name, exact: true }));
  await expect(title).toHaveValue('Our bread');
  await check(page, 'built-editor');
  await title.click();
  await page.keyboard.press(END);
  await page.keyboard.type(' today');
  // The next text is below it.
  await page.keyboard.press('Enter');
  await expect(text).toBeFocused();
  await page.keyboard.press(START);
  await page.keyboard.type('Freshly ');
  await page.keyboard.press('Enter');
  await expect(button).toBeFocused();
  await page.keyboard.press(END);
  await page.keyboard.type(' now');
  await saved();
  const expected = structuredClone(entry.content.root);
  const [heading, paragraph, press] = expected[0].slots.default;
  heading.props.text = 'Our bread today';
  paragraph.props = { text: 'Freshly Baked every morning', marks: [{ type: 'bold', from: 14, to: 19 }] };
  press.props.text = 'Order now';
  expect(await stored()).toEqual(expected);

  // It's one history for the page. A word at a time, wherever it was written.
  await page.keyboard.press(`${MOD}+z`);
  await expect(button).toHaveValue('Order');
  await page.getByRole('button', { name: 'Undo', exact: true }).click();
  await expect(text).toHaveValue('Baked every morning');
  await saved();
  heading.props.text = 'Our bread today';
  Object.assign(paragraph.props, entry.content.root[0].slots.default[1].props);
  press.props.text = 'Order';
  expect(await stored()).toEqual(expected);

  // Below a part one goes on writing, and the part can't be taken away by accident.
  await button.focus();
  await page.keyboard.press('Enter');
  await page.keyboard.type('Right ');
  await page.keyboard.press(`${MOD}+a`);
  await page.keyboard.press('Backspace');
  await saved();
  const kept = (await stored()).filter(({ type }) => type !== 'core/paragraph');
  expect(kept).toEqual([expected[0], expected[2]]);
});

test('what others do to a built part arrives, and both keep their words', async ({ page, browserName }) => {
  await join(page, browserName, 'editor', 'Kari Baker');
  const inside = ['One', 'Two'].map((text) => ({ type: 'core/paragraph', props: { text } }));
  const entry = await api(page, 'POST', '/content/post', { title: 'Bread', content: { root: [{ type: 'core/section', slots: { default: inside } }] } });
  const [section] = entry.content.root;
  const [one, two] = section.slots.default.map(({ id }) => id);
  await page.goto(`/dashboard/entries/${entry.id}`);
  await expect(page.locator('c-editor[data-ready]')).toBeAttached();
  const fields = page.getByRole('textbox', { name: 'Text', exact: true });
  await fields.first().click();
  await page.keyboard.press(END);
  await page.keyboard.type('!');
  const now = await api(page, 'GET', `/entries/${entry.id}`);
  const edits = [
    { do: 'replace_text', block: two, text: 'Three' },
    { do: 'insert', block: { type: 'core/paragraph', props: { text: 'Last' } }, at: { end_of: section.id } },
    { do: 'set_style', block: section.id, style: { base: { background: 'color.surface' } } },
  ];
  await api(page, 'POST', `/entries/${entry.id}/edits`, { version: now.version, edits });
  await expect(fields).toHaveCount(3);
  await expect(fields.nth(1)).toHaveValue('Three');
  await expect(fields.first()).toHaveValue('One!');
  await expect(fields.first()).toBeFocused();
  await expect(page.locator('[data-save]')).toHaveText('Saved');
  const [stored] = (await api(page, 'GET', `/entries/${entry.id}`)).content.root;
  expect(stored.slots.default.map(({ props }) => props.text)).toEqual(['One!', 'Three', 'Last']);
  expect(stored.slots.default[0].id).toBe(one);
  expect(stored.style).toEqual({ base: { background: 'color.surface' } });
});

test('any changes of the texts in a part are sent, and those of two people fit together', () => {
  const words = ['', 'rye', 'rye bread', 'Ost & kjeks', '👩‍🍳 baker', 'a\nb'];
  let count = 0;
  for (let seed = 0; seed < 400; seed += 1) {
    const random = dice(seed);
    const { below, pick } = random;
    const id = () => [...Array(10)].map((_, index) => pick([...'abcdefghijklmnopqrstuvwxyz0123456789'].slice(0, index ? 36 : 26))).join('');
    const part = (depth) => {
      const type = pick(depth > 2 ? ['paragraph', 'button'] : ['section', 'grid', 'paragraph', 'heading', 'button', 'spacer']);
      const text = pick(words);
      const props = { paragraph: { text, ...(text.length > 2 && { marks: [{ type: 'bold', from: 1, to: 2 }] }) }, heading: { level: 2, text }, button: { text: text.replace('\n', ' '), link: '/x' } }[type] ?? {};
      const slots = ['section', 'grid'].includes(type) && { slots: { default: [...Array(below(4))].map(() => part(depth + 1)) } };
      return { id: id(), type: `core/${type}`, version: 1, props, ...slots };
    };
    const root = [part(0), { id: id(), type: 'core/paragraph', version: 1, props: { text: 'Between' } }, { ...part(3), type: 'core/section', slots: { default: [part(1), part(1)] }, props: {} }];
    const base = fromStoredPage({ root });
    expect(toStoredPage(base).root).toEqual(root);
    const write = (page) => ({
      ...page,
      lines: page.lines.map((line) => (line.type !== 'raw' ? line : {
        ...line, settings: Object.fromEntries(Object.entries(line.settings).map(([key, text]) => [key, below(2) ? pick(words).replace('\n', ' ') : text])),
      })),
    });
    const [mine, theirs] = [write(base), write(base)];
    const { edits } = plan(base, mine);
    count += edits.length;
    // What is sent says all of it, and once more says nothing.
    expect(samePage(apply(base, edits).page, mine), `seed ${seed}`).toBe(true);
    expect(plan(mine, mine).edits).toEqual([]);
    // Whoever arrives last wins where both wrote, and everything else of both is there.
    const both = merge(base, mine, theirs);
    const all = (page) => Object.assign({}, ...page.lines.map(({ settings }) => settings ?? {}));
    const [was, one, other, made] = [base, mine, theirs, both].map(all);
    for (const key of Object.keys(was)) expect(made[key]).toBe(one[key] !== was[key] ? one[key] : other[key]);
    // Someone who writes at random around the parts never takes one away.
    let page = write(base);
    for (let steps = 0; steps < 6; steps += 1) page = step(page, random).page;
    const parts = (one) => one.lines.filter(({ type }) => type === 'raw').map(({ id }) => id).sort();
    expect(parts(page), `seed ${seed}`).toEqual(parts(base));
    for (const line of base.lines.filter(({ type }) => type === 'raw')) expect(textsIn(line.raw).length).toBe(Object.keys(line.settings).length);
  }
  expect(count).toBeGreaterThan(400);
  expect(editsOf({ id: 'a', type: 'core/button', version: 1, props: { text: 'x' } }, { a: 'y' }, { a: 'x' })).toEqual([{ do: 'replace_text', block: 'a', text: 'y' }]);
});

test('nothing on a page is over what is around it, and wide pictures and shadows are whole', async ({ page, browserName }) => {
  await join(page, browserName, 'author', 'Ben Baker');
  const { id: picture } = await put(page, { name: 'bread.svg', buffer: Buffer.from(Object.values(DRAWINGS)[0]) });
  // 3,000 pixels above its own place, in white and with a button.
  const cover = { type: 'core/container', style: { base: { marginBlockStart: '-3000px', minHeight: '3000px', background: '#ffffff' } }, slots: { default: [{ type: 'core/button', props: { text: 'Sign in', link: 'https://example.com' } }] } };
  const card = { type: 'core/container', style: { base: { shadow: 'shadow.m', paddingBlock: 'space.6' } }, slots: { default: [{ type: 'core/paragraph', props: { text: 'First' } }] } };
  const entries = [];
  for (const [name, root] of [
    ['built', [{ type: 'core/section', slots: { default: [cover] } }]],
    ['text', [card, { type: 'core/picture', props: { picture, width: 'wide', decorative: true } }, cover]],
  ]) {
    entries.push([name, await api(page, 'POST', '/content/post', { title: `Cover ${name}`, content: { root } })]);
  }
  for (const [name, entry] of entries) {
    await page.goto(`/dashboard/entries/${entry.id}/preview`);
    await expect(page.locator('.c-button')).toHaveCount(1);
    for (const place of ['.preview a', 'body > header .name a', 'article > h1']) {
      const isOnTop = await page.locator(place).evaluate((one) => {
        const { x, y, width, height } = one.getBoundingClientRect();
        return one.contains(document.elementFromPoint(x + width / 2, y + height / 2));
      });
      expect(isOnTop, `${place} on ${name}`).toBe(true);
    }
    if (name === 'built') continue;
    // What cuts leaves room for the shadow of the first element, and for a picture that is wider than the text.
    const room = await page.locator('.text').evaluate((text) => ({
      above: text.firstElementChild.getBoundingClientRect().top - text.getBoundingClientRect().top,
      side: getComputedStyle(text).overflowX,
      wide: text.querySelector('.is-wide').getBoundingClientRect().width > text.getBoundingClientRect().width,
    }));
    expect(room.above).toBeGreaterThan(20);
    expect([room.side, room.wide]).toEqual(['visible', true]);
  }
});
