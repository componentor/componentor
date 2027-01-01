// The fourth look: only at what was changed after the third (record 0005, step 4). What fails here is a finding.
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join as join_ } from 'node:path';
import { LONG, api, element, go } from './building.js';
import { expect, forgetLostRequests, join, test } from './support.js';

const isMac = process.platform === 'darwin';
const END = isMac ? 'Meta+ArrowRight' : 'End';
const text = (words, more) => element('paragraph', { text: words, ...more });
const section = (...inside) => element('section', { width: 'wide' }, inside);
const two = () => [section(text('First one'), text('Second one')), section(text('Third one'), text('Fourth one'))];
const quiet = (problems) => {
  forgetLostRequests(problems);
  problems.splice(0, Infinity, ...problems.filter((one) => !/\b4\d\d\b|status of [45]|ERR_|cancelled|access control|Load failed|TypeError: (cut|lost)/i.test(one)));
};
const entryOf = (page, id) => api(page, 'GET', `/entries/${id}`);
const stored = async (page, id) => JSON.stringify((await entryOf(page, id)).content.root);
const titleOf = (page) => page.locator(':is(input, textarea)[data-title]');
const state = (page) => page.locator('[data-save]');
const isSaved = (page, timeout = 15_000) => expect(state(page)).toHaveAttribute('data-save', 'saved', { timeout });

/** The two editors, with what the tests need of each. */
const EDITORS = {
  builder: {
    root: two,
    type: 'page',
    go,
    line: (page, words) => page.frameLocator('.build-frame').locator('p[data-block]', { hasText: words }).first(),
    async write(page, words, more) {
      await this.line(page, words).dblclick();
      await page.keyboard.press(END);
      await page.keyboard.type(more);
    },
    screen: (page) => page.frames().find((one) => one.url().includes('/build/page')).evaluate(() => [...document.querySelectorAll('p[data-block]')].map((one) => one.textContent).join('\n')),
  },
  writing: {
    root: () => ['First one', 'Second one', 'Third one', 'Fourth one'].map((words) => text(words)),
    type: 'post',
    async go(page, id) {
      await page.goto(`/dashboard/entries/${id}`);
      await expect(page.locator('c-editor[data-ready]')).toBeAttached();
    },
    line: (page, words) => page.locator('[data-text] [data-block]', { hasText: words }).first(),
    async write(page, words, more) {
      // In Firefox under test, the first click only gives the text the focus, and the caret is in its first line.
      await expect(async () => {
        await this.line(page, words).click();
        await page.waitForTimeout(100);
        expect(await page.evaluate(() => getSelection().anchorNode?.textContent)).toContain(words);
      }).toPass({ timeout: 8000 });
      await page.keyboard.press(END);
      await page.keyboard.type(more);
    },
    screen: (page) => page.locator('[data-text]').innerText(),
  },
};
const notices = (page) => page.evaluate(() => [...document.querySelectorAll('[data-notices] .notice:not([hidden])')].flatMap((one) => [one.textContent, ...[...one.querySelectorAll('textarea')].map(({ value }) => value)]).join('\n'));
const everything = async (page, editor) => `${await editor.screen(page)}\n${await notices(page)}`;
async function open(page, browserName, editor, more = {}) {
  await join(page, browserName, 'administrator', 'Kari Baker');
  const entry = await api(page, 'POST', `/content/${editor.type}`, { title: 'Our bakery', content: { root: editor.root() }, ...more });
  await editor.go(page, entry.id);
  return entry;
}
const close = async (page) => {
  page.on('dialog', (dialog) => dialog.accept());
  await page.close({ runBeforeUnload: true });
};
/** Somebody else, who only uses the API here. */
async function another(browser, browserName, baseURL) {
  const context = await browser.newContext({ baseURL, reducedMotion: 'reduce', extraHTTPHeaders: { 'x-forwarded-for': `10.9.${Math.floor(Math.random() * 250)}.${Math.floor(Math.random() * 250) + 1}` } });
  const page = await context.newPage();
  await join(page, browserName, 'administrator', 'Bea Other');
  return { context, page };
}


/** The two sections, chosen as in the panel. */
const choose = (page, width, block) => page.evaluate(([width, block]) => document.querySelector('c-builder').book.edit([{ do: 'set', block, settings: { width } }]), [width, block]);
const keptIn = (page) => page.evaluate(() => Object.entries(localStorage).filter(([key]) => /^componentor (kept|unsaved) /.test(key)).map(([, value]) => value));

