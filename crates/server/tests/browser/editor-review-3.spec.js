// The third look by a reviewer who didn't build the editor (record 0005, step 4). What fails here is a finding, and each test says
// what should happen: what somebody wrote is stored, or it's told, and nothing is stored that nobody wrote.
import { writeFileSync } from 'node:fs';
import { api, build, element, go, on } from './building.js';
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
const tool = async (page, id, make) => {
  const entry = await entryOf(page, id);
  return api(page, 'POST', `/entries/${id}/edits`, { version: entry.version, edits: make(entry.content.root) });
};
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
      await this.line(page, words).click();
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

/** What somebody writes in the frame comes to the page as messages, and the window can close before the last of them: a known limit
 * (record 0005). No more than that may go: what the page had is there, and of what was on its way, at most the end is missing. */
for (const [when, isDeaf] of [['at once', false], ['before any of the last letters arrive', true]]) {
  test(`Q. the builder's window closes ${when}: only the end of the last letters can be missing`, async ({ page, context, browserName, problems }) => {
    const editor = EDITORS.builder;
    // Before the page's own scripts, so that it can keep messages from them.
    await page.addInitScript(() => addEventListener('message', (event) => window.isDeaf && event.stopImmediatePropagation()));
    const { id } = await open(page, browserName, editor);
    const second = await context.newPage();
    await editor.go(second, id);
    await context.setOffline(true);
    await page.bringToFront();
    await editor.write(page, 'First one', ' and early words');
    await expect.poll(() => page.evaluate(() => JSON.stringify(document.querySelector('c-builder').saver.now()))).toContain('early words');
    if (isDeaf) await page.evaluate(() => { window.isDeaf = true; });
    const late = ' then the last';
    await page.keyboard.type(late);
    await close(page);
    await expect.poll(() => page.isClosed()).toBe(true);
    await second.bringToFront();
    await context.setOffline(false);
    await second.evaluate(() => dispatchEvent(new Event('online')));
    await expect.poll(() => stored(second, id)).toContain('early words');
    await isSaved(second);
    const { text: words } = (await entryOf(second, id)).content.root[0].slots.default[0].props;
    const whole = `First one and early words${late}`;
    expect(whole.startsWith(words), `"${words}" is the beginning of "${whole}"`).toBe(true);
    if (isDeaf) expect(words).toBe('First one and early words');
    quiet(problems);
  });
}

