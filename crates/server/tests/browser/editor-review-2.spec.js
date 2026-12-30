// The second look by a reviewer who didn't build the editor (record 0005, step 4): two people and a tool at the same page, with a
// connection that comes and goes. Each test says what should happen: what somebody has seen on their screen is on the page, or it's
// told, and "Saved" is only said when what is on the screen is what is stored.
import { LONG, api, bring, build, element, go, on } from './building.js';
import { photo, put } from './pictures.js';
import { device, expect, forgetLostRequests, invitation, join, test } from './support.js';

const text = (words, more) => element('paragraph', { text: words, ...more });
const section = (...inside) => element('section', { width: 'wide' }, inside);
const END = process.platform === 'darwin' ? 'Meta+ArrowRight' : 'End';
const MOD = process.platform === 'darwin' ? 'Meta' : 'Control';
const two = () => [section(text('First one'), text('Second one')), section(text('Third one'), text('Fourth one'))];
const notices = (page) => page.locator('[data-notices] .notice:not([hidden])');
const quiet = (problems) => {
  forgetLostRequests(problems);
  problems.splice(0, Infinity, ...problems.filter((one) => !/\b40[1349]\b|status of 4|ERR_|cancelled|access control|Load failed/i.test(one)));
};
/** From here on, saves end as `bad` says, one after another, and then again: `lost` is done by the site without an answer, `cut` never
 * reaches it, `slow` takes a while, and `ok`. */
const line = (page, bad) => page.evaluate((bad) => {
  window.whole ??= window.fetch;
  let at = 0;
  window.fetch = async (address, more) => {
    const how = /\/edits$/.test(String(address)) && bad.length ? bad[at++ % bad.length] : 'ok';
    if (how === 'cut') {
      await window.before?.();
      throw new TypeError('cut');
    }
    if (how === 'lost') await window.before?.();
    const answer = await window.whole(address, more);
    if (how === 'slow') await new Promise((done) => { setTimeout(done, 700); });
    if (how === 'lost') throw new TypeError('lost');
    return answer;
  };
}, bad);
/** Somebody with a browser of their own, at the same page. */
const another = async (browser, browserName, baseURL, id, name = 'Bea Other') => {
  const context = await browser.newContext({ baseURL, reducedMotion: 'reduce', extraHTTPHeaders: { 'x-forwarded-for': `10.8.${Math.floor(Math.random() * 250)}.${Math.floor(Math.random() * 250) + 1}` } });
  const page = await context.newPage();
  const { email } = await join(page, browserName, 'administrator', name);
  if (id) await go(page, id);
  return { context, page, email, it: id && on(page, id) };
};
/** Somebody is signed in again, which the page where that happens tells the others. */
const back = async (page, context, cookies) => {
  await context.addCookies(cookies);
  await page.evaluate(() => new BroadcastChannel('componentor signed in').postMessage(document.body.dataset.me));
};
/** What a tool does, with the newest version. */
const tool = async (page, id, make) => {
  const entry = await api(page, 'GET', `/entries/${id}`);
  return api(page, 'POST', `/entries/${id}/edits`, { version: entry.version, edits: make(entry.content.root) });
};
const stored = async (page, id) => JSON.stringify((await api(page, 'GET', `/entries/${id}`)).content.root);
/** All that somebody can read: the page, the notices with their fields, and the code. */
const seen = async (page) => {
  const outside = await page.evaluate(() => [...document.querySelectorAll('[data-notices] .notice:not([hidden])')].flatMap((one) => [one.textContent, ...[...one.querySelectorAll('textarea')].map(({ value }) => value)]).concat(document.querySelector('.build-code:not([hidden]) textarea, .build-code textarea[aria-invalid="true"]')?.value ?? []).join('\n'));
  const inside = await page.frames().find((one) => one.url().includes('/build/page'))?.evaluate(() => { const all = document.body.cloneNode(true); for (const one of all.querySelectorAll('script, style')) one.remove(); return all.textContent; }) ?? '';
  return { outside, inside };
};
const write = async (page, it, words, more) => {
  await it.canvas.locator('p[data-block]', { hasText: words }).dblclick();
  await page.keyboard.press(END);
  await page.keyboard.type(more);
};
const openTree = async (page) => {
  // Where there isn't room for both, the code is in its place.
  if (!(await page.locator('#build-tab-tree').isVisible())) await page.getByRole('button', { name: 'Code', exact: true }).first().click();
  await page.locator('#build-tab-tree').click();
};
const pick = async (page, it, words) => {
  await openTree(page);
  await it.tree.getByRole('treeitem').filter({ hasText: words }).last().click();
};
const everything = async (page) => Object.values(await seen(page)).join('\n');

test('A. what others moved into a section that I delete meanwhile stays on the page', async ({ page, context, browser, browserName, baseURL, problems }) => {
  const it = await build(page, browserName, { root: [two()[0], section(text('Third one'), element('container', {}, [text('Fourth one'), text('Fifth one')]))] });
  const other = await another(browser, browserName, baseURL);
  await context.setOffline(true);
  const [first] = (await api(other.page, 'GET', `/entries/${it.id}`)).content.root;
  await openTree(page);
  await it.tree.getByRole('treeitem').first().click();
  await page.keyboard.press('Delete');
  await expect(it.canvas.locator('body')).not.toContainText('First one');
  await expect(it.canvas.locator('body')).toContainText('Fourth one');
  await tool(other.page, it.id, (root) => [{ do: 'move', block: root[1].slots.default[1].id, at: { end_of: first.id } }]);
  await context.setOffline(false);
  await it.saved();
  await page.waitForTimeout(1500);
  const all = `${await stored(page, it.id)}${await everything(page)}`;
  expect(all).toContain('Fourth one');
  expect(all).toContain('Fifth one');
  await other.context.close();
  quiet(problems);
});