for (const [name, editor] of Object.entries(EDITORS)) {
  test(`A. ${name}: three windows without a connection write in the same text, and two close: all is there or told, also when nobody reads it at first`, async ({ page, context, browserName, problems }) => {
    const { id } = await open(page, browserName, editor);
    const all = [page, await context.newPage(), await context.newPage()];
    for (const one of all.slice(1)) await editor.go(one, id);
    await context.setOffline(true);
    for (const [index, one] of all.entries()) {
      await one.bringToFront();
      await editor.write(one, 'First one', ` words${index}q`);
      await titleOf(one).fill(`Title ${index}t`);
    }
    const last = all[2];
    await close(all[0]);
    await last.waitForTimeout(700);
    await close(all[1]);
    await last.bringToFront();
    await last.waitForTimeout(1500);
    const wanted = ['words0q', 'words1q', 'words2q', '0t', '1t', '2t'];
    const here = async (one, how) => {
      const entry = await context.pages()[0].evaluate(() => null).then(() => entryOf(one, id).catch(() => ({})));
      const says = `${await everything(one, editor)}\n${await titleOf(one).inputValue()}\n${entry.title}\n${JSON.stringify(entry.content?.root)}`;
      expect.soft(wanted.filter((word) => !says.includes(word)), `${how}\n${says}`).toEqual([]);
    };
    await context.setOffline(false);
    await last.evaluate(() => dispatchEvent(new Event('online')));
    await isSaved(last);
    await here(last, 'when it is back');
    // Nobody reads it, and loads the page again, twice.
    last.on('dialog', (dialog) => dialog.accept());
    for (const time of [1, 2]) { await editor.go(last, id); await last.waitForTimeout(700); await here(last, `loaded again, ${time}`); }
    while (await last.locator('[data-notices] .notice:not([hidden])').count()) await last.locator('[data-notices] .notice:not([hidden])').first().getByRole('button').last().click();
    await last.waitForTimeout(300);
    expect(await keptIn(last)).toEqual([]);
    quiet(problems);
  });

  test(`B. ${name}: the browser gets full after the words were kept, and a window closes: nothing is lost`, async ({ page, context, browserName, problems }) => {
    const { id } = await open(page, browserName, editor);
    const second = await context.newPage();
    await editor.go(second, id);
    await context.setOffline(true);
    await second.bringToFront();
    await editor.write(second, 'Second one', ' of second');
    await page.bringToFront();
    await editor.write(page, 'First one', ' of first');
    // Only what the browser has kept by now is what this is about.
    await expect.poll(async () => (await keptIn(page)).join('')).toContain('of first');
    await page.evaluate(() => {
      for (let size = 1 << 20; size >= 1; size = Math.floor(size / 2)) for (let index = 0; ; index += 1) try { localStorage.setItem(`full ${size} ${index}`, 'x'.repeat(size)); } catch { break; }
    });
    await close(page);
    await second.bringToFront();
    await second.waitForTimeout(1200);
    const third = await context.newPage();
    await close(second);
    await expect.poll(() => context.pages().length).toBe(1);
    await context.setOffline(false);
    await editor.go(third, id);
    await third.waitForTimeout(2500);
    const all = `${await stored(third, id)}${await everything(third, editor)}`;
    expect.soft(all).toContain('of first');
    expect.soft(all).toContain('of second');
    quiet(problems);
  });

  test(`C. ${name}: signed in again while what others did is read: it goes on by itself`, async ({ page, context, browserName, problems }) => {
    const { id } = await open(page, browserName, editor);
    await editor.write(page, 'First one', '!');
    await isSaved(page);
    const cookies = await context.cookies();
    let isRefused;
    const refused = new Promise((done) => { isRefused = done; });
    await page.route(`**/api/v1/entries/${id}`, async (route) => {
      await context.clearCookies();
      const answer = await route.fetch({ headers: { ...route.request().headers(), cookie: '' } });
      isRefused();
      await new Promise((done) => { setTimeout(done, 1200); });
      await route.fulfill({ response: answer });
    }, { times: 1 });
    await page.evaluate(() => { document.querySelector('c-editor, c-builder').saver.pull(); });
    await refused;
    await context.addCookies(cookies);
    await page.evaluate(() => { const channel = new BroadcastChannel('componentor signed in'); channel.postMessage(document.body.dataset.me); });
    await page.waitForTimeout(1500);
    await editor.write(page, 'Second one', ' goes on');
    await expect.poll(() => stored(page, id), { timeout: 8000 }).toContain('goes on');
    quiet(problems);
  });
}

test('D. what is pasted with a form of its own in a text that is too long takes none of the words that wait there', async ({ page, browserName, problems }) => {
  test.skip(browserName === 'firefox', 'a test can not paste there');
  const { id } = await open(page, browserName, EDITORS.builder, { content: { root: [section(text(LONG), text('Second one'))] } });
  await page.frameLocator('.build-frame').locator('p[data-block]').first().dblclick({ position: { x: 5, y: 8 } });
  await page.keyboard.press(isMac ? 'Meta+ArrowDown' : 'Control+End');
  await page.keyboard.type(' the words after it');
  await expect(state(page)).not.toHaveAttribute('data-save', 'saved');
  await page.waitForTimeout(500);
  await page.frames().find((one) => one.url().includes('/build/page')).evaluate(() => {
    const data = new DataTransfer();
    data.setData('text/html', '<h2>Pasted heading</h2><p>Pasted text</p>');
    data.setData('text/plain', 'Pasted heading\n\nPasted text');
    let to = document.activeElement;
    while (to.shadowRoot?.activeElement) to = to.shadowRoot.activeElement;
    to.dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }));
  });
  await page.waitForTimeout(2000);
  const said = `${await state(page).textContent()} | ${await notices(page)}`;
  // What only the frame still shows is gone the next time.
  page.on('dialog', (dialog) => dialog.accept());
  await EDITORS.builder.go(page, id);
  await page.waitForTimeout(1500);
  const all = `${await stored(page, id)}${await everything(page, EDITORS.builder)}`;
  expect.soft(all).toContain('Pasted heading');
  expect(all.includes('the words after it'), said).toBe(true);
  quiet(problems);
});

for (const kind of ['heading', 'list']) test(`E. a text that is too long and becomes a ${kind} keeps the words that wait, or it's told`, async ({ page, browserName, problems }) => {
  const { id } = await open(page, browserName, EDITORS.builder, { content: { root: [section(text(LONG), text('Second one'))] } });
  await page.frameLocator('.build-frame').locator('p[data-block]').first().dblclick({ position: { x: 5, y: 8 } });
  await page.keyboard.press(isMac ? 'Meta+ArrowDown' : 'Control+End');
  await page.keyboard.type(' the words after it');
  await page.waitForTimeout(500);
  await page.evaluate((kind) => { const it = document.querySelector('c-builder'); it.become(it.writing ?? it.chosen, kind); }, kind);
  await page.waitForTimeout(1500);
  const said = `${await state(page).textContent()} | ${(await notices(page)).slice(0, 300)}`;
  page.on('dialog', (dialog) => dialog.accept());
  await EDITORS.builder.go(page, id);
  await page.waitForTimeout(1500);
  const all = `${await stored(page, id)}${await everything(page, EDITORS.builder)}`;
  expect(all.includes('the words after it'), said).toBe(true);
  quiet(problems);
});