for (const [name, editor] of Object.entries(EDITORS)) {
  test.describe(name, () => {
    test('A. a window that closes gives its words to one that has other words for the same text, unsaved: both are there or told', async ({ page, context, browserName, problems }) => {
      const { id } = await open(page, browserName, editor);
      const second = await context.newPage();
      await editor.go(second, id);
      await context.setOffline(true);
      await second.bringToFront();
      await editor.write(second, 'First one', ' window two');
      await page.bringToFront();
      await editor.write(page, 'First one', ' window one');
      // In the builder, letters come from a frame of their own, and those still on their way when the window closes are lost: a
      // known limit (record 0005), which this test waits its way past. "Q" below holds how much can go.
      await expect.poll(() => page.evaluate(() => JSON.stringify(document.querySelector('c-builder, c-editor').saver.now()))).toContain('window one');
      await close(page);
      await expect.poll(() => page.isClosed()).toBe(true);
      await second.bringToFront();
      await second.waitForTimeout(1500);
      const between = await everything(second, editor);
      await context.setOffline(false);
      await second.evaluate(() => dispatchEvent(new Event('online')));
      await isSaved(second);
      await second.waitForTimeout(1000);
      const all = `${await stored(second, id)}${await everything(second, editor)}`;
      expect.soft(between, 'while there is no connection').toContain('window two');
      expect.soft(all).toContain('window one');
      expect.soft(all).toContain('window two');
      quiet(problems);
    });

    test('B. a title that somebody puts back, after somebody else changed it, is stored', async ({ page, browserName, browser, baseURL, problems }) => {
      const { id } = await open(page, browserName, editor);
      const other = await another(browser, browserName, baseURL);
      // Somebody else renames it right before my save arrives.
      let isFirst = true;
      await page.route('**/edits', async (route) => {
        if (isFirst) {
          isFirst = false;
          await api(other.page, 'POST', `/entries/${id}/edits`, { version: (await entryOf(other.page, id)).version, edits: [{ do: 'set_title', title: 'Their bakery' }] });
        }
        await route.continue();
      });
      await editor.write(page, 'First one', '!');
      const title = titleOf(page);
      await expect(title).toHaveValue('Their bakery');
      await isSaved(page);
      await title.fill('Our bakery');
      await page.waitForTimeout(1500);
      await isSaved(page);
      await expect(title).toHaveValue('Our bakery');
      expect((await entryOf(page, id)).title).toBe('Our bakery');
      await other.context.close();
      quiet(problems);
    });

    test('C. a title that ends with a space takes nothing from somebody who changes it later', async ({ page, browserName, browser, baseURL, problems }) => {
      const { id } = await open(page, browserName, editor);
      const other = await another(browser, browserName, baseURL);
      await titleOf(page).fill('My bakery ');
      await expect.poll(async () => (await entryOf(other.page, id)).title.trim()).toBe('My bakery');
      await isSaved(page);
      await page.waitForTimeout(500);
      await api(other.page, 'POST', `/entries/${id}/edits`, { version: (await entryOf(other.page, id)).version, edits: [{ do: 'set_title', title: 'Their bakery' }] });
      await page.waitForTimeout(2500);
      expect((await entryOf(other.page, id)).title).toBe('Their bakery');
      await other.context.close();
      quiet(problems);
    });

    for (const [script, letter] of [['Japanese', 'あ'], ['Cyrillic', 'я'], ['Latin', 'a']]) {
      test(`D. a long text in ${script} is saved`, async ({ page, browserName, problems }) => {
        const { id } = await open(page, browserName, editor, { content: { root: editor === EDITORS.builder ? [section(text('First one'), text(letter.repeat(20_000)))] : [text('First one'), text(letter.repeat(20_000))] } });
        const line = editor.line(page, letter.repeat(10));
        await line[name === 'builder' ? 'dblclick' : 'click']({ position: { x: 5, y: 8 } });
        await page.keyboard.type('begins ');
        // How long it takes is up to the machine. Once it says that all is saved, it is.
        const now = async () => ({ says: await state(page).getAttribute('data-save'), isThere: /begins|gins /.test(await stored(page, id)) });
        await expect.poll(now, { timeout: 45_000 }).toEqual({ says: 'saved', isThere: true });
        quiet(problems);
      });
    }

    test('E. when the browser has no room, nobody is told that the words are kept in it', async ({ page, context, browserName, problems }) => {
      await open(page, browserName, editor);
      await page.evaluate(() => {
        // As full as it gets.
        for (let size = 1 << 20; size >= 1; size = Math.floor(size / 2)) for (let index = 0; ; index += 1) try { localStorage.setItem(`full ${size} ${index}`, 'x'.repeat(size)); } catch { break; }
      });
      await context.setOffline(true);
      await editor.write(page, 'First one', ' my words');
      await expect(state(page)).toHaveAttribute('data-save', /offline|no-answer/);
      await page.waitForTimeout(500);
      const kept = await page.evaluate(() => Object.keys(localStorage).some((key) => /^componentor (kept|unsaved) /.test(key) && localStorage.getItem(key).includes('my words')));
      const says = await page.evaluate(() => [...document.querySelectorAll('[data-problem-saving]:not([hidden]), [data-notice="saving"]')].map((one) => one.textContent.replace(/\s+/g, ' ')).join());
      expect(kept).toBe(false);
      expect(says).not.toMatch(/are kept|kept in this browser|is kept|saved in this browser/i);
      quiet(problems);
    });

    test('F. half a character in a text doesn’t stop everything from being saved', async ({ page, browserName, problems }) => {
      const { id } = await open(page, browserName, editor);
      await titleOf(page).evaluate((field) => { field.focus(); field.value = 'Our bakery \ud83d'; field.dispatchEvent(new InputEvent('input', { bubbles: true })); });
      await page.waitForTimeout(1500);
      await titleOf(page).fill('Our bakery now');
      await editor.write(page, 'First one', ' and more');
      await page.waitForTimeout(2500);
      expect(await stored(page, id), `it says ${await state(page).getAttribute('data-save')}`).toContain('and more');
      quiet(problems);
    });
  });
}

