// Pages are made in the builder, and nowhere else. So everything that is known about a page is there too, and so are the pages
// that were written before there was a builder.
import { MOD, api, build, element, go, isMac, letters, live, on } from './building.js';
import { photo, put } from './pictures.js';
import { check, expect, heading, join, notice, PHONE, test } from './support.js';
import { connect } from './tool.js';

const text = (words, marks) => element('paragraph', { text: words, ...(marks && { marks }) });
const point = (words, ...inside) => element('list-item', { text: words }, inside.length ? inside : undefined);
const points = (...inside) => element('list', { ordered: false }, inside);
const steps = (...inside) => element('list', { ordered: true }, inside);
const section = (...inside) => element('section', { width: 'wide' }, inside);

const [START, END] = isMac ? ['Meta+ArrowLeft', 'Meta+ArrowRight'] : ['Home', 'End'];
const about = (page) => page.locator('[data-page-settings]');
const more = async (page, name) => {
  await page.getByRole('button', { name: 'More about the page' }).click();
  await page.getByRole('menuitem', { name, exact: true }).click();
};
const entryOf = (page, id) => api(page, 'GET', `/entries/${id}`);
const html = (page, address) => page.evaluate(async (address) => (await fetch(address)).text(), address);
/** What is on a page itself. Its menu follows the other pages of the site. */
const mainOf = async (page, address) => (await html(page, address)).split('<main')[1].split('</main>')[0];
const title = (page) => page.locator('.build-title');

/** A page as the writing editor of the first versions made it. */
const written = (picture) => [
  text('We bake every morning, and rest on Sundays.', [{ type: 'link', from: 3, to: 7, href: '/bread' }, { type: 'bold', from: 8, to: 21 }]),
  element('heading', { level: 2, text: 'What we need' }),
  points(point('Rye flour'), point('Water', points(point('Cold in summer', steps(point('From the well'), point('Never from the tap', points(point('It tastes of iron'))))), point('Warm in winter')))),
  element('picture', { picture, description: 'A loaf', caption: 'Baked today', width: 'wide' }),
  element('heading', { level: 3, text: 'Then' }),
  steps(point('Mix'), point('Wait'), point('Bake')),
  element('quote', undefined, [text('The best bread in town.'), points(point('Says Bo'), point('And Ann'))]),
  text('Line one\nline two'),
];

test('a page from before the builder is the same in it, and opening it changes nothing', async ({ page, browserName }) => {
  await join(page, browserName, 'editor', 'Kari Baker');
  const [inside, top] = [await put(page, photo('loaf.png')), await put(page, photo('shop.png'))];
  const made = await api(page, 'POST', '/content/page', { title: 'Our bread', slug: `old-${crypto.randomUUID()}`, content: { root: written(inside.id) }, fields: { main_picture: { picture: top.id, description: 'The shop' } } });
  await api(page, 'POST', `/entries/${made.id}/publish`, { version: made.version });
  const before = await entryOf(page, made.id);
  const seen = await mainOf(page, `/${before.slug}`);
  expect(seen.match(/<img/g)).toHaveLength(2);
  await go(page, made.id);
  const it = on(page, made.id);
  await expect(it.canvas.locator('blockquote li')).toHaveText(['Says Bo', 'And Ann']);
  await expect(it.canvas.locator('ul ul ol ul li')).toHaveText('It tastes of iron');
  await expect(it.canvas.locator('figcaption')).toHaveText('Baked today');
  // What is on the page here is what visitors get, with the same words in the same elements.
  const words = await page.evaluate((seen) => [...new DOMParser().parseFromString(`<main${seen}`, 'text/html').querySelectorAll('.text :is(p, h2, h3, li, figcaption)')].map((one) => `${one.tagName} ${one.textContent}`), seen);
  expect(words.length).toBe(18);
  expect(await it.canvas.locator('.text :is(p, h2, h3, li, figcaption)').evaluateAll((all) => all.map((one) => `${one.tagName} ${one.textContent}`))).toEqual(words);
  // Looking around, also in the settings of the page, is no change.
  await it.canvas.locator('h2').click();
  await page.keyboard.press('Escape');
  await expect(page.getByLabel('Show it at the top of the page too')).toBeChecked();
  await it.canvas.getByText('Never from the tap').dblclick();
  await page.keyboard.press('Escape');
  await page.keyboard.press('Escape');
  await page.reload();
  await expect(page.locator('c-builder[data-ready]')).toBeAttached();
  const after = await entryOf(page, made.id);
  expect(after).toEqual(before);
  expect(await mainOf(page, `/${before.slug}`)).toBe(seen);
  // And then a word in the deepest list is changed, and nothing else.
  await it.canvas.getByText('It tastes of iron').dblclick();
  await page.keyboard.press(END);
  await page.keyboard.type(' there');
  // It can say that it's saved between two letters.
  await expect.poll(async () => JSON.stringify((await entryOf(page, made.id)).content), { timeout: 15_000 }).toContain('It tastes of iron there');
  await it.saved();
  const now = await entryOf(page, made.id);
  expect(JSON.stringify(now.content).replace('It tastes of iron there', 'It tastes of iron')).toBe(JSON.stringify(before.content));
  expect(now.fields).toEqual(before.fields);
});

