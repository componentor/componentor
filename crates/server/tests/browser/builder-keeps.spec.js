// What somebody has written or placed in the builder never goes away in silence, and "Saved" is only said when what is on the
// screen is what is stored (record 0005). And what lies around the page never lies on it.
import { MOD, api, bring, build, element, go, letters, on } from './building.js';
import { photo, put } from './pictures.js';
import { expect, forgetLostRequests, join, notice, press, test } from './support.js';

const heading = (text, level = 2) => element('heading', { level, text });
const text = (words, more) => element('paragraph', { text: words, ...more });
const section = (...inside) => element('section', { width: 'wide' }, inside);
const END = process.platform === 'darwin' ? 'Meta+ArrowRight' : 'End';
const bakery = () => [section(heading('Our bread'), text('We bake every morning.'), text('Rye and wheat.'))];
const said = (page) => page.locator('[data-notices] .notice:not([hidden])');
const others = async (page, id, make) => {
  const entry = await api(page, 'GET', `/entries/${id}`);
  return api(page, 'POST', `/entries/${id}/edits`, { version: entry.version, edits: make(entry.content.root) });
};
/** While something isn't stored, that's what it says at the top, and leaving asks first. */
const isAsked = (page) => page.evaluate(() => !dispatchEvent(new Event('beforeunload', { cancelable: true })));
const notAll = async (page) => {
  await expect(page.locator('[data-save]')).toHaveText('Not all of it is saved');
  expect(await isAsked(page)).toBe(true);
};
const refused = (problems) => problems.splice(0, Infinity, ...problems.filter((text) => !/\b40[1349]\b|status of 4/.test(text)));
/** Somebody with a browser of their own. */
const another = async (browser, browserName, baseURL, role, name) => {
  const context = await browser.newContext({ baseURL, reducedMotion: 'reduce', extraHTTPHeaders: { 'x-forwarded-for': `10.7.${Math.floor(Math.random() * 250)}.${Math.floor(Math.random() * 250) + 1}` } });
  const page = await context.newPage();
  const { email } = await join(page, browserName, role, name);
  return { context, page, email };
};

test('a page that is deleted for good while somebody writes: it is said, and the words stay', async ({ page, browserName, problems }) => {
  const it = await build(page, browserName, { root: bakery() });
  const words = it.canvas.locator('p[data-block]').first();
  await words.dblclick();
  await page.keyboard.press(END);
  await api(page, 'POST', `/entries/${it.id}/trash`, {});
  await page.evaluate((id) => fetch(`/api/v1/entries/${id}`, { method: 'DELETE', headers: { 'content-type': 'application/json' }, body: '{}' }).then((answer) => { if (!answer.ok) throw new Error(answer.status); }), it.id);
  await page.keyboard.type(' And more');
  await expect(page.locator('[data-problem-saving]')).toContainText('Someone has deleted this');
  await expect(page.locator('[data-save]')).toHaveText('Not saved');
  await expect(words).toHaveText('We bake every morning. And more');
  await expect(page.getByRole('button', { name: 'Publish', exact: true })).toBeVisible();
  refused(problems);
});

test('somebody whose rights are taken away in the middle keeps the words, and is told', async ({ page, browser, browserName, baseURL, problems }) => {
  const admin = await another(browser, browserName, baseURL, 'administrator', 'Cato Admin');
  const { email } = await join(page, browserName, 'editor', 'Dina Editor');
  await letters(page);
  const { id } = await api(page, 'POST', '/content/page', { title: 'Bread', slug: `bread-${crypto.randomUUID()}`, content: { root: bakery() } });
  await go(page, id);
  const it = on(page, id);
  const words = it.canvas.locator('p[data-block]').first();
  await words.dblclick();
  await page.keyboard.press(END);
  await admin.page.goto('/dashboard/users');
  const row = admin.page.getByRole('table', { name: 'Users' }).getByRole('row').filter({ hasText: email });
  while (!await row.count()) {
    const at = admin.page.url();
    await admin.page.getByRole('link', { name: 'Next page' }).click();
    await admin.page.waitForURL((address) => address.href !== at);
  }
  await row.getByRole('link', { name: 'Dina Editor' }).click();
  await admin.page.getByRole('radio', { name: 'Subscriber' }).check();
  await press(admin.page, 'Save');
  await notice(admin.page).toContainText('The role is changed');
  await page.keyboard.type(' And more');
  await expect(page.locator('[data-problem-saving]')).toContainText('This isn’t being saved');
  await expect(page.locator('[data-save]')).toHaveText('Not saved');
  await expect(words).toHaveText('We bake every morning. And more');
  await admin.context.close();
  refused(problems);
});