for (const what of ['width', 'title']) test(`F. a window that closes takes nothing from a newer ${what} in the one that is open, and the message says which one counts`, async ({ page, context, browserName, problems }) => {
  const { id, content } = await open(page, browserName, EDITORS.builder);
  const second = await context.newPage();
  await EDITORS.builder.go(second, id);
  await context.setOffline(true);
  const put = async (one, width, title) => {
    if (what === 'width') await choose(one, width, content.root[0].id);
    else await titleOf(one).fill(title);
    // The save goes, and gets no answer.
    await expect(state(one)).toHaveAttribute('data-save', 'offline');
  };
  await put(page, 'full', 'Of the closed one');
  await put(second, 'text', 'Of the open one');
  await close(page);
  await expect.poll(() => context.pages().length).toBe(1);
  await second.waitForTimeout(500);
  await context.setOffline(false);
  await second.evaluate(() => dispatchEvent(new Event('online')));
  await expect.poll(() => notices(second)).not.toBe('');
  await isSaved(second);
  const entry = await entryOf(second, id);
  // As `bring` in saver.js has it: "What is written in this window counts. What the other one had there is told."
  expect.soft(what === 'width' ? entry.content.root[0].props.width : entry.title).toBe(what === 'width' ? 'text' : 'Of the open one');
  expect.soft(await notices(second)).toMatch(what === 'width' ? /The whole window/ : /Of the closed one/);
  problems.splice(0, Infinity, ...problems.filter((text) => !text.includes('ERR_INTERNET_DISCONNECTED')));
  quiet(problems);
});

// What others have stored isn't what a new window has written, so there the words from the closed one count.
for (const [name, editor] of Object.entries(EDITORS)) {
  test(`F2. ${name}: words of a closed window go over what somebody else has saved meanwhile, and that is told with their name`, async ({ page, context, browser, browserName, baseURL, problems }) => {
    const { id, content } = await open(page, browserName, editor);
    const other = await another(browser, browserName, baseURL);
    const first = (content.root[0].slots?.default[0] ?? content.root[0]).id;
    const next = await context.newPage();
    // Nothing that it writes reaches the site.
    await page.route('**/edits', (route) => route.abort());
    await page.bringToFront();
    await editor.write(page, 'First one', 'mine');
    await titleOf(page).fill('My bakery');
    await expect.poll(async () => (await keptIn(page)).join('')).toContain('My bakery');
    await close(page);
    await expect.poll(() => context.pages().length).toBe(1);
    const { version } = await entryOf(other.page, id);
    await api(other.page, 'POST', `/entries/${id}/edits`, { version, edits: [{ do: 'set_title', title: 'Their bakery' }, { do: 'replace_text', block: first, text: 'First ones, an hour of their work' }] });
    await editor.go(next, id);
    await expect.poll(async () => (await entryOf(next, id)).title).toBe('My bakery');
    await expect.poll(() => stored(next, id)).toContain('First onemine');
    await isSaved(next);
    for (const words of ['an hour of their work', 'Their bakery', 'Bea']) expect(await notices(next)).toContain(words);
    expect(await notices(next)).not.toContain('another window');
    await other.context.close();
    forgetLostRequests(problems);
    quiet(problems);
  });
}

// Nothing of these windows reaches the site. Each stands on a version of its own, because somebody else saves before the next opens.
for (const [name, editor] of Object.entries(EDITORS)) for (const how of ['at the same time', 'one after the other']) {
  test(`Z. ${name}: three windows are open ${how} and close with unsaved words: the next one has the words of all`, async ({ page, context, browser, browserName, baseURL, problems }) => {
    // It opens an editor five times, which takes a slow computer most of the usual time.
    test.setTimeout(120_000);
    await join(page, browserName, 'administrator', 'Kari Baker');
    const { id, content } = await api(page, 'POST', `/content/${editor.type}`, { title: 'Our bakery', content: { root: editor.root() } });
    const other = await another(browser, browserName, baseURL);
    const fourth = (content.root[1].slots?.default[1] ?? content.root[3]).id;
    const places = ['First one', 'Second one', 'Third one'];
    const windows = [];
    const versions = [];
    for (const [index, place] of places.entries()) {
      const one = await context.newPage();
      // It hears nothing, and what it saves is lost.
      await one.route('**/*', (route) => (route.request().method() !== 'GET' || route.request().url().includes('/dashboard/live') ? route.abort() : route.fallback()));
      versions.push((await entryOf(other.page, id)).version);
      await editor.go(one, id);
      await one.bringToFront();
      await editor.write(one, place, ` own${index}q`);
      // The same text too, where each of them wrote.
      await editor.write(one, 'First one', ` same${index}q`);
      // A title that is on the screen is seen, and may be written over.
      if (how === 'one after the other' && index) await expect(titleOf(one)).toHaveValue(`Title ${index - 1}t`);
      await titleOf(one).fill(`Title ${index}t`);
      await expect.poll(async () => (await keptIn(one)).join('')).toContain(`Title ${index}t`);
      await expect.poll(async () => (await keptIn(one)).join('')).toContain(`same${index}q`);
      if (how === 'one after the other') await close(one);
      else windows.push(one);
      await expect.poll(() => context.pages().length).toBe(1 + windows.length);
      const { version } = await entryOf(other.page, id);
      await api(other.page, 'POST', `/entries/${id}/edits`, { version, edits: [{ do: 'replace_text', block: fourth, text: `Fourth one, Bea ${index}b` }] });
    }
    expect(new Set(versions).size).toBe(3);
    for (const one of windows) await close(one);
    await expect.poll(() => context.pages().length).toBe(1);
    const next = await context.newPage();
    await editor.go(next, id);
    const wanted = ['own0q', 'own1q', 'own2q', 'same0q', 'same1q', 'same2q', '2t', '2b', ...(how === 'one after the other' ? [] : ['0t', '1t'])];
    const missing = async () => {
      const entry = await entryOf(next, id);
      const says = `${await everything(next, editor)}\n${await titleOf(next).inputValue()}\n${entry.title}\n${JSON.stringify(entry.content.root)}`;
      return wanted.filter((word) => !says.includes(word));
    };
    await expect.poll(missing).toEqual([]);
    await isSaved(next);
    // What each wrote where nobody else did is on the page itself.
    await expect.poll(async () => { const root = await stored(next, id); return ['own1q', 'own2q', '2b'].filter((word) => !root.includes(word)); }).toEqual([]);
    // Loaded again with the messages unread, it's all there still.
    next.on('dialog', (dialog) => dialog.accept());
    await editor.go(next, id);
    await expect.poll(missing).toEqual([]);
    await other.context.close();
    quiet(problems);
  });
}