test('everything that leads to a page leads to the builder, and posts are written', async ({ page, browserName }) => {
  await join(page, browserName, 'editor', 'Kari Baker');
  await letters(page);
  await live(page);
  await page.goto('/dashboard/content/page');
  await page.getByRole('button', { name: 'New page' }).click();
  await expect(page).toHaveURL(/\/dashboard\/entries\/[^/]+\/build/);
  const id = page.url().split('/').at(-2);
  await expect(page.locator('c-builder[data-ready]')).toBeAttached();
  await title(page).fill(`Old mill ${id}`);
  await on(page, id).saved();
  await page.goto(`/dashboard/content/page?search=${id}`);
  await page.getByRole('link', { name: `Old mill ${id}` }).first().click();
  await expect(page).toHaveURL(new RegExp(`/dashboard/entries/${id}/build$`));
  await expect(page.locator('c-builder[data-ready]')).toBeAttached();
  // The old address keeps what comes after it.
  await page.goto(`/dashboard/entries/${id}?from=mail#top`);
  await expect(page).toHaveURL(new RegExp(`/dashboard/entries/${id}/build\\?from=mail#top$`));
  await expect(page.locator('c-builder[data-ready]')).toBeAttached();
  await expect(page.getByText('text editor')).toHaveCount(0);
  await page.goto('/dashboard/content/post');
  await page.getByRole('button', { name: 'New post' }).click();
  await expect(page.locator('c-editor[data-ready]')).toBeAttached();
  await expect(page).toHaveURL(/\/dashboard\/entries\/[^/]+$/);
  const post = page.url().split('/').at(-1);
  await expect(page.getByRole('link', { name: 'Build the page' })).toHaveCount(0);
  await page.goto(`/dashboard/entries/${post}/build`);
  await expect(page).toHaveURL(new RegExp(`/dashboard/entries/${post}$`));
});