test('B. what I wrote without a connection stays when somebody deleted the same as I did', async ({ page, context, browser, browserName, baseURL, problems }) => {
  const it = await build(page, browserName, { root: two() });
  const other = await another(browser, browserName, baseURL);
  await context.setOffline(true);
  await pick(page, it, 'Fourth one');
  await page.keyboard.press('Delete');
  await expect(it.canvas.locator('body')).not.toContainText('Fourth one');
  await write(page, it, 'First one', ' and an hour of work');
  await expect(page.locator('[data-save]')).not.toHaveAttribute('data-save', 'saved');
  await tool(other.page, it.id, (root) => [{ do: 'remove', block: root[1].slots.default[1].id }]);
  await context.setOffline(false);
  await it.saved();
  await page.waitForTimeout(1500);
  expect(`${await stored(page, it.id)}${await everything(page)}`).toContain('and an hour of work');
  await other.context.close();
  quiet(problems);
});

test('B3. what I wrote in the same request as something that somebody else did too stays, when the request never arrived', async ({ page, browser, browserName, baseURL, problems }) => {
  const it = await build(page, browserName, { root: two() });
  const other = await another(browser, browserName, baseURL);
  let isFirst = true;
  await page.exposeFunction('before', async () => {
    if (isFirst) await tool(other.page, it.id, (root) => [{ do: 'remove', block: root[1].slots.default[1].id }]);
    isFirst = false;
  });
  await openTree(page);
  await it.tree.getByRole('treeitem').filter({ hasText: 'Fourth one' }).click();
  await line(page, ['slow', 'cut', 'ok', 'ok', 'ok', 'ok', 'ok', 'ok', 'ok', 'ok', 'ok']);
  await page.locator('[data-title]').fill('Our bakery now');
  await it.tree.getByRole('treeitem').filter({ hasText: 'Fourth one' }).click();
  await page.keyboard.press('Delete');
  await it.canvas.locator('p[data-block]').first().dblclick();
  await page.keyboard.press(END);
  await page.keyboard.insertText(' and an hour of work');
  await page.waitForTimeout(2500);
  await it.saved();
  expect(`${await stored(page, it.id)}${await everything(page)}`).toContain('and an hour of work');
  await other.context.close();
  quiet(problems);
});

test('B2. the same when both gave the page the same name', async ({ page, context, browser, browserName, baseURL, problems }) => {
  const it = await build(page, browserName, { root: two() });
  const other = await another(browser, browserName, baseURL);
  await context.setOffline(true);
  await page.locator('[data-title]').fill('Our bakery');
  await write(page, it, 'First one', ' and an hour of work');
  await expect(page.locator('[data-save]')).not.toHaveAttribute('data-save', 'saved');
  await tool(other.page, it.id, () => [{ do: 'set_title', title: 'Our bakery' }]);
  await context.setOffline(false);
  await it.saved();
  await page.waitForTimeout(1500);
  expect(`${await stored(page, it.id)}${await everything(page)}`).toContain('and an hour of work');
  await other.context.close();
  quiet(problems);
});

test('C. a text that is too long, and that somebody else takes away while the cursor is elsewhere', async ({ page, browserName }) => {
  const it = await build(page, browserName, { root: [section(text(LONG), text('Short one'))] });
  await it.canvas.locator('p[data-block]').first().dblclick({ position: { x: 5, y: 8 } });
  await page.keyboard.press(process.platform === 'darwin' ? 'Meta+ArrowDown' : 'Control+End');
  await page.keyboard.type(' the words after it');
  await expect(notices(page)).toHaveCount(1);
  await expect(page.locator('[data-save]')).not.toHaveAttribute('data-save', 'saved');
  await it.canvas.locator('p[data-block]').last().dblclick();
  await tool(page, it.id, (root) => [{ do: 'remove', block: root[0].slots.default[0].id }]);
  await expect(it.canvas.locator('p[data-block]')).toHaveCount(1);
  await page.waitForTimeout(1000);
  expect(await everything(page)).toContain('the words after it');
  // And what the notice offers does what it says.
  await notices(page).getByRole('button', { name: 'Put it back' }).click();
  await expect(it.canvas.locator('p[data-block]')).toHaveCount(2);
  await page.waitForTimeout(500);
  expect(await everything(page)).toContain('the words after it');
});

test('H. one press of undo doesn’t take all that was written in a text that is too long', async ({ page, browserName }) => {
  const it = await build(page, browserName, { root: [section(text(LONG), text('Short one'))] });
  await it.canvas.locator('p[data-block]').first().dblclick({ position: { x: 5, y: 8 } });
  await page.keyboard.press(process.platform === 'darwin' ? 'Meta+ArrowDown' : 'Control+End');
  await page.keyboard.type(' one two three four five six');
  await page.waitForTimeout(2500);
  await page.keyboard.type(' seven');
  await expect(notices(page)).toHaveCount(1);
  await page.keyboard.press(`${MOD}+z`);
  await page.waitForTimeout(500);
  const after = await everything(page);
  await page.keyboard.press(`${MOD}+Shift+z`);
  await page.waitForTimeout(500);
  expect([after.includes('four five'), (await everything(page)).includes('four five')], 'after undo, after do again').toContain(true);
});