for (const [name, editor] of Object.entries(EDITORS)) {
  test(`U. ${name}: undo after two windows were joined takes back only what was written here`, async ({ page, context, browserName, problems }) => {
    const { id } = await open(page, browserName, editor);
    const second = await context.newPage();
    await editor.go(second, id);
    await context.setOffline(true);
    await page.bringToFront();
    await editor.write(page, 'Third one', ' of closed');
    await second.bringToFront();
    await editor.write(second, 'First one', ' of open');
    await second.waitForTimeout(700);
    await close(page);
    await expect.poll(() => context.pages().length).toBe(1);
    await context.setOffline(false);
    await second.evaluate(() => dispatchEvent(new Event('online')));
    await expect.poll(() => stored(second, id)).toContain('of closed');
    const undo = second.getByRole('button', { name: 'Undo', exact: true }).first();
    for (let time = 0; time < 12 && await undo.isEnabled(); time += 1) { await undo.click(); await second.waitForTimeout(100); }
    await isSaved(second);
    const all = await stored(second, id);
    expect(all).toContain('of closed');
    expect(all).not.toContain('of open');
    quiet(problems);
  });

  test(`V. ${name}: a window of 0.2.2 that is still open during an update, and closes, gives its words to the new one`, async ({ page, context, browserName, problems }) => {
    const { id } = await open(page, browserName, editor);
    const { title, slug, parent, fields, version, content } = await entryOf(page, id);
    const { fromStoredPage } = await import('../../resources/dashboard/editor/page.js');
    const base = { title, slug, parent, fields, page: fromStoredPage(content) };
    const mine = structuredClone(base);
    mine.title = 'Title of the old one';
    if (name === 'writing') mine.page.lines[0].text += ' of the old one';
    const old = await context.newPage();
    await old.goto('/dashboard');
    await old.evaluate(async ([id, kept]) => {
      const key = `componentor unsaved ${document.body.dataset.me} ${id} ${crypto.randomUUID()}`;
      await new Promise((has) => { navigator.locks.request(key, () => { has(); return new Promise(() => {}); }); });
      localStorage.setItem(key, JSON.stringify(kept));
    }, [id, { base, version, unanswered: null, mine }]);
    await page.bringToFront();
    await editor.write(page, 'Second one', ' of the new one');
    await isSaved(page);
    expect((await entryOf(page, id)).title).toBe('Our bakery');
    await old.close();
    await expect.poll(async () => (await entryOf(page, id)).title).toBe('Title of the old one');
    const all = await stored(page, id);
    if (name === 'writing') expect(all).toContain('First one of the old one');
    expect(all).toContain('of the new one');
    await isSaved(page);
    expect(await keptIn(page)).toEqual([]);
    quiet(problems);
  });

  test(`W. ${name}: a window that closes right after the last key has kept every word`, async ({ page, context, browserName, problems }) => {
    const { id } = await open(page, browserName, editor);
    const second = await context.newPage();
    await context.setOffline(true);
    await page.bringToFront();
    await editor.write(page, 'First one', ' the very last words');
    // In the builder, letters that are still on their way from the frame can be lost: a known limit, which "Q" in
    // editor-review-3.spec.js holds. This waits its way past it.
    await expect.poll(() => page.evaluate(() => JSON.stringify(document.querySelector('c-builder, c-editor').saver.now()))).toContain('the very last words');
    await close(page);
    await expect.poll(() => context.pages().length).toBe(1);
    await context.setOffline(false);
    await editor.go(second, id);
    await expect.poll(async () => `${await stored(second, id)}${await notices(second)}`).toContain('the very last words');
    quiet(problems);
  });

  test(`C2. ${name}: signed in again while a refused save is on its way: it goes by itself`, async ({ page, context, browserName, problems }) => {
    const { id } = await open(page, browserName, editor);
    const cookies = await context.cookies();
    let isRefused;
    const refused = new Promise((done) => { isRefused = done; });
    await page.route('**/edits', async (route) => {
      const answer = await route.fetch({ headers: { ...route.request().headers(), cookie: '' } });
      expect(answer.status()).toBe(401);
      isRefused();
      await new Promise((done) => { setTimeout(done, 1200); });
      await route.fulfill({ response: answer });
    }, { times: 1 });
    await editor.write(page, 'First one', ' goes on');
    await refused;
    await context.addCookies(cookies);
    // As live.js does it when another window says so.
    await page.evaluate(() => { document.dispatchEvent(new CustomEvent('signed-in', { detail: { isMe: true } })); document.dispatchEvent(new CustomEvent('reached')); });
    await expect.poll(() => stored(page, id), { timeout: 8000 }).toContain('goes on');
    quiet(problems);
  });
}

/** A text is taken away, two that write in it put it back, one right after the other. */
for (const [name, editor] of [['writing', EDITORS.writing]]) for (const [who, isSame] of [['the same person in another window', true], ['somebody else', false]]) {
  test(`X. ${name}: a text that was removed is put back by two, and what ${who} wrote in it is told when it's written over`, async ({ page, context, browser, browserName, baseURL, problems }) => {
    const { id } = await open(page, browserName, editor);
    const clerk = await another(browser, browserName, baseURL);
    const bea = isSame ? null : await another(browser, browserName, baseURL);
    const first = bea?.page ?? await context.newPage();
    await editor.go(first, id);
    const { content, version } = await entryOf(page, id);
    const texts = content.root.flatMap((one) => (one.type === 'core/paragraph' ? [one] : one.slots?.default ?? []));
    const { id: block } = texts.find(({ props }) => props.text === 'First one');
    // Saves of both wait until we let them go, as with a slow connection.
    const hold = async (page) => {
      const waiting = [];
      let isOpen = false;
      await page.route('**/edits', async (route) => { if (!isOpen) await new Promise((go) => { waiting.push(go); }); await route.continue().catch(() => {}); });
      return { count: () => waiting.length, one: () => waiting.shift()?.(), open: () => { isOpen = true; waiting.splice(0).forEach((go) => go()); } };
    };
    const [mine, theirs] = [await hold(page), await hold(first)];
    const answers = [];
    page.on('response', async (answer) => { if (/edits$/.test(answer.url())) answers.push(`${answer.request().postData()} -> ${answer.status()} ${JSON.stringify((await answer.json().catch(() => ({}))).overwritten)}`); });
    await first.bringToFront();
    await editor.write(first, 'First one', ' of the other');
    await page.bringToFront();
    await editor.write(page, 'First one', ' of this one');
    await expect.poll(() => [mine.count(), theirs.count()]).toEqual([1, 1]);
    await api(clerk.page, 'POST', `/entries/${id}/edits`, { version, edits: [{ do: 'remove', block }] });
    // Both hear that it's gone, and want to put it back. The first save of this one is ready before the other one's is done.
    mine.one();
    await expect.poll(() => mine.count(), { timeout: 10_000 }).toBe(1);
    theirs.open();
    await expect.poll(() => stored(first, id), { timeout: 10_000 }).toContain('of the other');
    mine.open();
    await expect.poll(() => stored(page, id), { timeout: 10_000 }).toContain('of this one');
    await isSaved(page);
    await page.waitForTimeout(500);
    const all = `${await stored(page, id)}\n${await everything(page, editor)}\n${await everything(first, editor)}`;
    expect(all.includes('of the other'), `${answers.join('\n')}\n${all}`).toBe(true);
    await clerk.context.close();
    await bea?.context.close();
    problems.splice(0, Infinity, ...problems.filter((text) => !/40[09]|422/.test(text)));
    quiet(problems);
  });
}