for (const role of ['contributor', 'author']) {
  test(`somebody who is ${role} writes their own posts, and gets nobody else’s in the builder`, async ({ page, browser, browserName, baseURL }) => {
    await join(page, browserName, role, 'Kari Writer');
    const { id } = await api(page, 'POST', '/content/post', { title: 'My own', slug: `own-${crypto.randomUUID()}`, content: { root: bakery() } });
    await page.goto(`/dashboard/entries/${id}/build`);
    await expect(page.locator('c-editor[data-ready]')).toBeAttached();

    const other = await another(browser, browserName, baseURL, 'administrator', 'Cato Admin');
    const { id: theirs } = await api(other.page, 'POST', '/content/post', { title: 'Not theirs', slug: `not-${crypto.randomUUID()}`, content: { root: [section(heading('Secret plan'))] } });
    for (const path of ['/build', '/build/page']) {
      const answer = await page.request.get(`/dashboard/entries/${theirs}${path}`, { maxRedirects: 0 });
      expect(await answer.text(), path).not.toContain('Secret plan');
      expect(answer.status(), path).not.toBe(200);
    }
    await other.context.close();
  });
}

test('the browser of somebody who builds knows only those who have to do with the page', async ({ page, browser, browserName, baseURL }) => {
  const other = await another(browser, browserName, baseURL, 'administrator', 'Cato Admin');
  await build(page, browserName, { root: bakery(), role: 'editor', name: 'Kari Writer' });
  const { names } = JSON.parse(await page.locator('c-builder > script[type="application/json"]').textContent());
  expect(Object.values(names)).toEqual(['Kari Writer', 'Tool in the browser']);
  await other.context.close();
});

test('signed out: a button opens the sign-in in a new tab, and the page goes on by itself', async ({ page, browserName, context, problems }) => {
  const it = await build(page, browserName, { root: bakery() });
  await it.canvas.locator('p[data-block]').first().dblclick();
  await page.keyboard.press(END);
  const cookies = await context.cookies();
  await context.clearCookies();
  await page.keyboard.type(' Signed out words');
  const link = page.locator('[data-problem-saving]').getByRole('link', { name: 'Sign in again' });
  await expect(link).toHaveAttribute('target', '_blank');
  const [tab] = await Promise.all([context.waitForEvent('page'), link.click()]);
  await expect(tab.getByRole('heading', { level: 1 })).toHaveText('Sign in');
  await context.addCookies(cookies);
  await tab.goto('/dashboard');
  await it.saved();
  await expect(page.locator('[data-problem-saving]')).toBeHidden();
  await expect.poll(async () => JSON.stringify(await it.stored())).toContain('Signed out words');
  forgetLostRequests(problems);
  refused(problems);
});

test('when somebody else signs in in the same browser, nothing is saved as theirs', async ({ page, browser, browserName, baseURL, context, problems }) => {
  const other = await another(browser, browserName, baseURL, 'administrator', 'Cato Admin');
  const it = await build(page, browserName, { root: bakery() });
  await it.canvas.locator('p[data-block]').first().dblclick();
  await page.keyboard.press(END);
  const mine = await context.cookies();
  await context.addCookies(await other.context.cookies());
  const tab = await context.newPage();
  await tab.goto('/dashboard');
  await expect(page.locator('[data-problem-saving]')).toContainText('Somebody else is signed in');
  await page.keyboard.type(' My words');
  await expect(page.locator('[data-save]')).toHaveText('Not saved');
  expect(JSON.stringify(await it.stored())).not.toContain('My words');
  await context.addCookies(mine);
  await tab.goto('/dashboard');
  await it.saved();
  await expect.poll(async () => JSON.stringify(await it.stored())).toContain('My words');
  await other.context.close();
  forgetLostRequests(problems);
  refused(problems);
});