test('D. two windows of the same person with half-written code: both are there again', async ({ page, context, browserName }) => {
  const it = await build(page, browserName, { root: two() });
  const second = await context.newPage();
  await go(second, it.id);
  for (const [one, words] of [[page, 'window one'], [second, 'window two']]) {
    await one.bringToFront();
    await one.getByRole('button', { name: 'Code', exact: true }).first().click();
    const code = one.getByLabel('The page as code');
    await code.evaluate((input) => { input.focus(); input.setSelectionRange(input.value.length, input.value.length); });
    await one.keyboard.type(`<section><paragraph>${words}`);
    await expect(code).toHaveAttribute('aria-invalid', 'true');
  }
  for (const one of [page, second]) one.on('dialog', (dialog) => dialog.accept());
  await second.close({ runBeforeUnload: true });
  await expect.poll(() => context.pages().length).toBe(1);
  await page.goto('/dashboard');
  await go(page, it.id);
  await page.waitForTimeout(1500);
  const all = `${await page.getByLabel('The page as code').inputValue()}${await everything(page)}`;
  expect(all).toContain('window one');
  expect(all).toContain('window two');
});

test('E. words in a notice are there after two reloads, and can still be put back', async ({ page, browserName }) => {
  const it = await build(page, browserName, { root: two() });
  await write(page, it, 'Third one', ' more');
  await it.saved();
  await tool(page, it.id, (root) => [{ do: 'remove', block: root[1].slots.default[0].id }]);
  await expect(notices(page)).toHaveCount(1);
  await page.keyboard.type(' and more');
  page.on('dialog', (dialog) => dialog.accept());
  for (let time = 0; time < 2; time += 1) {
    await go(page, it.id);
    await expect(notices(page).locator('textarea')).toHaveValue(/Third one more/);
  }
  expect(await notices(page).getByRole('button').allTextContents()).toEqual(expect.arrayContaining([expect.stringMatching(/back/i)]));
});

test('G. words that wait when the sign-in has ended are never saved as somebody else’s, who signs in for real', async ({ page, context, browser, browserName, baseURL, problems }) => {
  const other = await another(browser, browserName, baseURL);
  const it = await build(page, browserName, { root: two() });
  const mine = await context.cookies();
  // Nothing is on its way to the site. An answer that came now would bring the cookie back.
  await it.canvas.locator('p[data-block]', { hasText: 'First one' }).dblclick();
  await page.keyboard.press(END);
  await context.clearCookies();
  await page.keyboard.type(' my secret words');
  await expect(page.locator('[data-problem-saving]')).toBeVisible();
  // Somebody else is signed in now, and the first page they open isn't one of the dashboard.
  await context.addCookies(await other.context.cookies());
  await page.evaluate(() => dispatchEvent(new Event('online')));
  await page.keyboard.type(' x');
  await page.waitForTimeout(3000);
  expect(await stored(other.page, it.id)).not.toContain('my secret words');
  await context.addCookies(mine);
  await other.context.close();
  quiet(problems);
});

test('G2. somebody else who accepts an invitation in this browser gets nothing of mine under their name', async ({ page, context, browserName, problems }) => {
  const it = await build(page, browserName, { root: two() });
  // Nothing is on its way to the site. An answer that came now would bring the cookie back.
  await it.canvas.locator('p[data-block]', { hasText: 'First one' }).dblclick();
  await page.keyboard.press(END);
  await context.clearCookies();
  await page.keyboard.type(' my secret words');
  await expect(page.locator('[data-problem-saving]')).toBeVisible();
  const tab = await context.newPage();
  await device(tab, browserName);
  const { link } = invitation('administrator');
  await tab.goto(link);
  await tab.getByLabel('Your name').fill('Bea Other');
  await tab.getByRole('button', { name: 'Accept with a passkey' }).click();
  await expect(tab.getByRole('heading', { level: 1 })).toHaveText('Save your recovery codes');
  // The window with my page is looked at again, before the codes are saved.
  await page.bringToFront();
  await page.evaluate(() => document.dispatchEvent(new Event('visibilitychange')));
  await page.waitForTimeout(3000);
  expect(await stored(tab, it.id)).not.toContain('my secret words');
  quiet(problems);
});

test('the button below a picture in the panel stays where it is when the picture arrives', async ({ page, browserName }) => {
  await build(page, browserName, { root: [] });
  const { id: picture } = await put(page, photo('slow.png'));
  const { id } = await api(page, 'POST', '/content/page', { title: 'Slow', slug: `slow-${crypto.randomUUID()}`, content: { root: [section(element('picture', { picture, description: 'One' }), text('Words'))] } });
  await go(page, id);
  const it = on(page, id);
  let arrive;
  const wait = new Promise((resolve) => { arrive = resolve; });
  await page.route((url) => url.pathname.includes('/media/'), async (route) => { await wait; await route.continue(); });
  await openTree(page);
  await it.tree.getByRole('treeitem', { name: /Picture/ }).click();
  const button = it.panel.getByRole('button', { name: 'Choose another picture' });
  const shown = it.panel.locator('.build-picture img');
  await expect(shown).toBeAttached();
  const before = await button.boundingBox();
  arrive();
  await expect.poll(() => shown.evaluate((image) => image.complete && image.naturalWidth)).toBeGreaterThan(0);
  expect(await button.boundingBox()).toEqual(before);
});

for (const who of ['somebody else takes away the element', 'I leave the page']) {
  test(`I. a picture is on its way while ${who}: it is told`, async ({ page, browserName, problems }) => {
    const start = await build(page, browserName, { root: [] });
    const { id: old } = await put(page, photo('old.png'));
    const { id } = await api(page, 'POST', '/content/page', { title: 'Loaves', slug: `loaves-${crypto.randomUUID()}`, content: { root: [section(element('picture', { picture: old, description: 'One' }), text('Words'))] } });
    void start;
    await go(page, id);
    const it = on(page, id);
    await it.canvas.locator('img').click();
    await it.panel.getByRole('button', { name: 'Choose another picture' }).click();
    let arrive;
    const wait = new Promise((resolve) => { arrive = resolve; });
    await page.route('**/api/v1/media?name=*', async (route) => { await wait; await route.continue().catch(() => {}); });
    await bring(page, photo('new.png'));
    await expect(page.locator('#picker')).toBeHidden();
    if (who.startsWith('I')) {
      let isAsked = false;
      page.on('dialog', (dialog) => { isAsked = true; return dialog.accept(); });
      await page.goto('/dashboard');
      expect(isAsked).toBe(true);
      return;
    }
    await tool(page, id, (root) => [{ do: 'remove', block: root[0].slots.default[0].id }]);
    await expect(it.canvas.locator('img')).toHaveCount(0);
    arrive();
    // It's told when the picture is there, however long the site takes to make it.
    await expect.poll(() => notices(page).allTextContents()).not.toEqual([]);
    quiet(problems);
  });
}