/** What another window has left in this browser, as `make` makes it from the entry. */
const leave = (page, entry, what, window = crypto.randomUUID()) => page.evaluate(async ([entry, what, window]) => {
  const me = JSON.parse(document.querySelector('c-editor, c-builder').querySelector('[type="application/json"]').textContent).me;
  localStorage.setItem(`componentor unsaved ${me} ${entry} ${window}`, typeof what === 'string' ? what : JSON.stringify(what));
}, [entry, what, window]);
const keptIn = (page) => page.evaluate(() => Object.entries(localStorage).filter(([key]) => /^componentor (kept|unsaved) /.test(key)).map(([, value]) => value));
/** The entry as the text editor kept it until 0.3. */
const before04 = ({ title, slug, parent = null, fields, content, version }, words) => {
  const lines = content.root.flatMap(({ id, type, props, slots, ...more }) => (type === 'core/paragraph' ? [{ type: 'paragraph', quote: null, lists: [], id, text: props.text, marks: [] }]
    : [{ id, type: 'raw', text: '', marks: [], quote: null, lists: [], raw: { id, type, props, slots, ...more } }]));
  const base = { title, slug, parent, fields, page: { lines, ordered: {} } };
  const [first, ...rest] = lines;
  return { base, version, mine: { ...base, title: `${title} of mine`, page: { lines: [{ ...first, text: `${first.text}${words}` }, ...rest], ordered: {} } } };
};

for (const [name, editor] of Object.entries(EDITORS)) {
  test(`G. ${name}: what an earlier version kept is there, and what comes after it is saved`, async ({ page, context, browserName, problems }) => {
    const { id } = await open(page, browserName, editor, { content: { root: [text('First one'), text('Second one')] } });
    await leave(page, id, before04(await entryOf(page, id), ' my words'));
    const second = await context.newPage();
    await editor.go(second, id);
    await expect.poll(() => stored(second, id)).toContain('First one my words');
    expect((await entryOf(second, id)).title).toBe('Our bakery of mine');
    await editor.write(second, 'Second one', ' goes on');
    await expect.poll(() => stored(second, id)).toContain('goes on');
    await isSaved(second);
    await expect.poll(() => keptIn(second)).toEqual([]);
    quiet(problems);
  });

  for (const [what, make, shown] of [
    ['is cut off', () => '{"format":2,"mine":{"title":"Cut","page":{"root":[{"id":"abcdefghij","props":{"text":"my \\"old\\" words"', 'my "old" words'],
    ['is of a later version', (entry) => ({ format: 99, mine: { ...entry, page: { rows: [{ text: 'my old words' }] } } }), 'my old words'],
    ['makes no sense', (entry) => ({ format: 2, base: { ...entry, page: entry.content }, mine: { ...entry, page: { root: [{ id: 5, props: { text: 'my old words' } }, null] } } }), 'my old words'],
    ['is no JSON', () => 'my old words', 'my old words'],
  ]) {
    test(`G. ${name}: something kept that ${what} stops nothing, and is shown until somebody lets it go`, async ({ page, context, browserName, problems }) => {
      const { id } = await open(page, browserName, editor);
      await leave(page, id, make(await entryOf(page, id)));
      const second = await context.newPage();
      await editor.go(second, id);
      const notice = second.locator('[data-notices] .notice', { hasText: 'Something you wrote before isn’t here' });
      await expect(notice).toHaveCount(1);
      await expect(notice.locator('blockquote')).toContainText(shown);
      await editor.write(second, 'Second one', ' goes on');
      await expect.poll(() => stored(second, id)).toContain('goes on');
      await isSaved(second);
      // Not read yet, so it's there the next time too.
      await second.reload();
      await expect(notice).toHaveCount(1);
      await notice.getByRole('button', { name: 'Close' }).click();
      await expect(notice).toHaveCount(0);
      await expect.poll(() => keptIn(second)).toEqual([]);
      expect(await stored(second, id)).not.toContain('my old');
      quiet(problems);
      problems.splice(0);
    });
  }
}

test('G. words that the builder kept beside the page are shown in the writing editor, which has no place for them', async ({ page, context, browserName, problems }) => {
  const { id } = await open(page, browserName, EDITORS.writing);
  const { title, slug, parent, fields, content } = await entryOf(page, id);
  const base = { title, slug, parent, fields, page: content };
  await leave(page, id, { format: 2, base, mine: { ...base, title: 'My title' }, stood: {}, aside: [{ kind: 'code', page: '', text: '<paragraph>Begun here' }] });
  const second = await context.newPage();
  await EDITORS.writing.go(second, id);
  await expect.poll(async () => (await entryOf(second, id)).title).toBe('My title');
  await expect(second.locator('[data-notices] blockquote')).toContainText('Begun here');
  await isSaved(second);
  expect((await keptIn(second)).join()).toContain('Begun here');
  quiet(problems);
});