/** In the builder the words wait beside the page, and somebody puts them back. */
for (const isAtOnce of [false, true]) test(`X. builder: a text that was removed is put back by two${isAtOnce ? ' at the same time' : ', one after the other'}, and nobody's words go without a word`, async ({ page, context, browser, browserName, baseURL, problems }) => {
  const editor = EDITORS.builder;
  const { id, content } = await open(page, browserName, editor);
  const [clerk, bea] = [await another(browser, browserName, baseURL), await another(browser, browserName, baseURL)];
  await editor.go(bea.page, id);
  const answers = [];
  for (const one of [page, bea.page]) one.on('response', async (answer) => { if (/edits$/.test(answer.url())) answers.push(`${one === page ? 'this' : 'other'} ${answer.request().postData()} -> ${answer.status()} ${JSON.stringify((await answer.json().catch(() => ({}))).overwritten)}`); });
  let isHeld = true;
  const waiting = [];
  for (const one of [page, bea.page]) await one.route('**/edits', async (route) => { if (isHeld) await new Promise((go) => { waiting.push(go); }); await route.continue().catch(() => {}); });
  await editor.write(bea.page, 'First one', ' of the other');
  await editor.write(page, 'First one', ' of this one');
  const { version } = await entryOf(clerk.page, id);
  await api(clerk.page, 'POST', `/entries/${id}/edits`, { version, edits: [{ do: 'remove', block: content.root[0].slots.default[0].id }] });
  isHeld = false;
  waiting.splice(0).forEach((go) => go());
  const back = (one) => one.getByRole('button', { name: 'Put it back' });
  await expect(back(page)).toBeVisible({ timeout: 10_000 });
  await expect(back(bea.page)).toBeVisible({ timeout: 10_000 });
  if (isAtOnce) await Promise.all([page, bea.page].map((one) => back(one).evaluate((button) => button.click())));
  else {
    await back(bea.page).click();
    await expect.poll(() => stored(page, id)).toContain('of the other');
    await page.waitForTimeout(1000);
    if (await back(page).count()) await back(page).click();
  }
  await page.waitForTimeout(3000);
  const all = `${await stored(page, id)}\n${await everything(page, editor)}\n${await everything(bea.page, editor)}`;
  for (const words of ['of the other', 'of this one']) expect.soft(all.includes(words), `${words}\n${answers.join('\n')}\n${all}`).toBe(true);
  await clerk.context.close();
  await bea.context.close();
  quiet(problems);
});

for (const [name, editor] of Object.entries(EDITORS)) {
  test(`Y. ${name}: a save is stored and its answer lost, they write on, and close: the next window goes on with all of it`, async ({ page, context, browserName, problems }) => {
    const { id } = await open(page, browserName, editor);
    let isStored = false;
    // The site does the first one, and nothing is heard from it, or reaches it, after that.
    await page.route('**/edits', async (route) => {
      if (!isStored) isStored = (await route.fetch({ headers: { ...await route.request().allHeaders(), 'sec-fetch-site': 'same-origin' } })).ok();
      await route.abort();
    });
    await editor.write(page, 'First one', ' and');
    await expect.poll(() => isStored).toBe(true);
    await page.keyboard.type(' more words');
    await expect.poll(() => keptIn(page).then((all) => all.map((kept) => JSON.stringify(JSON.parse(kept).mine.page)).join())).toContain('more words');
    const next = await context.newPage();
    await close(page);
    await expect.poll(() => context.pages().length).toBe(1);
    await editor.go(next, id);
    await isSaved(next);
    await expect.poll(() => stored(next, id)).toContain('First one and more words');
    expect(await editor.screen(next)).toContain('First one and more words');
    expect(await notices(next)).not.toContain('more words');
    quiet(problems);
  });
}

test('G. somebody who leaves by a link while they carry something comes there, and what they wrote is stored', async ({ page, browserName, problems }) => {
  const { id } = await open(page, browserName, EDITORS.builder);
  await page.route('**/edits', async (route) => { await new Promise((done) => { setTimeout(done, 1500); }); await route.continue().catch(() => {}); });
  await titleOf(page).fill('One');
  await page.waitForTimeout(100);
  await titleOf(page).fill('One two');
  const canvas = page.frameLocator('.build-frame');
  await canvas.locator('p[data-block]').first().click();
  await canvas.getByRole('toolbar').getByRole('button').first().focus();
  await page.keyboard.press('Enter');
  await expect(page.locator('.build-ghost')).toHaveCount(1);
  let isAsked = false;
  page.on('dialog', (dialog) => { isAsked = true; return dialog.accept(); });
  await page.locator('a[data-after-save]').first().click({ noWaitAfter: true });
  await expect.poll(() => new URL(page.url()).pathname, { timeout: 15_000 }).not.toMatch(/build$/);
  expect(isAsked).toBe(false);
  expect((await entryOf(page, id)).title).toBe('One two');
  quiet(problems);
});