for (const [name, make] of [['written', (root) => [{ do: 'replace_text', block: root[0].slots.default[0].id, text: 'First one and an hour of their work' }]], ['added', (root) => [{ do: 'insert', at: { end_of: root[0].id }, block: { type: 'core/paragraph', props: { text: 'an hour of their work' } } }]]]) {
  test(`J. what others have ${name} in a section that I delete without having seen it is told`, async ({ page, context, browser, browserName, baseURL, problems }) => {
    const it = await build(page, browserName, { root: two() });
    const other = await another(browser, browserName, baseURL);
    await context.setOffline(true);
    await openTree(page);
    await it.tree.getByRole('treeitem').first().click();
    await page.keyboard.press('Delete');
    await expect(it.canvas.locator('body')).not.toContainText('First one');
    await tool(other.page, it.id, make);
    await context.setOffline(false);
    await it.saved();
    await page.waitForTimeout(1500);
    expect(`${await stored(page, it.id)}${await everything(page)}`).toContain('hour of their work');
    await other.context.close();
    quiet(problems);
  });
}

test('K. a text that is too long, pasted: all of it is on the screen, is said, and is there after a reload', async ({ page, browserName }) => {
  test.skip(browserName === 'firefox', 'a test can not paste there');
  const it = await build(page, browserName, { root: two() });
  await it.canvas.locator('p[data-block]').first().dblclick();
  await page.keyboard.press(END);
  const frame = page.frames().find((one) => one.url().includes('/build/page'));
  const paste = (words) => frame.evaluate((words) => {
    const data = new DataTransfer();
    data.setData('text/plain', words);
    let to = document.activeElement;
    while (to.shadowRoot?.activeElement) to = to.shadowRoot.activeElement;
    to.dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }));
  }, words);
  await paste(` begins ${'lots of words '.repeat(4000)}ends here`);
  await page.waitForTimeout(500);
  expect(await everything(page)).toContain('ends here');
  await expect(notices(page)).toHaveCount(1);
  await expect(page.locator('[data-save]')).not.toHaveAttribute('data-save', 'saved');
  page.on('dialog', (dialog) => dialog.accept());
  await go(page, it.id);
  expect(await everything(page)).toContain('ends here');
});

test('K2. three paragraphs that are pasted, of which one is too long: nothing is lost, also not what was there', async ({ page, browserName }) => {
  test.skip(browserName === 'firefox', 'a test can not paste there');
  const it = await build(page, browserName, { root: two() });
  await it.canvas.locator('p[data-block]').first().dblclick();
  await page.keyboard.press(END);
  await page.keyboard.type(' typed before');
  await page.frames().find((one) => one.url().includes('/build/page')).evaluate((words) => {
    const data = new DataTransfer();
    data.setData('text/plain', words);
    document.activeElement.dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }));
  }, `alpha paragraph\n\nbravo ${'lots of words '.repeat(4000)}charlie\n\ndelta paragraph`);
  await page.waitForTimeout(1500);
  const all = `${await stored(page, it.id)}${await everything(page)}`;
  for (const words of ['typed before', 'alpha paragraph', 'bravo', 'charlie', 'delta paragraph']) expect(all.includes(words), words).toBe(true);
});

test('L. two windows of mine, both without a connection: what I wrote in each is on the page', async ({ page, context, browserName, problems }) => {
  const it = await build(page, browserName, { root: two() });
  const second = await context.newPage();
  await go(second, it.id);
  const its = on(second, it.id);
  await context.setOffline(true);
  await page.bringToFront();
  await write(page, it, 'First one', ' window one');
  await write(page, it, 'Third one', ' only one');
  await second.bringToFront();
  await write(second, its, 'First one', ' window two');
  await context.setOffline(false);
  for (const [one, there] of [[page, it], [second, its]]) {
    await one.bringToFront();
    await there.saved();
  }
  await page.waitForTimeout(1500);
  const all = `${await stored(page, it.id)}${await everything(page)}${await everything(second)}`;
  for (const words of ['window one', 'only one', 'window two']) expect(all).toContain(words);
  quiet(problems);
});

test('M. what is kept for me isn’t shown to somebody else in this browser, and is there when I come back', async ({ page, context, browser, browserName, baseURL, problems }) => {
  const other = await another(browser, browserName, baseURL);
  const it = await build(page, browserName, { root: two() });
  const mine = await context.cookies();
  await context.setOffline(true);
  await write(page, it, 'First one', ' my secret words');
  await expect(page.locator('[data-save]')).not.toHaveAttribute('data-save', 'saved');
  page.on('dialog', (dialog) => dialog.accept());
  await page.waitForTimeout(500);
  // All of it before the line is back. What the page sent then would be answered with my cookie, and that would be mine again.
  await context.route('**/edits', (route) => route.abort());
  await context.addCookies(await other.context.cookies());
  await context.setOffline(false);
  await go(page, it.id);
  await page.waitForTimeout(500);
  expect(await everything(page)).not.toContain('secret');
  await context.unroute('**/edits');
  await context.addCookies(mine);
  await go(page, it.id);
  await expect.poll(() => stored(page, it.id)).toContain('my secret words');
  await other.context.close();
  quiet(problems);
});