test('P. two windows that chose different looks for the same section: the one that closes has its choice told', async ({ page, context, browserName, problems }) => {
  const { id } = await open(page, browserName, EDITORS.builder);
  const entry = await entryOf(page, id);
  const base = { title: entry.title, slug: entry.slug, parent: entry.parent ?? null, fields: entry.fields, page: entry.content };
  const other = structuredClone(base);
  other.page.root[0].props.width = 'full';
  other.title = 'The other title';
  const second = await context.newPage();
  await EDITORS.builder.go(second, id);
  await close(page);
  await expect.poll(() => context.pages().length).toBe(1);
  // While a save has no answer yet, there's more that isn't on its way.
  let answer;
  const isAnswered = new Promise((done) => { answer = done; });
  await second.route('**/edits', async (route) => { await isAnswered; await route.continue(); }, { times: 1 });
  await EDITORS.builder.write(second, 'Third one', '!');
  await titleOf(second).fill('My title');
  await second.evaluate((block) => document.querySelector('c-builder').book.edit([{ do: 'set', block, settings: { width: 'text' } }]), base.page.root[0].id);
  await second.evaluate(([entry, what]) => {
    const { me } = document.querySelector('c-builder');
    const key = `componentor unsaved ${me} ${entry} ${crypto.randomUUID()}`;
    localStorage.setItem(key, JSON.stringify(what));
    // As the browser says it when another window does this.
    dispatchEvent(new StorageEvent('storage', { key, newValue: '1' }));
  }, [id, { format: 2, base, mine: other, stood: {}, aside: [] }]);
  answer();
  await expect.poll(() => notices(second)).toContain('You changed the same thing in two windows');
  await isSaved(second);
  // Which of them is on the page depends on what was stored first. The other one is told.
  const { title, content } = await entryOf(second, id);
  const [says, { width }] = [await notices(second), content.root[0].props];
  expect(['My title', 'The other title'].filter((one) => one !== title && !says.includes(one)), `${title}\n${says}`).toEqual([]);
  expect(says, width).toMatch(width === 'text' ? /The whole window/ : /Narrow|text/i);
  quiet(problems);
});

test('G2. half-written code that was kept doesn’t stop the page from being saved', async ({ page, context, browserName, problems }) => {
  const { id } = await open(page, browserName, EDITORS.builder);
  await page.getByRole('button', { name: 'Code', exact: true }).first().click();
  const code = page.getByLabel('The page as code');
  await code.evaluate((input) => { input.focus(); input.setSelectionRange(input.value.length, input.value.length); });
  await page.keyboard.type('<section><paragraph>Begun here');
  await expect(code).toHaveAttribute('aria-invalid', 'true');
  const second = await context.newPage();
  await close(page);
  await expect.poll(() => context.pages().length).toBe(1);
  await second.goto(`/dashboard/entries/${id}`);
  await second.waitForTimeout(2000);
  await titleOf(second).fill('Our new bakery');
  await second.waitForTimeout(2000);
  const says = await state(second).textContent();
  expect((await entryOf(second, id)).title, `it says “${says}”`).toBe('Our new bakery');
  quiet(problems);
});

for (const [name, editor] of Object.entries(EDITORS)) {
  test(`H. ${name}: a browser that lets the site keep nothing can still save, and leave by a link`, async ({ page, browserName, problems }) => {
    await page.addInitScript(() => Object.defineProperty(window, 'localStorage', { get() { throw new DOMException('no', 'SecurityError'); } }));
    await join(page, browserName, 'administrator', 'Kari Baker');
    const { id } = await api(page, 'POST', `/content/${editor.type}`, { title: 'Our bakery', content: { root: editor.root() } });
    await page.goto(`/dashboard/entries/${id}${name === 'builder' ? '/build' : ''}`);
    await editor.line(page, 'First one').waitFor();
    await page.waitForTimeout(1500);
    await editor.write(page, 'First one', ' my words');
    await expect.poll(() => stored(page, id)).toContain('my words');
    await page.waitForTimeout(500);
    problems.splice(0);
    const publish = page.locator(name === 'builder' ? '[data-do="publish"]' : '[data-publish]').first();
    await publish.click();
    // The page loads again when it's published, which breaks off a question that this test is asking right then. So it's asked
    // from outside the page.
    await expect.poll(async () => (await (await page.request.get(`/api/v1/entries/${id}`)).json()).status, { timeout: 6000 }).toBe('publish');
  });
}