test('address, place, picture for sharing, publishing, taking back and the trash are all in the builder', async ({ page, browserName }) => {
  const it = await build(page, browserName, { role: 'editor', title: 'Our bakery', root: [section(text('Every day from 8'))] });
  const mine = crypto.randomUUID().slice(0, 8);
  const taken = await api(page, 'POST', '/content/page', { title: `About ${mine}`, slug: `about-${mine}` });
  await api(page, 'POST', `/entries/${taken.id}/publish`, { version: taken.version });
  await put(page, photo(`shop-${mine}.png`));
  await page.reload();
  await expect(page.locator('c-builder[data-ready]')).toBeAttached();
  const address = about(page).getByRole('textbox', { name: 'Address' });
  await address.fill(`  About ${mine}!`);
  await address.press('Tab');
  await expect(address).toHaveValue(`about-${mine}`);
  await expect(page.getByText(`This one is free: about-${mine}-2`)).toBeVisible();
  await expect(address).toHaveAttribute('aria-invalid', 'true');
  await about(page).getByLabel('Under', { exact: true }).selectOption(`About ${mine}`);
  await address.fill('Team');
  await address.press('Tab');
  await expect(address).toHaveAttribute('aria-invalid', 'false');
  await expect(about(page).locator('[data-start]')).toHaveText(new RegExp(`/about-${mine}/$`));
  // The picture is only where somebody shares the page.
  await about(page).getByRole('button', { name: 'Choose a picture' }).click();
  const picker = page.getByRole('dialog', { name: 'Choose a picture' });
  await picker.getByRole('searchbox').fill(`shop-${mine}`);
  await expect(picker.getByRole('radio')).toHaveCount(1);
  await picker.getByRole('radio').press(' ');
  await picker.getByRole('button', { name: 'Use it' }).click();
  await about(page).locator('[data-field="field main_picture"]').getByLabel('Description').fill('The shop');
  await expect(about(page).locator('[data-shared] img')).toHaveCount(1);
  await expect(about(page).getByLabel('Show it at the top of the page too')).toBeHidden();
  await it.saved();
  await expect.poll(async () => (await entryOf(page, it.id)).fields.main_picture).toMatchObject({ description: 'The shop', only_shared: true });
  await check(page, 'builder-page', { widths: [1440] });
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.getByRole('button', { name: 'Publish', exact: true }).click();
  await expect(page.locator('c-toasts')).toContainText('It’s published');
  expect(await entryOf(page, it.id)).toMatchObject({ slug: 'team', parent: taken.id, status: 'publish' });
  await expect(about(page).locator('[data-status="published"]')).toBeVisible();
  const seen = await html(page, `/about-${mine}/team`);
  expect(seen).toContain('og:image');
  expect(seen).not.toContain('<img');
  // Changes that aren't published can be thrown away.
  await it.canvas.getByText('Every day from 8').dblclick();
  await page.keyboard.press(END);
  await page.keyboard.type(' to 4');
  await expect.poll(async () => JSON.stringify(await it.stored())).toContain('from 8 to 4');
  await it.saved();
  await page.keyboard.press('Escape');
  await more(page, 'Throw away the changes');
  await page.getByRole('dialog').getByRole('button', { name: 'Throw away the changes' }).click();
  await notice(page).toContainText('The changes are thrown away.');
  await expect(it.canvas.getByText('Every day from 8', { exact: true })).toBeVisible();
  await more(page, 'Take off the site');
  await notice(page).toContainText('It’s off the site');
  await expect(page.locator('c-builder[data-ready]')).toBeAttached();
  await more(page, 'Move to trash');
  await expect(page).toHaveURL(/\/dashboard\/content\/page/);
  // What is in the trash is read, and comes back into the builder.
  await page.goto(`/dashboard/entries/${it.id}`);
  await expect(page).toHaveURL(new RegExp(`${it.id}$`));
  await page.getByRole('button', { name: /^(Restore|Bring it back|Put it back)/ }).first().click();
  await expect(page.locator('c-builder[data-ready]')).toBeAttached();
});

test('what AI tools changed is kept or undone in the builder', async ({ page, browserName, request, baseURL }) => {
  const it = await build(page, browserName, { root: [section(text('Come and visit us.'), text('We take no cards.')), section(text('Welcome!'))] });
  const call = await connect(page, request, baseURL, 'Garden Helper');
  await go(page, it.id);
  const { content: { root: [{ slots: { default: [first, cards] } }, { slots: { default: [welcome] } }] } } = await entryOf(page, it.id);
  const edit = async (...edits) => {
    const { version } = await call('get_content', { id: it.id });
    expect((await call('edit_content', { id: it.id, version, edits })).error).toBeUndefined();
  };
  await edit({ do: 'replace_text', block: first.id, text: 'Come and visit us in the old town.' }, { do: 'remove', block: cards.id }, { do: 'set_title', title: 'Visit us' });
  await expect(it.canvas.getByText('in the old town')).toBeVisible();
  const told = page.locator('[data-marked]');
  await expect(told).toHaveText('3 changes by AI');
  await expect(page.locator('[data-review] b')).toHaveText('3 changes by AI');
  await expect(title(page)).toHaveValue('Visit us');
  await check(page, 'builder-by-ai', { widths: [1440] });
  await page.setViewportSize({ width: 1440, height: 900 });
  const marks = about(page).locator('.mark');
  await marks.filter({ hasText: 'removed this' }).getByRole('button', { name: /^Undo/ }).click();
  await expect(it.canvas.getByText('We take no cards.')).toBeVisible();
  // The change of an element is with the element, and the tree shows which one it is.
  await marks.filter({ hasText: 'changed the text' }).getByRole('button', { name: 'Show it' }).click();
  await expect(it.panel.getByRole('heading', { name: 'Text' })).toBeVisible();
  const here = page.locator('[data-marks-here] .mark');
  await expect(here).toContainText('Come and visit us');
  await here.getByRole('button', { name: /^Keep/ }).click();
  await expect(here).toHaveCount(0);
  await expect(told).toHaveText('1 change by AI');
  // A press counts, also when a tool changes something more in the middle of it and the button says so.
  await told.hover();
  await page.mouse.down();
  await edit({ do: 'replace_text', block: welcome.id, text: 'Welcome in!' });
  await expect(told).toHaveText('2 changes by AI');
  await page.mouse.up();
  await page.locator('[data-undo-all]').click();
  await expect(told).toBeHidden();
  await expect(title(page)).toHaveValue('Our bakery');
  await it.saved();
  expect(await it.stored()).toEqual([['section', null, ['paragraph', 'Come and visit us in the old town.'], ['paragraph', 'We take no cards.']], ['section', null, ['paragraph', 'Welcome!']]]);
});