test('N. when the answer to a save is lost, it is still said what was written over', async ({ page, browser, browserName, baseURL, problems }) => {
  const it = await build(page, browserName, { root: two() });
  const other = await another(browser, browserName, baseURL);
  await write(page, it, 'Third one', ' x');
  await it.saved();
  // Somebody else saves right before, then the site does what it's asked, and the answer is lost.
  let isFirst = true;
  await page.exposeFunction('before', async () => {
    if (isFirst) await tool(other.page, it.id, (root) => [{ do: 'replace_text', block: root[0].slots.default[0].id, text: 'First ones, an hour of their work' }]);
    isFirst = false;
  });
  await line(page, ['lost', 'ok', 'ok', 'ok', 'ok', 'ok', 'ok', 'ok']);
  await it.canvas.locator('p[data-block]').first().dblclick();
  await page.keyboard.press(END);
  await page.keyboard.insertText('mine');
  await expect.poll(() => stored(page, it.id)).toContain('First onemine');
  await it.saved();
  await page.waitForTimeout(1500);
  expect(await everything(page)).toContain('an hour of their work');
  await other.context.close();
  quiet(problems);
});

for (const isGone of [false, true]) {
  test(`O. what I write over without a connection is said when it’s back${isGone ? ', also after I closed the page' : ''}`, async ({ page, context, browser, browserName, baseURL, problems }) => {
    const it = await build(page, browserName, { root: two() });
    const other = await another(browser, browserName, baseURL);
    await context.setOffline(true);
    await write(page, it, 'First one', 'mine');
    await expect(page.locator('[data-save]')).toHaveAttribute('data-save', 'offline');
    await tool(other.page, it.id, (root) => [{ do: 'replace_text', block: root[0].slots.default[0].id, text: 'First ones, an hour of their work' }]);
    if (isGone) page.on('dialog', (dialog) => dialog.accept());
    await context.setOffline(false);
    if (isGone) await go(page, it.id);
    await it.saved();
    await page.waitForTimeout(1500);
    expect(await stored(page, it.id)).toContain('First onemine');
    expect(await everything(page)).toContain('an hour of their work');
    await other.context.close();
    quiet(problems);
  });
}

test('O2. the same when I wrote in another text first', async ({ page, context, browser, browserName, baseURL, problems }) => {
  const it = await build(page, browserName, { root: two() });
  const other = await another(browser, browserName, baseURL);
  await context.setOffline(true);
  await write(page, it, 'Second one', ' mine');
  await expect(page.locator('[data-save]')).toHaveAttribute('data-save', 'offline');
  await tool(other.page, it.id, (root) => [{ do: 'replace_text', block: root[0].slots.default[0].id, text: 'First ones, an hour of their work' }]);
  await write(page, it, 'First one', 'mine');
  await context.setOffline(false);
  await it.saved();
  await page.waitForTimeout(1500);
  expect(await stored(page, it.id)).toContain('First onemine');
  expect(await everything(page)).toContain('an hour of their work');
  await other.context.close();
  quiet(problems);
});

for (const isNew of [false, true]) {
  test(`O3. what I write over is said when somebody else goes on writing in a text that I saw them begin${isNew ? ', in a new element' : ''}`, async ({ page, context, browser, browserName, baseURL, problems }) => {
    const it = await build(page, browserName, { root: two() });
    const other = await another(browser, browserName, baseURL, it.id);
    await write(other.page, other.it, 'First one', '');
    if (isNew) await other.page.keyboard.press('Enter');
    await other.page.keyboard.type('Theirs begins');
    await expect(it.canvas.locator('body')).toContainText('Theirs begins');
    await it.saved();
    await context.setOffline(true);
    await write(page, it, 'Theirs begins', ' mine');
    await expect(page.locator('[data-save]')).toHaveAttribute('data-save', /offline|no-answer/);
    await other.page.keyboard.type(' an hour of their work');
    await expect.poll(() => stored(other.page, it.id)).toContain('an hour of their work');
    await context.setOffline(false);
    await page.evaluate(() => dispatchEvent(new Event('online')));
    await expect.poll(() => stored(other.page, it.id)).toContain('Theirs begins mine');
    await it.saved();
    await page.waitForTimeout(1500);
    expect(await everything(page)).toContain('an hour of their work');
    await other.context.close();
    quiet(problems);
  });
}

for (const bad of [['lost', 'ok', 'ok', 'ok', 'ok', 'ok', 'ok', 'ok', 'ok'], ['cut', 'ok', 'ok', 'ok', 'ok', 'ok', 'ok', 'ok'], ['lost', 'lost', 'ok'], ['cut', 'lost', 'ok'], ['slow', 'lost', 'ok', 'slow', 'cut']]) {
  test(`Q. alone, with a line that drops answers (${bad.filter((one) => one !== 'ok')}): Enter and a new text stay on the page`, async ({ page, browserName, problems }) => {
    const errors = [];
    page.on('pageerror', (error) => errors.push(error.stack.split('\n').slice(0, 3).join(' ')));
    const it = await build(page, browserName, { root: two() });
    await line(page, bad);
    await it.canvas.locator('p[data-block]').first().dblclick();
    await page.keyboard.press(END);
    for (const words of ['the second text', 'the third text', 'the fourth text']) {
      await page.keyboard.press('Enter');
      await page.keyboard.type(words, { delay: 15 });
    }
    await page.waitForTimeout(1500);
    await line(page, []);
    await page.evaluate(() => dispatchEvent(new Event('online')));
    await it.saved();
    expect(await notices(page).allTextContents()).toEqual([]);
    expect((await it.stored())[0].slice(2).map(([, words]) => words)).toEqual(['First one', 'the second text', 'the third text', 'the fourth text', 'Second one']);
    quiet(problems);
  });
}