test('J. somebody who carries an element with the keyboard and presses a link doesn’t get a window that hangs', async ({ page, browserName, problems }) => {
  await open(page, browserName, EDITORS.builder);
  await page.route('**/edits', async (route) => { await new Promise((done) => { setTimeout(done, 5000); }); await route.continue().catch(() => {}); });
  await titleOf(page).fill('One');
  await page.waitForTimeout(100);
  await titleOf(page).fill('One two');
  const canvas = page.frameLocator('.build-frame');
  await canvas.locator('p[data-block]').first().click();
  await canvas.getByRole('toolbar').getByRole('button').first().focus();
  await page.keyboard.press('Enter');
  await expect(page.locator('.build-ghost')).toHaveCount(1);
  await page.locator('a[data-after-save]').first().click({ noWaitAfter: true });
  await page.waitForTimeout(6000);
  const alive = await Promise.race([page.evaluate(() => 'alive'), page.waitForTimeout(5000).then(() => 'hangs')]);
  expect(alive).toBe('alive');
  quiet(problems);
});

for (const [name, editor] of Object.entries(EDITORS)) {
  test(`N. ${name}: while a save gets no answer at all, what is written meanwhile is kept in the browser, or it's said`, async ({ page, browserName, problems }) => {
    await open(page, browserName, editor);
    await page.route('**/edits', () => {});
    await editor.write(page, 'First one', ' my words');
    await page.waitForTimeout(20_000);
    const kept = await page.evaluate(() => Object.keys(localStorage).some((key) => /^componentor (kept|unsaved) /.test(key) && localStorage.getItem(key).includes('my words')));
    const says = await state(page).getAttribute('data-save');
    expect(kept || !/^sav/.test(says), `kept: ${kept}, and it says ${says}`).toBe(true);
    quiet(problems);
  });
}

test('O. a name that somebody is writing in the outline isn’t lost without a question when they close the page', async ({ page, browserName }) => {
  const { id } = await open(page, browserName, EDITORS.builder);
  await page.locator('#build-tab-tree').click();
  await page.getByRole('tree').getByRole('treeitem').first().click();
  await page.keyboard.press('F2');
  await page.keyboard.type('Opening hours');
  let isAsked = false;
  page.on('dialog', (dialog) => { isAsked = true; return dialog.accept(); });
  await page.reload();
  await page.waitForTimeout(1500);
  expect(isAsked || (await stored(page, id)).includes('Opening hours')).toBe(true);
});

test('K. an ID of a save gives nobody else its answer, and changes nothing for them', async ({ page, browser, browserName, baseURL }) => {
  const { id } = await open(page, browserName, EDITORS.writing);
  const other = await another(browser, browserName, baseURL);
  const { id: second } = await api(page, 'POST', '/content/post', { title: 'Another' });
  const { version, content } = await entryOf(page, id);
  const [{ id: block }] = content.root;
  const save = { window: crypto.randomUUID(), number: 1, seen: { elements: [content.root[0]] } };
  const edits = [{ do: 'replace_text', block, text: 'secret of Kari' }];
  const send = (one, entry, body) => one.evaluate(async ([entry, body]) => {
    const answer = await fetch(`/api/v1/entries/${entry}/edits`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) });
    return { status: answer.status, text: await answer.text() };
  }, [entry, body]);
  const [one, again] = await Promise.all([send(page, id, { version, edits, save }), send(page, id, { version, edits, save })]);
  expect([one.status, again.status]).toEqual([200, 200]);
  const before = (await entryOf(page, id)).version;
  for (const number of [1, 2]) {
    const answer = await send(other.page, id, { version, edits: [{ do: 'set_title', title: 'Taken' }], save: { ...save, number } });
    expect(answer.status).toBe(422);
    expect(answer.text).not.toContain('secret');
    expect((await send(page, second, { version: '1', edits: [{ do: 'set_title', title: 'Taken' }], save: { ...save, number } })).status).toBe(422);
  }
  expect((await entryOf(page, id)).version).toBe(before);
  await other.context.close();
});