test('H. a name for a thing in the outline that is being written when the page closes is asked about, or stored', async ({ page, browserName }) => {
  const { id } = await open(page, browserName, EDITORS.builder);
  await page.locator('#build-tab-tree').click();
  await page.getByRole('tree').getByRole('treeitem').first().click();
  await page.keyboard.press('F2');
  await page.keyboard.type('Opening hours');
  let isAsked = false;
  page.on('dialog', (dialog) => { isAsked = true; return dialog.accept(); });
  await page.reload();
  await expect.poll(async () => JSON.stringify(await entryOf(page, id)), `asked: ${isAsked}`).toContain('Opening hours');
});

// What the released 0.2.2 keeps, made by its own code: every kind of page that somebody can write there.
test('I. whatever 0.2.2 kept is read as it was', async () => {
  const old = mkdtempSync(join_(tmpdir(), 'editor-022-'));
  try {
    for (const name of ['page', 'text', 'actions', 'changes', 'saver']) writeFileSync(join_(old, `${name}.mjs`), readFileSync(new URL(`./released/0.2.2/${name}.js`, import.meta.url), 'utf8').replace(/from '\.\/(\w+)\.js'/g, "from './$1.mjs'"));
    const [was, before] = await Promise.all([import(join_(old, 'page.mjs')), import(join_(old, 'saver.mjs'))]);
    const [{ Kept }, { LINES }, { blank, dice, step }] = await Promise.all([import('../../resources/dashboard/editor/kept.js'), import('../../resources/dashboard/editor/saver.js'), import('./writing.js')]);
    const storage = new Map();
    globalThis.localStorage = { getItem: (key) => storage.get(key) ?? null, setItem: (key, value) => storage.set(key, value), removeItem: (key) => storage.delete(key) };
    const kept = new Kept({ me: 'me', entry: 'entry', window: 'window', model: LINES });
    const PAGES = { from: (content) => content, stored: (page) => page };
    const forPages = new Kept({ me: 'me', entry: 'entry', window: 'other', model: PAGES });
    const wrong = [];
    let count = 0;
    for (let seed = 1; seed <= 300; seed += 1) {
      const random = dice(seed);
      let page = blank();
      for (let time = 0; time < 12; time += 1) page = step(page, random)?.page ?? page;
      // An element that it didn't know stays in the page as a line.
      const stored = was.toStoredPage(was.finished(page));
      stored.root.push({ id: `raw${seed}`.padEnd(10, 'a'), type: 'core/section', version: 1, props: { width: 'wide' }, slots: { default: [{ id: `in${seed}`.padEnd(10, 'b'), type: 'core/paragraph', version: 1, props: { text: 'Inside' } }] } });
      const mine = before.entryFrom({ title: 'Title', slug: 'title', parent: null, fields: { excerpt: 'Short' }, content: stored });
      storage.set('key', JSON.stringify({ base: mine, version: '1.2', unanswered: seed % 2 ? mine : null, mine }));
      for (const [who, model] of [[kept, LINES], [forPages, PAGES]]) {
        const read = who.read('key');
        count += 1;
        const now = read.kept && JSON.stringify(model.stored(read.kept.mine.page));
        if (now !== JSON.stringify(was.toStoredPage(mine.page))) wrong.push([seed, read.words ?? now]);
      }
    }
    expect(count).toBe(600);
    expect(wrong.slice(0, 2)).toEqual([]);
  } finally {
    delete globalThis.localStorage;
    rmSync(old, { recursive: true, force: true });
  }
});