test('S. what others write in a text while letters are being put together in it (Japanese, accents) is told or stays', async ({ page, browserName }) => {
  test.skip(browserName !== 'chromium');
  const it = await build(page, browserName, { root: two() });
  await it.canvas.locator('p[data-block]').first().dblclick();
  await page.keyboard.press(END);
  const chrome = await page.context().newCDPSession(page);
  await chrome.send('Input.imeSetComposition', { text: 'に', selectionStart: 1, selectionEnd: 1 });
  const heard = page.waitForResponse((one) => /entries\/[^/]*$/.test(one.url()) && one.request().method() === 'GET' && one.request().headers()['x-by-itself']);
  await tool(page, it.id, (root) => [{ do: 'replace_text', block: root[0].slots.default[0].id, text: 'First one, an hour of their work' }]);
  await heard;
  await page.waitForTimeout(500);
  await chrome.send('Input.insertText', { text: '日本' });
  await expect.poll(() => stored(page, it.id)).toContain('日本');
  await page.waitForTimeout(1000);
  expect(`${await stored(page, it.id)}${await everything(page)}`).toContain('an hour of their work');
});

for (let round = 1; round <= 6; round += 1) {
  test(`T${round}. two who write in the same text at the same moment: the last words of both are on the page or told`, async ({ page, browser, browserName, baseURL, problems }) => {
    const it = await build(page, browserName, { root: two() });
    const other = await another(browser, browserName, baseURL, it.id);
    const lost = [];
    for (let time = 0; time < 5; time += 1) {
      const [mine, theirs] = [`ann${round}x${time}q`, `bea${round}x${time}q`];
      for (const [one, there] of [[page, it], [other.page, other.it]]) {
        await one.bringToFront();
        await there.canvas.locator('p[data-block]').nth(1).dblclick();
        await one.keyboard.press(END);
      }
      await Promise.all([page.keyboard.type(` ${mine}`, { delay: 23 }), page.waitForTimeout(time * 90).then(() => other.page.keyboard.type(` ${theirs}`, { delay: 23 }))]);
      await page.waitForTimeout(1500);
      await it.saved();
      await other.it.saved();
      const all = `${await stored(page, it.id)}${await everything(page)}${await everything(other.page)}`;
      for (const word of [mine, theirs]) if (!all.includes(word)) lost.push([word, (await it.stored())[0][3][1], await notices(page).allTextContents(), await notices(other.page).allTextContents()]);
      for (const one of [page, other.page]) {
        // They lie over the page, and the next click would be on them.
        await one.bringToFront();
        while (await notices(one).count()) await notices(one).first().getByRole('button').last().click();
      }
    }
    expect(lost).toEqual([]);
    await other.context.close();
    quiet(problems);
  });
}

test('P. every text that others changed in a section I delete is told, not only one', async ({ page, context, browser, browserName, baseURL, problems }) => {
  const it = await build(page, browserName, { root: two() });
  const other = await another(browser, browserName, baseURL);
  await context.setOffline(true);
  await openTree(page);
  await it.tree.getByRole('treeitem').first().click();
  await page.keyboard.press('Delete');
  await expect(it.canvas.locator('body')).not.toContainText('First one');
  await tool(other.page, it.id, (root) => root[0].slots.default.map(({ id, props }) => ({ do: 'replace_text', block: id, text: `${props.text}, by them` })));
  await context.setOffline(false);
  await it.saved();
  await page.waitForTimeout(1500);
  const all = `${await stored(page, it.id)}${await everything(page)}`;
  expect(all).toContain('First one, by them');
  expect(all).toContain('Second one, by them');
  await other.context.close();
  quiet(problems);
});

// ---- Anything, by two people and a tool. The same numbers always do the same. `SEEDS=1-200` makes as many as one likes, and those
// from 1000 also leave code half written, choose pictures, and are signed out in the middle of it.