test('L. an address that waited in the ordinary editor, and is taken by then, is told', async ({ page, context, browserName, problems }) => {
  const { id } = await open(page, browserName, EDITORS.writing);
  const taken = `taken-${crypto.randomUUID()}`;
  const { id: first, version } = await api(page, 'POST', '/content/post', { title: 'First', slug: taken });
  await api(page, 'POST', `/entries/${first}/publish`, { version });
  await context.setOffline(true);
  const field = page.locator('[data-field^="slug"] input').first();
  await field.evaluate((input, value) => { input.value = value; input.dispatchEvent(new Event('change', { bubbles: true })); }, taken);
  await expect(state(page)).not.toHaveAttribute('data-save', /^sav/);
  const second = await context.newPage();
  await close(page);
  await expect.poll(() => context.pages().length).toBe(1);
  await context.setOffline(false);
  await EDITORS.writing.go(second, id);
  await expect(second.locator('[data-field^="slug"] input').first()).toHaveValue(taken);
  await expect(second.locator('[data-field^="slug"] input').first()).toHaveAttribute('aria-invalid', 'true');
  quiet(problems);
});

for (const [name, editor] of Object.entries(EDITORS)) {
  test(`M. ${name}: every word is stored once, though the site restarts again and again`, async ({ page, browserName, problems }) => {
    test.skip(!process.env.RESTARTS, 'something else has to stop the site and start it');
    test.setTimeout(180_000);
    const entry = await open(page, browserName, editor);
    // From here on it may.
    writeFileSync(`${process.env.RESTARTS}-${name}`, '');
    await page.waitForTimeout(3000);
    const words = [];
    await editor.line(page, 'First one')[name === 'builder' ? 'dblclick' : 'click']();
    await page.keyboard.press(END);
    for (let index = 0; index < 70; index += 1) {
      const word = `w${index}q`;
      words.push(word);
      if (index % 9 === 8) await page.keyboard.press('Enter');
      await page.keyboard.type(` ${word}`, { delay: 30 });
      await page.waitForTimeout(120);
    }
    await isSaved(page, 90_000);
    let last;
    await expect.poll(async () => { last = await stored(page, entry.id).catch(() => null); return Boolean(last); }, { timeout: 30_000 }).toBe(true);
    expect(words.filter((word) => last.split(word).length !== 2), last).toEqual([]);
    problems.splice(0);
  });
}

// ---- Anything, with windows that are closed and opened, and a line that also sends things late, twice, and answers with an error
// after it was done. `SEEDS3=1-50` makes as many as one likes. Two windows of the same person write in the same texts too.
const SEEDS = (process.env.SEEDS3 ?? '1-3').split(',').flatMap((some) => {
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
    test(`R${seed}. ${name}: anything, with windows that come and go`, async ({ page, context, browser, browserName, baseURL, problems }) => {
      test.setTimeout(180_000);
      let number = seed * 104_729 + 7;
      const roll = (to) => { number = (number * 1103515245 + 12345) % 2147483648; return Math.floor(number / 65536) % to; };
      const { id } = await open(page, browserName, editor);
      const other = await another(browser, browserName, baseURL);
      await editor.go(other.page, id);
      const log = [];
      const people = [{ name: 'ann', page, context }, { name: 'eva', page: await context.newPage(), context }, { name: 'bea', page: other.page, context: other.context }];
      await editor.go(people[1].page, id);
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
      for (let step = 0; step < 22; step += 1) {
        const who = people[roll(3)];
        const what = roll(12);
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
      const last = await stored(clerk.page, id);
      const all = [last];
      for (const who of people) all.push(await everything(who.page, editor));
      const lost = [...words.keys()].filter((word) => !known.has(word) && !all.some((says) => says.includes(word)));
      const double = [...words.keys()].filter((word) => last.split(word).length > 2);
      quiet(problems);
      problems.splice(0);
      const story = `${log.join('\n')}\n${last}`;
      expect.soft(log.filter((line) => line.includes('ERROR')), story).toEqual([]);
      expect.soft(double, `stored twice\n${story}`).toEqual([]);
      expect(lost, `lost in silence\n${story}`).toEqual([]);
      const texts = (root) => root.flatMap((one) => (one.type === 'core/paragraph' ? [(one.props.text ?? '').trim()] : texts(one.slots?.default ?? [])));
      for (const who of people) await expect.poll(async () => (await (await lines(who)).allTextContents()).map((words) => words.trim()), { message: `${who.name}'s screen is what is stored\n${story}`, timeout: 8000 }).toEqual(texts(JSON.parse(last)));
      await other.context.close();
      await clerk.context.close();
      problems.splice(0);
    });
  }
}