test('two who choose differently for the same setting are told in words', async ({ page, browserName }) => {
  const it = await build(page, browserName, { root: bakery() });
  await it.canvas.locator('h2').click();
  let go;
  const wait = new Promise((resolve) => { go = resolve; });
  let isFirst = true;
  await page.route('**/edits', async (route) => {
    if (isFirst && route.request().postData().includes('"level":4')) {
      isFirst = false;
      await wait;
    }
    await route.continue();
  });
  await it.panel.getByRole('button', { name: '4', exact: true }).click();
  await others(page, it.id, ([{ slots }]) => [{ do: 'set', block: slots.default[0].id, settings: { level: 3 } }]);
  go();
  await expect(said(page)).toContainText('Level');
  await expect(said(page).locator('blockquote')).toHaveText(/Level.*3/);
  expect(await said(page).innerText()).not.toMatch(/[{}"]/);
  await it.saved();
});

test('a text that somebody took away goes on in a notice, and is put back', async ({ page, browserName }) => {
  const it = await build(page, browserName, { root: bakery() });
  await it.canvas.locator('p[data-block]').first().dblclick();
  await page.keyboard.press(END);
  await page.keyboard.type(' First');
  await it.saved();
  await others(page, it.id, ([{ slots }]) => [{ do: 'remove', block: slots.default[1].id }]);
  const field = said(page).getByRole('textbox');
  await expect(field).toBeFocused();
  await page.keyboard.type(' and more');
  await expect(field).toHaveValue('We bake every morning. First and more');
  // They are nowhere else, so nothing is called saved, and leaving asks first.
  await notAll(page);
  expect(await page.evaluate(() => JSON.stringify({ ...localStorage }))).toContain('We bake every morning. First');
  await said(page).getByRole('button', { name: 'Put it back' }).click();
  await expect(said(page)).toHaveCount(0);
  await it.saved();
  expect(await isAsked(page)).toBe(false);
  await expect.poll(it.stored).toEqual([['section', null, ['heading', 'Our bread'], ['paragraph', 'We bake every morning. First and more'], ['paragraph', 'Rye and wheat.']]]);
});

test('words that a closed window had come back in a notice, and count as not saved until somebody has dealt with them', async ({ page, browserName }) => {
  const it = await build(page, browserName, { root: bakery() });
  await it.canvas.locator('p[data-block]').first().dblclick();
  await page.keyboard.press(END);
  await page.keyboard.type(' First');
  await it.saved();
  await others(page, it.id, ([{ slots }]) => [{ do: 'remove', block: slots.default[1].id }]);
  await expect(said(page).getByRole('textbox')).toHaveValue('We bake every morning. First');
  await notAll(page);
  page.on('dialog', (dialog) => dialog.accept());
  await page.reload();
  await expect(said(page).getByRole('textbox')).toHaveValue('We bake every morning. First');
  await notAll(page);
  await said(page).getByRole('button', { name: 'Leave it out' }).click();
  await it.saved();
  expect(await isAsked(page)).toBe(false);
  await page.reload();
  await it.saved();
  await expect(said(page)).toHaveCount(0);
});

test('several paragraphs that are pasted are several elements, and one step', async ({ page, browserName }) => {
  test.skip(browserName === 'firefox', 'a test can not paste there');
  const it = await build(page, browserName, { root: [section(text('Before after'))] });
  await it.canvas.locator('p[data-block]').dblclick();
  await page.keyboard.press(END);
  for (let index = 0; index < 5; index += 1) await page.keyboard.press('ArrowLeft');
  await it.canvas.locator('[contenteditable]').evaluate((host) => {
    const transfer = new DataTransfer();
    transfer.setData('text/plain', 'one.\r\n\r\nTwo\u000bin Word.\n\n\nThree, ');
    host.dispatchEvent(new ClipboardEvent('paste', { clipboardData: transfer, bubbles: true, cancelable: true }));
  });
  await page.keyboard.type('and ');
  await expect.poll(it.stored).toEqual([['section', null, ['paragraph', 'Before one.'], ['paragraph', 'Two\nin Word.'], ['paragraph', 'Three, and after']]]);
  await page.keyboard.press(`${MOD}+z`);
  await page.keyboard.press(`${MOD}+z`);
  await expect.poll(it.stored).toEqual([['section', null, ['paragraph', 'Before after']]]);
});

test('Backspace and Delete join texts with their marks, and one step takes it back', async ({ page, browserName }) => {
  const it = await build(page, browserName, { root: [section(text('One '), text('two', { marks: [{ type: 'bold', from: 0, to: 3 }] }), text(' three'))] });
  const p = it.canvas.locator('p[data-block]');
  await p.nth(1).dblclick();
  await page.keyboard.press(process.platform === 'darwin' ? 'Meta+ArrowLeft' : 'Home');
  await page.keyboard.press('Backspace');
  await expect(p).toHaveCount(2);
  await expect(p.first()).toHaveText('One two');
  await expect(p.first().locator('strong')).toHaveText('two');
  await page.keyboard.press(END);
  await page.keyboard.press('Delete');
  await expect.poll(it.stored).toEqual([['section', null, ['paragraph', 'One two three']]]);
  await page.keyboard.press(`${MOD}+z`);
  await expect.poll(it.stored).toEqual([['section', null, ['paragraph', 'One two'], ['paragraph', ' three']]]);
  await expect(it.canvas.locator('[contenteditable]')).toBeFocused();
});

test('a value that is not right stays in its field, is said, and is found again', async ({ page, browserName }) => {
  const it = await build(page, browserName, { root: bakery() });
  await it.canvas.locator('h2').click();
  await it.panel.getByRole('tab', { name: 'Style' }).click();
  const own = it.panel.locator('.build-length').first();
  await own.getByRole('combobox').selectOption({ label: 'Your own' });
  await own.getByRole('textbox').fill('12 bananas');
  await expect(page.locator('[data-save]')).toHaveText('Saving');
  await page.keyboard.press('Tab');
  await expect(said(page)).toContainText('12 bananas');
  await notAll(page);
  await it.canvas.locator('p[data-block]').first().click();
  await said(page).getByRole('button', { name: 'Show it' }).click();
  await expect(own.getByRole('textbox')).toHaveValue('12 bananas');
  await expect(own.getByRole('textbox')).toBeFocused();
  await own.getByRole('textbox').fill('12px');
  await page.keyboard.press('Tab');
  await expect(said(page)).toHaveCount(0);
  await it.saved();
});

test('a picture that did not arrive is kept, and is sent again', async ({ page, browserName, problems }) => {
  const it = await build(page, browserName, { root: [] });
  const { id: old } = await put(page, photo('old.png'));
  const { id } = await api(page, 'POST', '/content/page', { title: 'Loaves', slug: `loaves-${crypto.randomUUID()}`, content: { root: [section(element('picture', { picture: old, description: 'One' }))] } });
  await go(page, id);
  await it.canvas.locator('img').click();
  await it.panel.getByRole('button', { name: 'Choose another picture' }).click();
  await page.route('**/api/v1/media?name=*', (route) => route.abort());
  await bring(page, photo('new.png'));
  await expect(said(page)).toContainText('new.png');
  await notAll(page);
  await page.unroute('**/api/v1/media?name=*');
  await said(page).getByRole('button', { name: 'Try again' }).click();
  await expect(said(page)).toHaveCount(0);
  await expect.poll(async () => (await api(page, 'GET', `/entries/${id}`)).content.root[0].slots.default[0].props.picture).not.toBe(old);
  forgetLostRequests(problems);
});

test('undo in half-written code goes back a word at a time, forwards again, and then on through the page', async ({ page, browserName }) => {
  const it = await build(page, browserName, { root: bakery() });
  await page.getByRole('button', { name: 'Code', exact: true }).first().click();
  await it.code.evaluate((input) => { const at = input.value.indexOf('bread') + 5; input.focus(); input.setSelectionRange(at, at); });
  await page.keyboard.type(' today');
  await expect(it.canvas.locator('h2')).toHaveText('Our bread today');
  await page.keyboard.type('<b now');
  await expect(it.code).toHaveAttribute('aria-invalid', 'true');
  await page.keyboard.press(`${MOD}+z`);
  await page.keyboard.press(`${MOD}+z`);
  await page.keyboard.press(`${MOD}+z`);
  await expect(it.code).toHaveAttribute('aria-invalid', 'false');
  await expect(it.canvas.locator('h2')).toHaveText(/^Our bread/);
  await it.saved();
});

/** What the tools and the two pluses lie on: the words of any element that their boxes meet. */
const hidden = (it) => it.canvas.locator('body').evaluate(() => {
  const root = [...document.querySelectorAll('*')].find((one) => one.shadowRoot?.querySelector('.tools')).shadowRoot;
  const boxes = [...root.querySelectorAll('.tools:not(.is-strip), .add')].filter((one) => !one.hidden && one.getClientRects().length).map((one) => [one.className, one.getBoundingClientRect()]);
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  const found = [];
  const range = document.createRange();
  while (walker.nextNode()) {
    if (!walker.currentNode.data.trim()) continue;
    range.selectNodeContents(walker.currentNode);
    for (const rect of range.getClientRects()) {
      for (const [name, box] of boxes) if (box.left < rect.right - 1 && box.right > rect.left + 1 && box.top < rect.bottom - 1 && box.bottom > rect.top + 1) found.push(`${name} on ${walker.currentNode.data.trim().slice(0, 30)}`);
    }
  }
  return found;
});

test('neither the tools nor the pluses lie on any words', async ({ page, browserName }) => {
  const long = 'Bread that takes its time. The dough rests through the night, and we bake it before you wake, with flour from the mill down by the river and nothing but salt and water.';
  const it = await build(page, browserName, { root: [
    section(heading('Bread that takes its time', 1), text(long), element('button', { text: 'Order', link: '/about' })),
    section(element('grid', null, [text(long), text(long), element('container', null, [heading('Inside', 3), text(long)])])),
    section(element('list', null, [element('list-item', { text: 'One' }), element('list-item', { text: 'Two' })]), text(long), heading('After')),
  ] });
  const tools = it.canvas.getByRole('toolbar');
  for (const [width, height] of [[1440, 900], [1024, 700], [390, 844]]) {
    await page.setViewportSize({ width, height });
    const all = it.canvas.locator(':is(h1, h2, h3, p, li, a, section)[data-block]');
    for (let index = 0; index < await all.count(); index += 1) {
      const one = all.nth(index);
      await one.click({ position: { x: 4, y: 4 } });
      await expect(tools).toBeVisible();
      await expect.poll(() => hidden(it), { message: `${width}, element ${index}` }).toEqual([]);
      if (!await it.canvas.locator('[contenteditable]').count()) await page.keyboard.press('Enter');
      await expect.poll(() => hidden(it), { message: `${width}, element ${index}, while somebody writes` }).toEqual([]);
      await page.keyboard.press('Escape');
    }
  }
});

test.describe('with motion', () => {
  test.use({ contextOptions: { reducedMotion: 'no-preference' } });
  test('a drag lands where the line was, also while things move', async ({ page, browserName }) => {
    const it = await build(page, browserName, { root: bakery() });
    await page.locator('.build-widths label').nth(1).click();
    await it.drag(it.canvas.locator('p[data-block]').nth(1), it.canvas.locator('h2'), { y: 0.1 });
    await it.saved();
    expect(await it.stored()).toEqual([['section', null, ['paragraph', 'Rye and wheat.'], ['heading', 'Our bread'], ['paragraph', 'We bake every morning.']]]);
  });
});

test('for people who asked for less motion, nothing moves by itself', async ({ page, browserName }) => {
  const it = await build(page, browserName, { root: bakery() });
  await page.setViewportSize({ width: 390, height: 844 });
  const moves = () => page.evaluate(() => document.getAnimations().filter(({ effect }) => effect.getComputedTiming().activeDuration > 20).length);
  await it.canvas.locator('h2').click();
  await page.getByRole('button', { name: 'Settings' }).click();
  expect(await moves()).toBe(0);
  await expect(it.panel).toBeVisible();
  expect(await it.canvas.locator('body').evaluate(() => document.getAnimations().length)).toBe(0);
});

test('whoever writes goes on writing when others move the text, or what is around it', async ({ page, browserName }) => {
  const it = await build(page, browserName, { root: [section(heading('Our bread'), text('Gone soon.'), text('We bake')), section(text('Last'))] });
  await it.canvas.locator('p[data-block]').nth(1).dblclick();
  await page.keyboard.press(END);
  await page.keyboard.type(' every');
  await expect.poll(async () => JSON.stringify(await it.stored())).toContain('We bake every');
  await others(page, it.id, ([{ slots }]) => [{ do: 'remove', block: slots.default[1].id }]);
  await expect(it.canvas.locator('p[data-block]')).toHaveCount(2);
  await page.keyboard.type(' morning');
  await expect.poll(async () => JSON.stringify(await it.stored())).toContain('We bake every morning');
  await others(page, it.id, ([{ slots }, { id }]) => [{ do: 'move', block: slots.default[1].id, at: { end_of: id } }]);
  await expect(it.canvas.locator('section').nth(1).locator('p')).toHaveCount(2);
  await page.keyboard.type(' at four.');
  await expect.poll(it.stored).toEqual([['section', null, ['heading', 'Our bread']], ['section', null, ['paragraph', 'Last'], ['paragraph', 'We bake every morning at four.']]]);
});

test('a press in the code puts the cursor at that letter, though the field isn’t laid out before', async ({ page, browserName }) => {
  const it = await build(page, browserName, { root: Array.from({ length: 6 }, (_, at) => section(text(`Bread ${at} for all`))) });
  await page.keyboard.press(`${MOD}+e`);
  await expect(it.code).toBeVisible();
  const { x, y } = await page.locator('.build-code pre div').nth(7).evaluate((line) => {
    const words = document.createTreeWalker(line, NodeFilter.SHOW_TEXT);
    while (!words.nextNode().data.includes('Bread'));
    const range = document.createRange();
    range.setStart(words.currentNode, words.currentNode.data.indexOf('Bread') + 3);
    const box = range.getBoundingClientRect();
    return { x: box.x, y: box.y + box.height / 2 };
  });
  await page.mouse.click(x, y);
  await page.keyboard.type('!');
  await expect(it.code).toHaveValue(/Bre!ad 2 for all/);
});

test('half-written code says so itself while it’s there, and in a notice when it isn’t', async ({ page, browserName }) => {
  const it = await build(page, browserName, { root: bakery() });
  const code = page.getByRole('button', { name: 'Code', exact: true });
  await code.click();
  await it.code.focus();
  await page.keyboard.type('<paragraph>Half');
  await expect(page.locator('[data-problem]')).toBeVisible();
  await notAll(page);
  await expect(page.locator('[data-waits="code"]')).toBeHidden();
  await code.click();
  await expect(said(page)).toContainText('Your code isn’t on the page yet');
  await notAll(page);
  await said(page).getByRole('button', { name: 'Show it' }).click();
  await expect(it.code).toHaveValue(/^<paragraph>Half/);
  await expect(page.locator('[data-waits="code"]')).toBeHidden();
});

test('a text that is too long: undo and redo go through it a word at a time, and leaving it out can be taken back', async ({ page, browserName }) => {
  const it = await build(page, browserName, { root: [section(text(`Long ${'x'.repeat(49_990)}`), text('Short'))] });
  const words = it.canvas.locator('p[data-block]').first();
  await words.dblclick({ position: { x: 5, y: 8 } });
  await page.keyboard.press(process.platform === 'darwin' ? 'Meta+ArrowDown' : 'Control+End');
  await page.keyboard.type(' alpha bravo charlie delta');
  await expect(said(page)).toHaveCount(1);
  await page.keyboard.press(`${MOD}+z`);
  await expect(words).toHaveText(/ alpha bravo charlie\s?$/);
  await page.keyboard.press(`${MOD}+z`);
  await expect(words).toHaveText(/ alpha bravo\s?$/);
  await page.keyboard.press(`${MOD}+Shift+z`);
  await expect(words).toHaveText(/ alpha bravo charlie\s?$/);
  await said(page).getByRole('button', { name: 'Leave it out' }).click();
  await expect(said(page)).toHaveCount(0);
  await expect(words).not.toHaveText(/charlie/);
  await page.locator('c-toasts').getByRole('button', { name: 'Undo' }).click();
  await expect(words).toHaveText(/ alpha bravo charlie\s?$/);
  await expect(said(page)).toHaveCount(1);
  await notAll(page);
});

test('what others wrote in something that I delete without having seen it can be put back, each for itself, also after a reload', async ({ page, context, browser, browserName, baseURL, problems }) => {
  const it = await build(page, browserName, { root: bakery() });
  const other = await another(browser, browserName, baseURL, 'administrator', 'Bea Other');
  await context.setOffline(true);
  await page.locator('#build-tab-tree').click();
  await it.tree.getByRole('treeitem').first().click();
  await page.keyboard.press('Delete');
  await expect(it.canvas.locator('p[data-block]')).toHaveCount(0);
  await others(other.page, it.id, ([{ slots }]) => slots.default.slice(1).map(({ id, props }) => ({ do: 'replace_text', block: id, text: `${props.text} By Bea.` })));
  await context.setOffline(false);
  await expect(said(page)).toHaveCount(2);
  await it.saved();
  expect(await it.stored()).toEqual([]);
  // Nothing waits, so nobody is asked. The messages are there until they are read.
  await go(page, it.id);
  await expect(said(page)).toHaveCount(2);
  await said(page).filter({ hasText: 'Rye' }).getByRole('button', { name: 'Put it back' }).click();
  await expect(said(page)).toHaveCount(1);
  await expect.poll(it.stored).toEqual([['section', null, ['paragraph', 'Rye and wheat. By Bea.']]]);
  await said(page).getByRole('button', { name: 'Close' }).click();
  await it.saved();
  await go(page, it.id);
  await expect(said(page)).toHaveCount(0);
  await other.context.close();
  forgetLostRequests(problems);
});

test('a window whose person has left does nothing in the name of somebody else, whatever it asks for', async ({ page, context, browser, browserName, baseURL, problems }) => {
  const other = await another(browser, browserName, baseURL, 'administrator', 'Bea Other');
  const it = await build(page, browserName, { root: bakery() });
  const mine = await context.cookies();
  await context.addCookies(await other.context.cookies());
  await it.canvas.locator('p[data-block]').first().dblclick();
  await page.keyboard.press(END);
  await page.keyboard.type(' Mine');
  await expect(page.locator('[data-problem-saving]')).toContainText('This isn’t being saved');
  expect(JSON.stringify((await api(other.page, 'GET', `/entries/${it.id}`)).content)).not.toContain('Mine');
  // Every answer renews the cookie of whoever asked. One that arrives after this would bring the other person back.
  await expect.poll(() => page.evaluate(() => {
    const { saver } = document.querySelector('c-builder');
    return !saver.running && JSON.stringify(saver.written().page).includes('Mine');
  })).toBe(true);
  await context.addCookies(mine);
  await page.evaluate(() => dispatchEvent(new Event('online')));
  await it.saved();
  expect(JSON.stringify(await it.stored())).toContain('We bake every morning. Mine');
  await other.context.close();
  refused(problems);
});

test('what others change while the builder is still opening is on the screen too', async ({ page, browser, browserName, baseURL }) => {
  const it = await build(page, browserName, { root: bakery() });
  const other = await another(browser, browserName, baseURL, 'administrator', 'Bea Other');
  let open;
  const isOpen = new Promise((resolve) => { open = resolve; });
  await page.route('**/core.wasm*', async (route) => { await isOpen; await route.continue(); });
  await page.goto(`/dashboard/entries/${it.id}/build`);
  // The page has the text from before, and hears the news before it can show anything.
  const heard = page.evaluate(() => new Promise((resolve) => { document.addEventListener('live', ({ detail }) => detail.name === 'news' && resolve()); }));
  await others(other.page, it.id, (root) => [{ do: 'replace_text', block: root[0].slots.default[1].id, text: 'We bake at night.' }]);
  await heard;
  await expect(page.locator('c-builder[data-ready]')).toHaveCount(0);
  open();
  await expect(it.canvas.getByText('We bake at night.')).toBeVisible();
  await it.saved();
  await other.context.close();
});

for (const [when, isFirst] of [['before', true], ['after', false]]) {
  test(`what a window has when it closes comes to one that was opened ${when} it was written`, async ({ page, context, browserName }) => {
    const it = await build(page, browserName, { root: bakery() });
    const second = await context.newPage();
    if (isFirst) await go(second, it.id);
    await page.bringToFront();
    await page.getByRole('button', { name: 'Code', exact: true }).first().click();
    await it.code.evaluate((input) => { input.focus(); input.setSelectionRange(input.value.length, input.value.length); });
    await page.keyboard.type('<section><paragraph>Begun here');
    await expect(it.code).toHaveAttribute('aria-invalid', 'true');
    if (!isFirst) await go(second, it.id);
    const there = on(second, it.id);
    await there.saved();
    // As long as the first one is open, that is its own.
    await expect(there.code).toBeHidden();
    page.on('dialog', (dialog) => dialog.accept());
    await page.close({ runBeforeUnload: true });
    await expect(there.code).toHaveValue(/Begun here$/);
    await expect(second.locator('[data-save]')).toHaveText('Not all of it is saved');
  });
}