const SEEDS = (process.env.SEEDS ?? '1-3,82,85,116,1001-1006').split(',').flatMap((some) => {
  const [first, last = first] = some.split('-').map(Number);
  return Array.from({ length: last - first + 1 }, (_, index) => first + index);
});
for (const seed of SEEDS) {
  const isMore = seed >= 1000;
  test(`R${seed}. two people and a tool do anything, with a bad connection`, async ({ page, context, browser, browserName, baseURL, problems }) => {
    test.setTimeout(240_000);
    let state = seed * 7919;
    const roll = (to) => { state = (state * 1103515245 + 12345) % 2147483648; return Math.floor(state / 65536) % to; };
    const it = await build(page, browserName, { root: two() });
    if (isMore) {
      const { id: old } = await put(page, photo('old.png'));
      await tool(page, it.id, (root) => [{ do: 'insert', at: { end_of: root[1].id }, block: { type: 'core/picture', props: { picture: old, description: 'Loaves' } } }]);
      await expect(it.canvas.locator('img')).toHaveCount(1);
    }
    const other = await another(browser, browserName, baseURL, it.id);
    const people = [{ name: 'ann', page, context, it }, { name: 'bea', page: other.page, context: other.context, it: other.it }];
    if (seed % 3 === 0) {
      const window = await context.newPage();
      await go(window, it.id);
      people.push({ name: 'ann2', page: window, context, it: on(window, it.id) });
    }
    const clerk = await another(browser, browserName, baseURL, null, 'Cy Tool');
    const log = [];
    for (const { page: one, name } of people) {
      one.on('dialog', (dialog) => dialog.accept());
      one.on('pageerror', (error) => log.push(`  ERROR ${name} ${error.stack}`));
      if (process.env.TRACE) one.on('response', async (answer) => { if (/entries\/[^/]*(\/edits)?$/.test(answer.url())) { const json = await answer.json().catch(() => ({})); console.log(name, answer.request().method(), answer.request().postData()?.slice(0, 700), answer.status(), json.entry?.version ?? json.version, JSON.stringify(json.overwritten ?? json.error)); } });
    }
    /** Each word that was seen on the screen of whoever wrote it. */
    const words = new Map();
    /** Those that somebody took away who saw them. */
    const known = new Set();
    /** The pictures that were chosen, in turn. */
    const pictures = [];
    let slow = 0;
    const spoil = async () => { for (const { page: one } of people) await line(one, slow ? Array.from({ length: 7 }, () => ['slow', 'lost', 'cut', 'ok', 'lost'][roll(5)]) : []); };
    const seeing = async (one, id) => (await one.it.canvas.locator(`[data-block="${id}"]`).first().textContent({ timeout: 1000 }).catch(() => ''));
    const knew = (says) => { for (const word of words.keys()) if (says.includes(word)) known.add(word); };
    for (let step = 0; step < 16; step += 1) {
      const who = people[roll(people.length)];
      const word = `${who.name}${step}q`;
      const what = roll(isMore ? 18 : 14);
      await who.page.bringToFront();
      const all = who.it.canvas.locator('p[data-block]');
      const at = all.nth(roll(Math.max(1, await all.count())));
      const id = await at.getAttribute('data-block', { timeout: 1000 }).catch(() => null);
      log.push(`${step} ${who.name} ${what} ${id} ${who.isOff ? 'offline ' : ''}${who.cookies ? 'signed out ' : ''}${slow ? 'slow' : ''}`);
      if (what <= 3 && id) {
        await at.dblclick({ timeout: 2000 }).catch(() => {});
        await who.page.keyboard.press(END);
        await who.page.keyboard.type(` ${word}`);
      } else if (what <= 5 && id) {
        await at.dblclick({ timeout: 2000 }).catch(() => {});
        await who.page.keyboard.press(END);
        await who.page.keyboard.press('Enter');
        await who.page.keyboard.type(`${word}`);
      } else if ((what === 6 || what === 7) && id) {
        await openTree(who.page);
        const row = who.it.tree.locator(`[data-id="${id}"]`);
        await row.click({ timeout: 1500 }).catch(() => {});
        if (await row.getAttribute('aria-selected', { timeout: 500 }).catch(() => null) === 'true') {
          const says = await seeing(who, id);
          if (what === 7) await who.page.keyboard.press(['Alt+ArrowUp', 'Alt+ArrowDown', 'Alt+ArrowLeft'][roll(3)]);
          else {
            await who.page.keyboard.press('Delete');
            await who.page.waitForTimeout(250);
            if (!(await who.it.canvas.locator(`[data-block="${id}"]`).count())) { knew(says); log.push(`  took away ${says}`); }
          }
        }
      } else if (what === 12) {
        const before = await everything(who.page);
        const shown = () => who.it.canvas.locator('img').evaluateAll((all) => all.map(({ src }) => src)).then(String);
        const picture = await shown();
        await who.page.getByRole('button', { name: 'Undo', exact: true }).first().click({ timeout: 1000 }).catch(() => {});
        await who.page.waitForTimeout(100);
        const after = await everything(who.page);
        // Whoever takes back the picture that they chose sees the one before.
        if (await shown() !== picture) { pictures.length = 0; log.push('  took back a picture'); }
        // Only one's own.
        for (const [one, writer] of words) if (writer?.name === who.name && before.includes(one) && !after.includes(one)) { known.add(one); log.push(`  took back ${one}`); }
      } else if (what === 13) {
        const rows = who.it.tree.getByRole('treeitem', { level: 1 });
        await openTree(who.page);
        const row = rows.nth(roll(Math.max(1, await rows.count())));
        await row.click({ timeout: 1500 }).catch(() => {});
        if (roll(2)) {
          const section = await row.getAttribute('data-id', { timeout: 500 }).catch(() => null);
          const says = section ? await seeing(who, section) : '';
          await who.page.keyboard.press('Delete');
          await who.page.waitForTimeout(250);
          if (section && !(await who.it.canvas.locator(`[data-block="${section}"]`).count())) { knew(says); log.push(`  took away the section ${says}`); }
        } else await who.page.keyboard.press('Alt+ArrowDown');
      } else if (what === 8) {
        const { version, content } = await api(clerk.page, 'GET', `/entries/${it.id}`);
        const texts = content.root.flatMap((one) => [one, ...(one.slots?.default ?? [])]).filter(({ type }) => type === 'core/paragraph');
        const one = texts[roll(texts.length || 1)];
        if (one) {
          const how = roll(3);
          const edit = [{ do: 'remove', block: one.id }, { do: 'replace_text', block: one.id, text: `tool${step}q` }, { do: 'insert', at: { after: one.id }, block: { type: 'core/paragraph', props: { text: `tool${step}q` } } }][how];
          const answer = await api(clerk.page, 'POST', `/entries/${it.id}/edits`, { version, edits: [edit] }).catch(() => null);
          if (answer) {
            // Somebody can have written since the tool read it. Then the answer tells the tool.
            knew(JSON.stringify(answer.overwritten ?? []));
            if (how < 2) knew(one.props.text ?? '');
            if (how) words.set(`tool${step}q`, null);
            log.push(`  tool ${JSON.stringify(edit)} was ${one.props.text}`);
          }
        }
      } else if (what === 9) {
        const isOff = !who.isOff;
        for (const one of people) if (one.context === who.context) one.isOff = isOff;
        await who.context.setOffline(isOff);
      } else if (what === 10) { slow = slow ? 0 : 1; await spoil(); }
      else if (what === 11 && !who.isOff && !who.cookies) {
        await go(who.page, it.id).catch(() => go(who.page, it.id));
        await spoil();
      } else if (what === 14 || what === 15) {
        // Code that is only half written, and then the rest of it.
        const code = who.page.getByLabel('The page as code');
        if (!(await code.isVisible())) await who.page.getByRole('button', { name: 'Code', exact: true }).first().click();
        await code.evaluate((input) => { input.focus(); input.setSelectionRange(input.value.length, input.value.length); });
        if (await code.getAttribute('aria-invalid') === 'true') await who.page.keyboard.insertText('</paragraph></section>');
        else await who.page.keyboard.insertText(`\n<section><paragraph>${word}`);
        if ((await code.inputValue()).includes(word)) words.set(word, who);
      } else if (what === 16) {
        // Signed out, and in again.
        const isIn = who.cookies;
        const cookies = isIn ? null : await who.context.cookies();
        if (isIn) await back(who.page, who.context, isIn);
        else await who.context.clearCookies();
        for (const one of people) if (one.context === who.context) one.cookies = cookies;
      } else if (what === 17 && who.name === 'ann') {
        const picture = who.it.canvas.locator('img').first();
        if (await picture.count()) {
          await picture.click({ timeout: 2000 }).catch(() => {});
          await who.it.panel.getByRole('button', { name: 'Choose another picture' }).click({ timeout: 1000 }).catch(() => {});
          const field = who.page.locator('#picker input[type="file"]');
          if (await who.page.locator('#picker').isVisible()) {
            await field.setInputFiles(photo(`${word}.png`));
            await expect(who.page.locator('#picker')).toBeHidden();
            pictures.push(`${word}.png`);
          }
        }
      }
      await who.page.waitForTimeout([0, 60, 900][roll(3)]);
      if (what <= 5 && (await everything(who.page)).includes(word)) words.set(word, who);
      for (const one of people) log.push(`      ${one.name}: ${await one.page.locator('[data-save]').getAttribute('data-save').catch(() => '')} | ${(await one.it.canvas.locator('p[data-block]').allTextContents().catch(() => [])).join(' / ')} | ${(await notices(one.page).allTextContents()).join(' // ')}`);
      // What is said to be saved has to be.
      const { said, screen } = await who.page.evaluate(() => ({ said: document.querySelector('[data-save]').dataset.save, screen: 0 }));
      void screen;
      if (said === 'saved' && what <= 5 && (await seen(who.page)).inside.includes(word)) {
        const now = await stored(clerk.page, it.id);
        await who.page.waitForTimeout(400);
        const isStill = (await who.page.locator('[data-save]').getAttribute('data-save')) === 'saved' && (await seen(who.page)).inside.includes(word);
        if (!now.includes(word) && isStill && !(await stored(clerk.page, it.id)).includes(word)) log.push(`  !! ${word} was said to be saved and is not stored`);
      }
      const here = await Promise.all(people.map(({ page: one }) => everything(one)));
      // What somebody has written over is said to whoever did it, once.
      for (const { page: one } of people) knew((await seen(one)).outside);
      const now = `${here.join('\n')}${await stored(clerk.page, it.id)}`;
      const gone = [...words.keys()].filter((one) => !known.has(one) && !now.includes(one));
      if (gone.length) { log.push(`  GONE after this: ${gone}`); break; }
    }
    slow = 0;
    await spoil();
    for (const context of new Set(people.map((one) => one.context))) await context.setOffline(false);
    for (const { page: one, context, cookies } of people) if (cookies) await back(one, context, cookies);
    for (const one of people) {
      await one.page.bringToFront();
      await one.page.evaluate(() => dispatchEvent(new Event('online')));
      await expect(one.page.locator('[data-save]'), log.join('\n')).toHaveAttribute('data-save', /saved/, { timeout: 40_000 });
    }
    for (const one of people) { await one.page.bringToFront(); await one.page.waitForTimeout(1200); }
    const last = await stored(clerk.page, it.id);
    const all = [];
    for (const { page: one } of people) knew((await seen(one)).outside);
    for (const one of people) all.push(await everything(one.page));
    const lost = [...words.keys()].filter((word) => !known.has(word) && !last.includes(word) && !all.some((says) => says.includes(word)));
    const texts = (root) => root.flatMap((one) => (one.type === 'core/paragraph' ? [one.props.text ?? ''] : texts(one.slots?.default ?? [])));
    const page_ = texts(JSON.parse(last));
    for (const one of people) {
      await one.page.bringToFront();
      await expect.poll(() => one.it.canvas.locator('p[data-block]').allTextContents().then((found) => found.map((words) => words.trim())), { message: `${one.name}'s screen is what is stored\n${log.join('\n')}`, timeout: 8000 }).toEqual(page_.map((words) => words.trim()));
    }
    // The last picture is on the page, or it's said why it isn't.
    if (pictures.length) {
      const { pictures: found } = await api(clerk.page, 'GET', '/media?limit=100');
      const picture = found.find(({ name }) => name.startsWith(pictures.at(-1).slice(0, -4)));
      const isThere = picture && last.includes(picture.id);
      if (!isThere && last.includes('core/picture') && !(await notices(page).count())) log.push(`  !! ${pictures.at(-1)} isn't there, and nobody says so`);
    }
    problems.splice(0, Infinity, ...problems.filter((one) => !one.includes('TypeError')));
    if (lost.length) console.log('LOST', seed, lost);
    quiet(problems);
    expect(log.filter((line) => line.includes('ERROR')), log.join('\n')).toEqual([]);
    expect(lost, `${log.join('\n')}\n${last}`).toEqual([]);
    expect(log.filter((line) => line.includes('!!')), log.join('\n')).toEqual([]);
    await other.context.close();
    await clerk.context.close();
    quiet(problems);
  });
}