// ---- Anything. `SEEDS4=1-50` makes as many as one likes.
const SEEDS = (process.env.SEEDS4 ?? '1-3').split(',').flatMap((some) => {
  const [first, last = first] = some.split('-').map(Number);
  return Array.from({ length: last - first + 1 }, (_, index) => first + index);
});
const spoil = (page, bad) => page.evaluate((bad) => {
  window.whole ??= window.fetch;
  let at = 0;
  const wait = (time) => new Promise((done) => { setTimeout(done, time); });
  window.fetch = async (address, more) => {
    const how = /\/edits$/.test(String(address)) && bad.length ? bad[at++ % bad.length] : 'ok';
    if (how === 'cut') throw new TypeError('cut');
    if (how === 'late') { setTimeout(() => window.whole(address, { ...more, keepalive: false }).catch(() => {}), 1200); throw new TypeError('lost'); }
    if (how === 'twice') window.whole(address, { ...more, keepalive: false }).catch(() => {});
    if (how === 'busy') return new Response('<h1>Bad gateway</h1>', { status: 502 });
    const answer = await window.whole(address, more);
    if (how === 'slow') await wait(700);
    if (how === 'lost') throw new TypeError('lost');
    if (how === 'broken') return new Response('{"error":{"code":"failed","message":"no"}}', { status: 500 });
    return answer;
  };
}, bad);
for (const [name, editor] of Object.entries(EDITORS)) {
  for (const seed of SEEDS) {
    test(`R${seed}. ${name}: three windows of one person and one of another do anything in the same texts`, async ({ page, context, browser, browserName, baseURL, problems }) => {
      test.setTimeout(240_000);
      let number = seed * 15_485_863 + 11;
      const roll = (to) => { number = (number * 1103515245 + 12345) % 2147483648; return Math.floor(number / 65536) % to; };
      const { id } = await open(page, browserName, editor);
      const other = await another(browser, browserName, baseURL);
      await editor.go(other.page, id);
      const log = [];
      const people = [{ name: 'ann', page, context }, { name: 'eva', page: await context.newPage(), context }, { name: 'ida', page: await context.newPage(), context }, { name: 'bea', page: other.page, context: other.context }];
      await editor.go(people[1].page, id);
      await editor.go(people[2].page, id);
      const listen = (who) => {
        who.page.on('dialog', (dialog) => dialog.accept().catch(() => {}));
        who.page.on('pageerror', (error) => /cut|lost/.test(error.message) || log.push(`  ERROR ${who.name} ${error.stack}`));
      };
      people.forEach(listen);
      const clerk = await another(browser, browserName, baseURL);
      const words = new Map();
      const known = new Set();
      const lines = (one) => (name === 'builder' ? one.page.frameLocator('.build-frame').locator('p[data-block]') : one.page.locator('[data-text] p[data-block]'));
      const kinds = ['ok', 'cut', 'late', 'twice', 'busy', 'slow', 'lost', 'broken'];
      let isBad = false;
      const bad = async (who) => spoil(who.page, isBad ? Array.from({ length: 6 }, () => kinds[roll(8)]) : []);
      const told = async () => { for (const one of people) if (!one.isGone) { const says = await notices(one.page); for (const word of words.keys()) if (says.includes(word) && words.get(word)) known.add(word); } };
      for (let step = 0; step < 26; step += 1) {
        const who = people[roll(4)];
        const what = roll(14);
        const word = `${who.name}${step}q`;
        if (who.isGone) {
          if (who.isOff) continue;
          who.page = await who.context.newPage();
          listen(who);
          await editor.go(who.page, id);
          await bad(who);
          who.isGone = false;
          log.push(`${step} ${who.name} opens a window`);
          continue;
        }
        await who.page.bringToFront();
        if (what <= 6) {
          const all = await lines(who);
          const count = await all.count();
          let block = null;
          for (let time = 0; time < 6 && !block && count; time += 1) {
            const found = await all.nth(roll(count)).getAttribute('data-block', { timeout: 800 }).catch(() => null);
            if (found) block = found;
          }
          if (!block) continue;
          const line = name === 'builder' ? who.page.frameLocator('.build-frame').locator(`[data-block="${block}"]`) : who.page.locator(`[data-text] [data-block="${block}"]`);
          await line[name === 'builder' ? 'dblclick' : 'click']({ timeout: 1500 }).catch(() => {});
          await who.page.keyboard.press(END);
          if (what > 4) await who.page.keyboard.press('Enter');
          await who.page.keyboard.type(` ${word}`);
          if ((await everything(who.page, editor)).includes(word)) words.set(word, who.name);
          log.push(`${step} ${who.name} writes in ${block}${what > 4 ? ' after Enter' : ''}${who.isOff ? ' offline' : ''}${isBad ? ' badly' : ''}`);
        } else if (what === 7) {
          const isOff = !who.isOff;
          for (const one of people) if (one.context === who.context) one.isOff = isOff;
          await who.context.setOffline(isOff);
          log.push(`${step} ${who.name} offline: ${isOff}`);
        } else if (what === 8) {
          isBad = !isBad;
          for (const one of people) if (!one.isGone) await bad(one);
          log.push(`${step} bad: ${isBad}`);
        } else if (what === 9 && people.filter(({ isGone }) => !isGone).length > 1) {
          await told();
          who.isGone = true;
          const gone = who.page;
          await gone.close({ runBeforeUnload: true });
          await expect.poll(() => gone.isClosed()).toBe(true);
          log.push(`${step} ${who.name} closes the window`);
        } else if (what === 10) {
          const { version, content } = await entryOf(clerk.page, id);
          const texts = content.root.flatMap((one) => [one, ...(one.slots?.default ?? [])]).filter(({ type }) => type === 'core/paragraph');
          const one = texts[roll(texts.length || 1)];
          if (!one) continue;
          const edit = roll(3) ? { do: 'replace_text', block: one.id, text: `${one.props.text ?? ''} tool${step}q`, marks: one.props.marks ?? [] } : { do: 'remove', block: one.id };
          const isDone = await api(clerk.page, 'POST', `/entries/${id}/edits`, { version, edits: [edit] }).catch(() => null);
          if (!isDone) continue;
          // What a tool writes over is said in its answer.
          for (const word of words.keys()) if (JSON.stringify(isDone.overwritten).includes(word)) known.add(word);
          if (edit.do === 'remove') for (const word of words.keys()) { if ((one.props.text ?? '').includes(word)) known.add(word); }
          else words.set(`tool${step}q`, 'tool');
          log.push(`${step} tool ${JSON.stringify(edit)}`);
        } else if (what === 11) {
          await who.page.reload().catch(() => {});
          if (who.isOff) {
            // The browser shows a page of its own about that, a moment later, and Firefox's loads this one again by itself when the
            // line is back. So once it's there, it goes away again. Not sooner: Chromium would ask once more whether to leave the
            // editor, which is just going, and then nobody can answer that, and the window never goes anywhere again. WebKit has no
            // such page, and leaves the editor where it is.
            if (browserName !== 'webkit') await expect(who.page.locator('c-builder, c-editor')).toHaveCount(0);
            await who.page.goto('about:blank');
            await who.context.setOffline(false);
            for (const one of people) if (one.context === who.context) one.isOff = false;
            await editor.go(who.page, id);
          } else await who.page.waitForSelector(name === 'builder' ? 'c-builder[data-ready]' : 'c-editor[data-ready]', { state: 'attached' });
          await bad(who);
          log.push(`${step} ${who.name} reloads`);
        }
        if (what === 12) {
          const before = await everything(who.page, editor);
          await who.page.getByRole('button', { name: 'Undo', exact: true }).first().click({ timeout: 700 }).catch(() => {});
          await who.page.waitForTimeout(150);
          const after = await everything(who.page, editor);
          // Only one's own can be taken back.
          for (const [one, writer] of words) if (writer === who.name && before.includes(one) && !after.includes(one)) known.add(one);
          log.push(`${step} ${who.name} takes back`);
        } else if (what === 13) {
          // In one step, or what somebody else wrote could come onto the screen in between, and be written over without being known.
          const was = await titleOf(who.page).evaluate((field, title) => {
            const { value } = field;
            field.focus();
            field.select();
            document.execCommand('insertText', false, title);
            return value;
          }, `Title ${word}`);
          for (const one of words.keys()) if (was.includes(one)) known.add(one);
          words.set(word, who.name);
          log.push(`${step} ${who.name} changes the title from ${was}${who.isOff ? ' offline' : ''}`);
        }
        await who.page.waitForTimeout([0, 40, 500][roll(3)]).catch(() => {});
        await told();
      }
      isBad = false;
      for (const context of new Set(people.map((one) => one.context))) await context.setOffline(false);
      for (const who of people) {
        if (who.isGone) { who.page = await who.context.newPage(); listen(who); await editor.go(who.page, id); } else await bad(who);
      }
      for (const who of [...people, ...people]) {
        await who.page.bringToFront();
        await who.page.evaluate(() => dispatchEvent(new Event('online')));
        await expect(state(who.page), log.join('\n')).toHaveAttribute('data-save', /saved/, { timeout: 40_000 });
        await who.page.waitForTimeout(500);
      }
      await told();
      const { title, content } = await entryOf(clerk.page, id);
      const last = `${JSON.stringify(content.root)}`;
      const all = [last, title];
      for (const who of people) all.push(await everything(who.page, editor));
      const lost = [...words.keys()].filter((word) => !known.has(word) && !all.some((says) => says.includes(word)));
      const double = [...words.keys()].filter((word) => last.split(word).length > 2);
      quiet(problems);
      problems.splice(0);
      const story = `${log.join('\n')}\n${title}\n${last}`;
      expect.soft(log.filter((line) => line.includes('ERROR')), story).toEqual([]);
      expect.soft(double, `stored twice\n${story}`).toEqual([]);
      expect(lost, `lost or broken in silence\n${story}`).toEqual([]);
      const texts = (root) => root.flatMap((one) => (one.type === 'core/paragraph' ? [(one.props.text ?? '').trim()] : texts(one.slots?.default ?? [])));
      for (const who of people) await expect.poll(async () => (await (await lines(who)).allTextContents()).map((words) => words.trim()), { message: `${who.name}'s screen is what is stored\n${story}`, timeout: 8000 }).toEqual(texts(JSON.parse(last)));
      await other.context.close();
      await clerk.context.close();
      problems.splice(0);
    });
  }
}