test('a whole page is made with the keyboard only', async ({ page, browserName }) => {
  const it = await build(page, browserName, { title: '' });
  await title(page).focus();
  await page.keyboard.type('Bread');
  await page.keyboard.press('Enter');
  const add = async (name) => {
    await page.keyboard.press(`${MOD}+k`);
    await expect(page.getByRole('searchbox', { name: 'Add, find or do something' })).toBeFocused();
    await page.keyboard.type(name);
    await page.keyboard.press('Enter');
  };
  await add('Text');
  await it.write('What we need');
  await page.keyboard.press('Enter');
  await page.keyboard.type('Flour');
  await page.keyboard.press('Escape');
  await add('Kind of text: List');
  await expect(it.canvas.locator('.text ul > li')).toHaveText('Flour');
  // The keyboard is at the page again: one Enter to write, and one for a new point.
  await page.keyboard.press('Enter');
  await expect(it.canvas.locator('[contenteditable]')).toBeFocused();
  await page.keyboard.press('Enter');
  await page.keyboard.type('Rye');
  await page.keyboard.press(`${MOD}+]`);
  await expect(it.canvas.locator('.text ul ul li')).toHaveText('Rye');
  await page.keyboard.press('Enter');
  await page.keyboard.type('Water');
  await page.keyboard.press(`${MOD}+[`);
  await expect(it.canvas.locator('.text ul ul li')).toHaveCount(1);
  await it.saved();
  await expect.poll(it.stored).toEqual([['section', null, ['paragraph', 'What we need'], ['list', null, ['list-item', 'Flour', ['list', null, ['list-item', 'Rye']]], ['list-item', 'Water']]]]);
  // Up to the first text, and it becomes a heading.
  await page.keyboard.press('Escape');
  for (let times = 0; times < 5; times += 1) await page.keyboard.press('ArrowUp');
  await add('Kind of text: Heading');
  await expect(it.canvas.locator('h2')).toHaveText('What we need');
  // The settings of the page, and publishing.
  await add('About this page');
  await expect(about(page)).toBeFocused();
  await add('Publish');
  await expect(page.locator('c-toasts')).toContainText('It’s published');
  expect((await entryOf(page, it.id)).status).toBe('publish');
});