// ---- What the reviewer saw from reading only.

test('I. something goes wrong while the words of a closed window are brought back: they are told, and nothing of what others did is undone', async ({ page, context, browser, browserName, baseURL, problems }) => {
  const { id, content } = await open(page, browserName, EDITORS.builder);
  const second = await context.newPage();
  await EDITORS.builder.go(second, id);
  const bea = await another(browser, browserName, baseURL);
  // Nothing of the first window gets through.
  await page.route('**/edits', (route) => route.abort());
  await page.bringToFront();
  await EDITORS.builder.write(page, 'First one', ' of the closed one');
  await expect(state(page)).toHaveAttribute('data-save', 'no-answer');
  await expect.poll(async () => (await keptIn(page)).join('')).toContain('of the closed one');
  await api(bea.page, 'POST', `/entries/${id}/edits`, { version: (await entryOf(bea.page, id)).version, edits: [{ do: 'replace_text', block: content.root[0].slots.default[1].id, text: 'Second one of Bea' }] });
  // Right after the site has answered, and before anything of it is on the screen.
  await second.evaluate(() => {
    const { saver } = document.querySelector('c-builder');
    const { bring } = saver;
    saver.bring = (...all) => {
      const { show } = saver;
      saver.show = () => { window.isBroken = true; saver.show = show; throw new Error('Something is wrong.'); };
      return bring.apply(saver, all);
    };
  });
  await close(page);
  await expect.poll(() => second.evaluate(() => Boolean(window.isBroken))).toBe(true);
  await isSaved(second);
  await expect.poll(() => EDITORS.builder.screen(second)).toContain('Second one of Bea');
  await titleOf(second).fill('Goes on');
  await expect.poll(async () => (await entryOf(second, id)).title).toBe('Goes on');
  expect(await stored(second, id)).toContain('Second one of Bea');
  expect(`${await EDITORS.builder.screen(second)}${await notices(second)}`).toContain('of the closed one');
  await bea.context.close();
  quiet(problems);
});

for (const what of ['pasted', 'split']) test(`J. somebody else takes a text away right before something is ${what} in it: the words are told`, async ({ page, browserName, problems }) => {
  const { id, content } = await open(page, browserName, EDITORS.builder);
  const block = content.root[0].slots.default[0].id;
  await page.evaluate(([what, block]) => {
    const it = document.querySelector('c-builder');
    it.book.edit([{ do: 'remove', block }], { about: [block], by: 'remove' });
    // What the frame sends when it hasn't heard that yet.
    if (what === 'pasted') it.pasteInText({ id: block, from: 9, to: 9, html: '<h2>Pasted heading</h2>', text: 'Pasted heading' });
    else it.split({ from: { id: block, text: 'First one and', marks: [] }, after: block, blocks: [{ id: 'aaaaaaaaaa', type: 'core/paragraph', text: 'on a new line', marks: [] }], gone: [], number: 1 });
  }, [what, block]);
  const says = await notices(page);
  for (const words of what === 'pasted' ? ['Pasted heading'] : ['First one and', 'on a new line']) expect(says).toContain(words);
  quiet(problems);
});

test('K. a heading that is pasted instead of chosen words takes their place, also at the end of a text', async ({ page, browserName, problems }) => {
  const { id, content } = await open(page, browserName, EDITORS.builder);
  const block = content.root[0].slots.default[0].id;
  await page.evaluate((block) => document.querySelector('c-builder').pasteInText({ id: block, from: 5, to: 9, html: '<h2>Pasted heading</h2><p>More</p>', text: 'Pasted heading' }), block);
  await expect.poll(() => stored(page, id)).toContain('Pasted heading');
  const all = await stored(page, id);
  expect(all).toContain('"First"');
  expect(all).not.toContain('First one');
  quiet(problems);
});

test('L. words are put back where somebody else has put theirs already, and shows them: what is written over is told', async ({ page, browser, browserName, baseURL, problems }) => {
  const editor = EDITORS.builder;
  const { id, content } = await open(page, browserName, editor);
  const block = content.root[0].slots.default[0].id;
  const clerk = await another(browser, browserName, baseURL);
  const does = async (edits) => api(clerk.page, 'POST', `/entries/${id}/edits`, { version: (await entryOf(clerk.page, id)).version, edits });
  await page.route('**/edits', (route) => route.abort());
  await editor.write(page, 'First one', ' of this one');
  await does([{ do: 'remove', block }]);
  await page.unroute('**/edits');
  await page.evaluate(() => dispatchEvent(new Event('online')));
  const back = page.getByRole('button', { name: 'Put it back' });
  await expect(back).toBeVisible();
  await does([{ do: 'insert', at: { start_of: content.root[0].id }, block: { id: block, type: 'core/paragraph', props: { text: 'First one of the other' } } }]);
  await expect.poll(() => editor.screen(page)).toContain('of the other');
  await back.click();
  await expect.poll(() => stored(page, id)).toContain('of this one');
  await isSaved(page);
  expect(`${await stored(page, id)}${await notices(page)}`).toContain('of the other');
  await clerk.context.close();
  quiet(problems);
});