test('a small drawing of a section that grows later, as when its letters arrive, gets the room for it and no error', async ({ page, browserName, problems }) => {
  await build(page, browserName, { title: 'Bread' });
  const shot = page.locator('.build-shot').filter({ visible: true }).first();
  // Those below have their height before anybody comes to them, so the list doesn't move when they're drawn.
  const heights = () => page.locator('.build-sections .build-shot').filter({ visible: true }).evaluateAll((all) => all.map((one) => one.offsetHeight));
  const undrawn = await heights();
  expect(Math.min(...undrawn)).toBeGreaterThan(60);
  for (const one of await page.locator('.build-sections .build-shot').filter({ visible: true }).all()) {
    await one.scrollIntoViewIfNeeded();
    await expect(one.locator('.text')).toBeAttached();
  }
  expect(await heights()).toEqual(undrawn);
  await shot.scrollIntoViewIfNeeded();
  await expect(shot.locator('.text')).toBeAttached();
  const [before, after] = await shot.evaluate(async (host) => {
    const heights = [host.style.height];
    host.shadowRoot.querySelector('.text').style.paddingBlockEnd = '400px';
    for (let frames = 0; frames < 3; frames += 1) await new Promise(requestAnimationFrame);
    return [...heights, host.style.height].map(parseFloat);
  });
  expect(after).toBeGreaterThan(before);
  expect(problems).toEqual([]);
});

/** Paste as a program would that copied both. */
const paste = (it, data) => it.canvas.locator('[contenteditable]').evaluate((host, data) => {
  const transfer = new DataTransfer();
  for (const [type, value] of Object.entries(data)) transfer.setData(type, value);
  const event = new ClipboardEvent('paste', { bubbles: true, cancelable: true });
  Object.defineProperty(event, 'clipboardData', { value: transfer });
  host.dispatchEvent(event);
}, data);

test('what is pasted from another program keeps its headings, lists and links', async ({ page, browserName }) => {
  const it = await build(page, browserName, { root: [section(text('Before after'))] });
  await it.canvas.getByText('Before after').dblclick();
  await page.keyboard.press(START);
  for (let times = 0; times < 7; times += 1) await page.keyboard.press('ArrowRight');
  await paste(it, {
    'text/html': '<p>First <b>bold</b></p><h1>Bread</h1><ul><li>Rye<ol><li>Dark</li></ol></li><li>Wheat</li></ul><p>See <a href="https://example.com/">more</a><img src="https://example.com/x.png"><script>alert(1)</script></p>',
    'text/plain': 'First bold\nBread\nRye\nDark\nWheat\nSee more',
  });
  await expect(it.canvas.locator('h2')).toHaveText('Bread');
  await expect(page.locator('c-toasts')).toContainText('Pictures on other websites were left out');
  // Writing goes on after what was pasted.
  await expect(it.canvas.locator('[contenteditable]')).toBeFocused();
  await page.keyboard.type('!');
  await it.saved();
  await expect.poll(it.stored).toEqual([['section', null, ['paragraph', 'Before First bold'], ['heading', 'Bread'], ['list', null, ['list-item', 'Rye', ['list', null, ['list-item', 'Dark']]], ['list-item', 'Wheat']], ['paragraph', 'See more!after']]]);
  const { content } = await entryOf(page, it.id);
  const [first, , , last] = content.root[0].slots.default;
  expect(first.props.marks).toEqual([{ type: 'bold', from: 13, to: 17 }]);
  expect(last.props.marks).toEqual([{ type: 'link', from: 4, to: 8, href: 'https://example.com/' }]);
  // It was one step.
  await page.keyboard.press(`${MOD}+z`);
  await page.keyboard.press(`${MOD}+z`);
  await expect.poll(it.stored).toEqual([['section', null, ['paragraph', 'Before after']]]);
  // In a list, all of it are points.
  await page.keyboard.press('Escape');
  await it.canvas.getByText('Before after').click();
});

test('in a list, what is pasted becomes points, and an empty text becomes what was pasted', async ({ page, browserName }) => {
  const it = await build(page, browserName, { root: [section(points(point('Rye'), point('Oat')), text(''))] });
  await it.canvas.getByText('Rye').dblclick();
  await page.keyboard.press(END);
  await paste(it, { 'text/html': '<p> bread</p><h2>Wheat</h2><ul><li>Spelt<ul><li>Old</li></ul></li></ul>', 'text/plain': 'x' });
  await expect(it.canvas.locator('.text ul ul li')).toHaveText('Old');
  await expect.poll(it.stored).toEqual([['section', null, ['list', null, ['list-item', 'Ryebread'], ['list-item', 'Wheat'], ['list-item', 'Spelt', ['list', null, ['list-item', 'Old']]], ['list-item', 'Oat']], ['paragraph', '']]]);
  await page.keyboard.press('Escape');
  await it.canvas.locator('p[data-block]').dblclick();
  await paste(it, { 'text/html': '<h2>Prices</h2><blockquote><p>Cheap</p></blockquote>', 'text/plain': 'Prices\nCheap' });
  await expect.poll(async () => (await it.stored())[0].slice(3)).toEqual([['heading', 'Prices'], ['quote', null, ['paragraph', 'Cheap']]]);
});

test('pictures are dropped on the page where they belong, and nothing else opens them', async ({ page, browserName }) => {
  const it = await build(page, browserName, { root: [section(text('One'), text('Two'))] });
  const [one, two] = [photo('one.png'), photo('two.png')];
  await it.canvas.getByText('Two').evaluate((target, files) => {
    const transfer = new DataTransfer();
    for (const { name, bytes } of files) transfer.items.add(new File([Uint8Array.from(atob(bytes), (letter) => letter.charCodeAt(0))], name, { type: 'image/png' }));
    const { left, top, width } = target.getBoundingClientRect();
    for (const type of ['dragover', 'drop']) target.dispatchEvent(new DragEvent(type, { bubbles: true, cancelable: true, dataTransfer: transfer, clientX: left + width / 2, clientY: top + 2 }));
  }, [one, two].map(({ name, buffer }) => ({ name, bytes: buffer.toString('base64') })));
  await expect(it.canvas.locator('figure img')).toHaveCount(2);
  await expect.poll(it.stored).toEqual([['section', null, ['paragraph', 'One'], ['picture', null], ['picture', null], ['paragraph', 'Two']]]);
  // Beside the page, a file is refused, and the browser doesn't leave.
  const isStopped = await page.evaluate(() => {
    const transfer = new DataTransfer();
    transfer.items.add(new File(['x'], 'x.png', { type: 'image/png' }));
    return !document.querySelector('.build-panel').dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: transfer }));
  });
  expect(isStopped).toBe(true);
});

test('on a phone, the page and everything about it are at hand', async ({ page, browserName }) => {
  await page.setViewportSize(PHONE);
  const it = await build(page, browserName, { role: 'editor', root: [section(text('Every day from 8'))] });
  await more(page, 'About this page');
  await expect(about(page).getByRole('textbox', { name: 'Address' })).toBeVisible();
  await check(page, 'builder-page-phone', { widths: [320, 390] });
  await about(page).getByRole('textbox', { name: 'Address' }).fill(`phone-${it.id}`);
  await page.keyboard.press('Tab');
  await it.saved();
  await page.locator('.build-panel [data-close-sheet]').click();
  await it.canvas.getByText('Every day from 8').click();
  await page.getByRole('button', { name: 'Settings' }).click();
  await it.panel.getByLabel('Kind of text').selectOption('Quote');
  await expect(it.canvas.locator('blockquote')).toHaveText('Every day from 8');
  await it.panel.getByLabel('Kind of text').selectOption('Numbered list');
  await expect.poll(it.stored).toEqual([['section', null, ['list', null, ['list-item', 'Every day from 8']]]]);
  expect((await entryOf(page, it.id)).slug).toBe(`phone-${it.id}`);
});

test('without JavaScript, a page is read, and its history and its buttons work', async ({ page, browser, browserName }) => {
  const it = await build(page, browserName, { role: 'editor', root: [section(text('Every day from 8'))] });
  const plain = await browser.newContext({ javaScriptEnabled: false, storageState: await page.context().storageState(), baseURL: new URL(page.url()).origin });
  const quiet = await plain.newPage();
  await quiet.goto(`/dashboard/entries/${it.id}`);
  await expect(quiet.getByText('Building a page needs JavaScript')).toBeVisible();
  await heading(quiet.locator('.build-plain'), 'Our bakery');
  await expect(quiet.getByText('Every day from 8')).toBeVisible();
  await expect(quiet.locator('.build-panel, .build-left, [data-do]').filter({ visible: true })).toHaveCount(0);
  await quiet.getByRole('button', { name: 'Publish' }).click();
  await expect(quiet.getByText('It’s published.').first()).toBeVisible();
  await quiet.getByRole('link', { name: 'History' }).click();
  await heading(quiet, 'History');
  await plain.close();
});
