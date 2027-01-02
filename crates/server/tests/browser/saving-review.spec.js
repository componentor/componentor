// The last look at everything in 0.4.0 that saves what people write. The rule: nothing that somebody has written may disappear or
// change without that person being told.
import { readFileSync } from 'node:fs';
import { api, element, go } from './building.js';
import { expect, forgetLostRequests, join, test } from './support.js';
import { connect } from './tool.js';

test.use({ launchOptions: async ({ browserName }, use) => use(browserName === 'chromium' ? { args: ['--enable-features=WebMCP'] } : {}) });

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

/** The site can't be reached for this entry from this window. With `isDone`, saves arrive and only their answers are lost. */
const cut = (page, id, isDone = false) => page.evaluate(([id, isDone]) => {
  window.whole ??= window.fetch;
  window.fetch = async (address, more) => {
    if (!String(address).startsWith(`/api/v1/entries/${id}`)) return window.whole(address, more);
    if (isDone && /\/edits$/.test(address)) await window.whole(address, { ...more, keepalive: false });
    throw new TypeError('cut');
  };
}, [id, isDone]);
/** Put words after a line all at once, as when they are pasted or come from an input method. */
async function put(page, editor, words, more) {
  await page.bringToFront();
  await editor.write(page, words, '');
  await page.keyboard.insertText(more);
  await expect.poll(async () => (await keptIn(page)).join()).toContain(more.trim());
}
const keptIn = (page) => page.evaluate(() => Object.entries(localStorage).filter(([key]) => /^componentor (kept|unsaved) /.test(key)).map(([, value]) => value));

for (const [name, editor] of Object.entries(EDITORS)) for (const isDone of [false, true]) for (const order of ['first', 'last']) {
  test(`A. ${name}: two closed windows wrote in the same text, and the save of one ${isDone ? 'arrived without an answer' : 'never arrived'}; it closes ${order}: both are there or told`, async ({ page, context, browserName, problems }) => {
    const { id } = await open(page, browserName, editor);
    const [one, two] = [await context.newPage(), await context.newPage()];
    for (const window of [one, two]) await editor.go(window, id);
    await cut(two, id);
    await put(two, editor, 'Third one', ' twothird');
    await put(two, editor, 'First one', ' twofirst');
    await cut(one, id, isDone);
    await put(one, editor, 'First one', ' onefirst');
    await one.waitForTimeout(500);
    // The page that is open takes over what each of them has, one after the other.
    for (const window of order === 'first' ? [one, two] : [two, one]) {
      await close(window);
      await page.waitForTimeout(1200);
    }
    await page.bringToFront();
    await isSaved(page);
    const says = `${await everything(page, editor)}\n${await stored(page, id)}`;
    for (const word of ['onefirst', 'twofirst', 'twothird']) expect.soft(says, says).toContain(word);
    quiet(problems);
  });
}

/** The buttons that the writing editor of 0.3.0 marks. The page has fewer now. Without one of them, that editor breaks off in the
 * middle of reading what the site answers, and then it keeps nothing. In its own page, it had them all. */
const withButtons = () => {
  const writing = document.querySelector('c-editor');
  for (const name of ['bold', 'italic', 'link', 'list', 'numbers', 'quote', 'in', 'out', 'undo', 'redo']) {
    if (writing.querySelector(`[data-do="${name}"]`)) continue;
    const button = Object.assign(document.createElement('button'), { type: 'button', hidden: true });
    button.dataset.do = name;
    writing.append(button);
  }
};
/** The writing editor as it was in 0.3.0. Its page has the buttons before it begins. */
const released = (page) => page.route(/\/dashboard\/editor\/[^/]*\.js/, (route) => {
  const file = new URL(route.request().url()).pathname.split('/').at(-1);
  const script = readFileSync(new URL(`./released/0.3.0/${file}`, import.meta.url), 'utf8');
  return route.fulfill({ contentType: 'text/javascript', body: file === 'screen.js' ? `(${withButtons})();\n${script}` : script });
});
// 0.3.0 keeps what the person has really seen as `seen` when that isn't its `base`.
test('B. words that a window of 0.3.0 kept come to what somebody else wrote there: both are kept in 0.4.0, or that is told', async ({ page, context, browser, browserName, baseURL, problems }) => {
  const editor = EDITORS.writing;
  const { id } = await open(page, browserName, editor);
  const bea = await another(browser, browserName, baseURL);
  const old = await context.newPage();
  await released(old);
  await editor.go(old, id);
  await cut(old, id);
  await old.bringToFront();
  await editor.write(old, 'First one', ' of mine');
  await expect.poll(async () => (await keptIn(old)).join()).toContain('of mine');
  const { version, content } = await entryOf(bea.page, id);
  await api(bea.page, 'POST', `/entries/${id}/edits`, { version, edits: [{ do: 'replace_text', block: content.root[0].id, text: 'First one by Bea' }] });
  // The connection comes back for a moment: what others did is read, and the save doesn't get through.
  await old.evaluate(() => { window.fetch = async (address, more) => { if (/\/edits$/.test(address)) throw new TypeError('cut'); return window.whole(address, more); }; });
  // A window of 0.3.0 that is in the middle of a save can miss that it's back, so it hears it until it has read.
  await expect.poll(async () => {
    await old.evaluate(() => dispatchEvent(new Event('online')));
    return (await keptIn(old)).join();
  }).toContain('by Bea');
  await page.goto('/dashboard');
  await close(old);
  await editor.go(page, id);
  await expect.poll(() => stored(page, id)).toContain('of mine');
  await isSaved(page);
  expect(`${await notices(page)}\n${await stored(page, id)}`).toContain('by Bea');
  await bea.context.close();
  quiet(problems);
  // The editor of 0.3.0 tells the tools of 0.4.0 nothing about itself.
  problems.splice(0, Infinity, ...problems.filter((one) => !/saver|destructur/.test(one)));
});

const call = (page, name, input = {}) => page.evaluate(async ([name, input]) => {
  const tool = (await document.modelContext.getTools()).find((one) => one.name === name);
  return JSON.parse(await document.modelContext.executeTool(tool, input));
}, [name, input]);
for (const [name, editor] of Object.entries(EDITORS)) {
  test(`C. ${name}: an AI tool in the page changes a text at the same moment as somebody else, and the person goes on writing: what they write is saved, and the tool is told`, async ({ page, browser, browserName, baseURL, problems }) => {
    test.skip(browserName !== 'chromium', 'no other browser has tools');
    const { id } = await open(page, browserName, editor);
    const bea = await another(browser, browserName, baseURL);
    await expect.poll(() => page.evaluate(async () => (await document.modelContext.getTools()).map(({ name }) => name))).toContain('edit_content');
    const { version, content } = await entryOf(page, id);
    const flat = content.root.flatMap((one) => [one, ...(one.slots?.default ?? [])]).filter(({ type }) => type === 'core/paragraph');
    // The save of the tool's change waits on its way, and somebody else is quicker.
    await page.evaluate(() => {
      window.whole = window.fetch;
      window.isHeld = false;
      window.fetch = async (address, more) => {
        if (/\/edits$/.test(address) && !window.isHeld) { window.isHeld = true; await new Promise((go) => { window.release = go; }); }
        return window.whole(address, more);
      };
    });
    const done = call(page, 'edit_content', { id, version, edits: [{ do: 'replace_text', block: flat[0].id, text: 'First one by a tool' }] });
    await expect.poll(() => page.evaluate(() => window.isHeld)).toBe(true);
    await api(bea.page, 'POST', `/entries/${id}/edits`, { version, edits: [{ do: 'replace_text', block: flat[0].id, text: 'First one by Bea' }] });
    await editor.write(page, 'Second one', ' of mine');
    await page.evaluate(() => window.release());
    // The tool gets both texts, as when it isn't in a page.
    expect(await done).toMatchObject({ error: { code: 'overtaken', clashes: [{ theirs: { text: 'First one by Bea' }, yours: { text: 'First one by a tool' } }] } });
    await isSaved(page);
    await expect.poll(() => stored(page, id)).toContain('of mine');
    // Nothing of the tool's is left under the name of the person.
    const says = `${await everything(page, editor)}\n${await stored(page, id)}`;
    expect(says).toContain('by Bea');
    expect(says).not.toContain('by a tool');
    await bea.context.close();
    quiet(problems);
  });

  for (const pace of [60, 170]) test(`D. ${name}: two people write at the end of the same text at once, a letter each ${pace} ms: what each of them writes is whole, and nobody is told anything`, async ({ page, browser, browserName, baseURL, problems }) => {
    const { id } = await open(page, browserName, editor);
    const bea = await another(browser, browserName, baseURL);
    await editor.go(bea.page, id);
    await editor.write(page, 'First one', '');
    await editor.write(bea.page, 'First one', '');
    await Promise.all([page.keyboard.type(' kari writes some words here', { delay: pace }), bea.page.keyboard.type(' beatrice also types her own', { delay: pace * 1.2 })]);
    await isSaved(page);
    await isSaved(bea.page);
    for (const words of ['kari writes some words here', 'beatrice also types her own']) {
      await expect.poll(() => stored(page, id)).toContain(words);
      for (const one of [page, bea.page]) await expect.poll(() => editor.screen(one)).toContain(words);
    }
    expect(`${await notices(page)}${await notices(bea.page)}`).toBe('');
    await bea.context.close();
    quiet(problems);
  });

  // What comes first is up to the test: the word of the other person is on the screen before the first letter.
  for (const [what, typed, both] of [['a word', 'bea writes', 'First one bea writes kari'], ['a quote', '“bea”', 'First one “bea” kari'], ['a space', ' bea', 'First one  bea kari'], ['a word in Japanese', '日本', 'First one 日本 kari']]) {
    test(`D2. ${name}: somebody else’s word comes right after a cursor at the end, and ${what} is typed there: both words stay whole`, async ({ page, context, browser, browserName, baseURL, problems }) => {
      const isComposed = what.endsWith('Japanese');
      test.skip(isComposed && browserName !== 'chromium', 'only this browser can be told to put letters together');
      const { id } = await open(page, browserName, editor);
      const kari = await another(browser, browserName, baseURL);
      await editor.write(page, 'First one', ' ');
      await expect.poll(() => stored(page, id)).toContain('"First one "');
      for (const words of ['First one k', 'First one kari']) {
        const { version, content } = await entryOf(kari.page, id);
        const [first] = content.root.flatMap((one) => [one, ...(one.slots?.default ?? [])]).filter(({ type }) => type === 'core/paragraph');
        await api(kari.page, 'POST', `/entries/${id}/edits`, { version, edits: [{ do: 'replace_text', block: first.id, text: words }] });
        await expect.poll(() => editor.screen(page)).toContain(words);
      }
      if (isComposed) {
        const chrome = await context.newCDPSession(page);
        for (const text of ['に', 'にほん']) await chrome.send('Input.imeSetComposition', { text, selectionStart: text.length, selectionEnd: text.length });
        await chrome.send('Input.insertText', { text: typed });
      } else for (const letter of typed) await page.keyboard.type(letter);
      await isSaved(page);
      await expect.poll(() => stored(page, id)).toContain(`"${both}"`);
      // The space goes with what was typed, and the word of the other person stays.
      await expect(async () => {
        await page.keyboard.press(isMac ? 'Meta+z' : 'Control+z');
        await expect.poll(() => stored(page, id), { timeout: 1500 }).toContain('"First one kari"');
      }).toPass({ timeout: 10_000 });
      expect(await notices(page)).toBe('');
      await kari.context.close();
      quiet(problems);
    });
  }

  // The end of somebody's last word is held back until the cursor of somebody else stands right after the rest of it.
  test(`D3. ${name}: the last letter of a word arrives while somebody else's cursor stands after the others: both words stay whole`, async ({ page, browser, browserName, baseURL, problems }) => {
    const { id } = await open(page, browserName, editor);
    const bea = await another(browser, browserName, baseURL);
    await editor.write(page, 'Third one', '');
    await page.keyboard.press('Enter');
    await page.keyboard.type(' ann2');
    await expect.poll(() => stored(page, id)).toContain('ann2"');
    await isSaved(page);
    await page.evaluate(() => {
      const send = window.fetch;
      const held = new Promise((go) => { window.release = go; });
      window.fetch = async (address, more) => {
        if (/\/edits$/.test(String(address))) await held;
        return send(address, more);
      };
    });
    await page.keyboard.type('q');
    await editor.go(bea.page, id);
    await editor.write(bea.page, 'ann2', '');
    expect(await stored(bea.page, id)).not.toContain('ann2q');
    await page.evaluate(() => window.release());
    await expect.poll(() => editor.screen(bea.page)).toContain('ann2q');
    await bea.page.keyboard.type(' bea3q');
    await isSaved(bea.page);
    await expect.poll(() => stored(page, id)).toContain('ann2q bea3q"');
    for (const one of [page, bea.page]) await expect.poll(() => editor.screen(one)).toContain('ann2q bea3q');
    expect(`${await notices(page)}${await notices(bea.page)}`).toBe('');
    await bea.context.close();
    quiet(problems);
  });

  for (const [where, steps, words, more, both] of [
    ['in the middle of a text', 5, 'Firstly one', null, 'Firstly bea one'],
    ['in a text that is moved too', 9, 'First ones', (block, after) => ({ do: 'move', block, at: { after } }), 'First ones bea'],
    ...(name === 'builder' ? [['in a text that looks different too, and has words before that', 9, 'My first ones', (block) => ({ do: 'set_style', block, style: { base: { textAlign: 'center' } } }), 'My first ones bea']] : []),
  ]) {
    test(`D4. ${name}: somebody else goes on with the word before a cursor ${where}: what is typed there comes after their word`, async ({ page, browserName, problems }) => {
      const { id } = await open(page, browserName, editor);
      await editor.write(page, 'First one', '');
      for (let back = 9; back > steps; back -= 1) await page.keyboard.press('ArrowLeft');
      const { version, content } = await entryOf(page, id);
      const [first, second] = content.root.flatMap((one) => one.slots?.default ?? [one]);
      const edits = [{ do: 'replace_text', block: first.id, text: words }, ...(more ? [more(first.id, second.id)] : [])];
      await api(page, 'POST', `/entries/${id}/edits`, { version, edits });
      await expect.poll(() => editor.screen(page)).toContain(words);
      await page.keyboard.type(' bea');
      await isSaved(page);
      await expect.poll(() => stored(page, id)).toContain(`"${both}"`);
      expect(await notices(page)).toBe('');
      quiet(problems);
    });
  }

  test(`E. ${name}: what a person writes while the change of an AI tool is being saved is theirs, and not the tool's`, async ({ page, browserName, problems }) => {
    test.skip(browserName !== 'chromium', 'no other browser has tools');
    const { id } = await open(page, browserName, editor);
    await expect.poll(() => page.evaluate(async () => (await document.modelContext.getTools()).map(({ name }) => name))).toContain('edit_content');
    const { version, content } = await entryOf(page, id);
    const flat = content.root.flatMap((one) => [one, ...(one.slots?.default ?? [])]).filter(({ type }) => type === 'core/paragraph');
    await page.evaluate(() => {
      window.whole = window.fetch;
      window.sent = [];
      window.fetch = async (address, more) => {
        if (/\/edits$/.test(address)) window.sent.push(more.body);
        const answer = await window.whole(address, more);
        if (/\/edits$/.test(address) && window.sent.length === 1) await new Promise((go) => { window.release = go; });
        return answer;
      };
    });
    const done = call(page, 'edit_content', { id, version, edits: [{ do: 'replace_text', block: flat[0].id, text: 'First one by a tool' }] });
    await expect.poll(() => page.evaluate(() => Boolean(window.release))).toBe(true);
    await editor.write(page, 'Second one', ' of mine');
    await page.evaluate(() => window.release());
    await done;
    await isSaved(page);
    const sent = (await page.evaluate(() => window.sent)).map((one) => JSON.parse(one)).filter(({ edits }) => JSON.stringify(edits).includes('of mine'));
    expect(sent.length).toBeGreaterThan(0);
    expect(sent.map(({ save }) => save.by_ai ?? false)).not.toContain(true);
    quiet(problems);
  });
}

// 0.3.0 doesn't know `save` in a request, and refuses all of it. A window of 0.4.0 can meet it while a site is updated or goes back.
// The answer of 0.3.0 is made here, after its source.
for (const what of ['the address', 'a text']) test(`F. ${what} that a window of 0.4.0 sends while 0.3.0 answers is saved when 0.4.0 is back, or still waits`, async ({ page, browserName, problems }) => {
  const editor = EDITORS.writing;
  const { id } = await open(page, browserName, editor);
  await page.evaluate(() => {
    window.whole = window.fetch;
    window.fetch = (address, more) => (/\/edits$/.test(address)
      ? Promise.resolve(new Response('{"error":{"code":"invalid","message":"send an object with `version` and `edits`"}}', { status: 422, headers: { 'content-type': 'application/json' } })) : window.whole(address, more));
  });
  if (what === 'a text') await editor.write(page, 'First one', ' of mine');
  else {
    const field = page.locator('[data-field^="slug"] input').first();
    await field.evaluate((input) => { for (let at = input; at; at = at.parentElement) { if (at.localName === 'details') at.open = true; } });
    await field.fill('of-mine');
    await field.blur();
  }
  await page.waitForTimeout(1500);
  await page.evaluate(() => { window.fetch = window.whole; document.dispatchEvent(new CustomEvent('reached')); dispatchEvent(new Event('online')); });
  await page.waitForTimeout(2000);
  const entry = await entryOf(page, id);
  const kept = (await keptIn(page)).join();
  expect(`${JSON.stringify(entry)}${kept}`).toMatch(/of.mine/);
  quiet(problems);
});

for (const isNew of [true, false]) test(`G. an AI tool read a text ${isNew ? 'that somebody had just begun' : 'that was there before'}, and they wrote on: the tool is refused, and takes none of their words`, async ({ page, context, browserName, request, baseURL, problems }) => {
  const editor = EDITORS.writing;
  const { id } = await open(page, browserName, editor);
  const tool = await connect(await context.newPage(), request, baseURL, 'Claude');
  await page.bringToFront();
  await editor.write(page, 'Second one', ' x');
  await isSaved(page);
  if (isNew) {
    await page.keyboard.press('Enter');
    await page.keyboard.type('Fresh');
  } else await editor.write(page, 'First one', ' fresh');
  await expect.poll(() => stored(page, id)).toMatch(/fresh/i);
  await isSaved(page);
  const read = await tool('get_content', { id });
  const { content } = await entryOf(page, id);
  const block = content.root.find(({ props }) => /fresh/i.test(props.text)).id;
  await page.keyboard.type(' words of the person');
  await expect.poll(() => stored(page, id)).toContain('words of the person');
  await isSaved(page);
  await tool('edit_content', { id, version: read.version, edits: [{ do: 'replace_text', block, text: 'Better, says the tool' }] });
  await page.waitForTimeout(1500);
  const all = `${await stored(page, id)}\n${await notices(page)}`;
  expect(all).toContain('words of the person');
  quiet(problems);
});

// The builder says that it can't be undone, and the writing editor takes back only Ann's words.
for (const [name, editor] of Object.entries(EDITORS)) test(`H. ${name}: undo in a text where somebody else has gone on writing takes back only one's own words`, async ({ page, browser, browserName, baseURL, problems }) => {
  const { id } = await open(page, browserName, editor);
  const bea = await another(browser, browserName, baseURL);
  await editor.go(bea.page, id);
  await editor.write(page, 'First one', ' ann');
  await isSaved(page);
  await expect.poll(() => editor.screen(bea.page)).toContain('First one ann');
  await editor.write(bea.page, 'First one ann', ' beatrice');
  await isSaved(bea.page);
  await expect.poll(() => editor.screen(page)).toContain('beatrice');
  await page.bringToFront();
  await page.getByRole('button', { name: 'Undo', exact: true }).first().click();
  await page.waitForTimeout(1500);
  const all = `${await stored(page, id)}\n${await everything(page, editor)}\n${await notices(bea.page)}`;
  expect(all).toContain('beatrice');
  await bea.context.close();
  quiet(problems);
});

for (const isAnswered of [true, false]) for (const [name, editor] of Object.entries(EDITORS)) test(`I. ${name}: words in a new text come to what somebody else wrote in it, after the answer was lost and the window closed${isAnswered ? '' : ', and the next window gets no answer at first either'}: both are kept, or that is told`, async ({ page, context, browser, browserName, baseURL, problems }) => {
  const { id } = await open(page, browserName, editor);
  const bea = await another(browser, browserName, baseURL);
  const first = await context.newPage();
  await editor.go(first, id);
  await first.bringToFront();
  await editor.write(first, 'First one', '');
  await cut(first, id, true);
  await first.keyboard.press('Enter');
  await first.waitForTimeout(600);
  await first.keyboard.insertText('words of ann');
  await expect.poll(async () => (await keptIn(first)).join()).toContain('words of ann');
  await page.goto('/dashboard');
  await close(first);
  const { version, content } = await entryOf(bea.page, id);
  const all = content.root.flatMap((one) => [one, ...(one.slots?.default ?? [])]).filter(({ type }) => type === 'core/paragraph');
  expect(all[1].props.text ?? '').toBe('');
  await api(bea.page, 'POST', `/entries/${id}/edits`, { version, edits: [{ do: 'replace_text', block: all[1].id, text: 'words of bea' }] });
  // The answers to the first saves of the next window are lost too.
  if (!isAnswered) await page.addInitScript(() => {
    const whole = window.fetch;
    let times = 0;
    window.fetch = async (address, more) => {
      if (!/\/edits$/.test(String(address)) || (times += 1) > 2) return whole(address, more);
      throw new TypeError('lost');
    };
  });
  await editor.go(page, id);
  await page.waitForTimeout(700);
  await page.evaluate(() => dispatchEvent(new Event('online')));
  await expect.poll(() => stored(page, id)).toContain('words of ann');
  await expect(state(page)).toHaveAttribute('data-save', /^(saved|not-all-saved)$/);
  expect(`${await stored(page, id)}\n${await notices(page)}`).toContain('words of bea');
  await bea.context.close();
  quiet(problems);
});

for (const isLost of [false, true]) test(`J. builder: somebody alone writes a new text${isLost ? ' while answers are lost' : ' without a connection'}, and closes the window: the next one has the words, and says nothing that isn't so`, async ({ page, context, browserName, problems }) => {
  const editor = EDITORS.builder;
  const { id } = await open(page, browserName, editor);
  const first = await context.newPage();
  await editor.go(first, id);
  await first.bringToFront();
  await editor.write(first, 'First one', '');
  await cut(first, id, isLost);
  await first.keyboard.press('Enter');
  await first.waitForTimeout(600);
  await first.keyboard.insertText('words of ann');
  await expect.poll(async () => (await keptIn(first)).join()).toContain('words of ann');
  await page.goto('/dashboard');
  await close(first);
  await editor.go(page, id);
  await expect.poll(() => stored(page, id)).toContain('words of ann');
  await page.waitForTimeout(1000);
  expect(await notices(page)).not.toContain('Somebody deleted');
  await isSaved(page);
  quiet(problems);
});

// The words that Ann wrote are other ones by now.
test('K. undo in the writing editor leaves words alone that somebody else has changed since, and says so', async ({ page, browser, browserName, baseURL, problems }) => {
  const editor = EDITORS.writing;
  const { id } = await open(page, browserName, editor);
  const bea = await another(browser, browserName, baseURL);
  await editor.write(page, 'First one', ' ann');
  await isSaved(page);
  await expect.poll(() => stored(page, id)).toContain('First one ann');
  const { version, content } = await entryOf(bea.page, id);
  await api(bea.page, 'POST', `/entries/${id}/edits`, { version, edits: [{ do: 'replace_text', block: content.root[0].id, text: 'First one annabel' }] });
  await expect.poll(() => editor.screen(page)).toContain('annabel');
  await page.keyboard.press(isMac ? 'Meta+z' : 'Control+z');
  await expect(page.getByText('Somebody else has changed the same thing since, so it can’t be undone.')).toBeVisible();
  expect(await editor.screen(page)).toContain('First one annabel');
  expect(await stored(page, id)).toContain('First one annabel');
  await bea.context.close();
  quiet(problems);
});

// Changing the same words is still a choice that somebody has to make.
for (const [name, editor] of Object.entries(EDITORS)) test(`L. ${name}: two people change the same word: the last one counts, and is told once what the other one wrote`, async ({ page, browser, browserName, baseURL, problems }) => {
  const { id } = await open(page, browserName, editor);
  const bea = await another(browser, browserName, baseURL);
  await cut(page, id);
  await editor.write(page, 'First one', 'ann');
  const { version, content } = await entryOf(bea.page, id);
  const [first] = content.root.flatMap((one) => [one, ...(one.slots?.default ?? [])]).filter(({ type }) => type === 'core/paragraph');
  await api(bea.page, 'POST', `/entries/${id}/edits`, { version, edits: [{ do: 'replace_text', block: first.id, text: 'First onebea' }] });
  await page.evaluate(() => { window.fetch = window.whole; dispatchEvent(new Event('online')); });
  await expect.poll(() => stored(page, id)).toContain('First oneann');
  await isSaved(page);
  await expect.poll(() => notices(page)).toContain('First onebea');
  expect((await notices(page)).split('First onebea').length, await notices(page)).toBeLessThanOrEqual(3);
  await bea.context.close();
  quiet(problems);
});

/** Requests for `path` go out, and nobody ever answers them, as when the line is lost on the way. The site has done them or not. */
async function silent(page, path, isDone) {
  const asked = [];
  let isOver = false;
  await page.route(path, async (route) => {
    if (isOver) return route.continue();
    asked.push(route.request().postData());
    if (isDone) await route.fetch();
    return undefined;
  });
  // The route stays, because taking it away would let go of what it holds.
  return { asked, end() { isOver = true; } };
}
const isBack = {
  'the line is back': (page) => page.evaluate(() => dispatchEvent(new Event('online'))),
  'the live connection is back': (page) => page.evaluate(() => document.dispatchEvent(new CustomEvent('reached', { detail: { isBack: true } }))),
};

for (const [name, editor] of Object.entries(EDITORS)) {
  for (const isDone of [false, true]) for (const [sign, back] of Object.entries(isBack)) {
    test(`M. ${name}: nobody answers a save that the site has ${isDone ? '' : 'not '}done, and ${sign}: it's sent again, and stored once`, async ({ page, browserName, problems }) => {
      const { id } = await open(page, browserName, editor);
      const line = await silent(page, '**/edits', isDone);
      await editor.write(page, 'First one', ' ann');
      await expect.poll(() => line.asked.length).toBe(1);
      await page.keyboard.type(' and more');
      line.end();
      await back(page);
      await isSaved(page);
      expect((await stored(page, id)).split('First one ann and more').length).toBe(2);
      expect(await notices(page)).toBe('');
      quiet(problems);
    });
  }

  test(`M. ${name}: nobody answers when the page is read again, and the line is back: what is written is stored`, async ({ page, browser, browserName, baseURL, problems }) => {
    const { id } = await open(page, browserName, editor);
    const bea = await another(browser, browserName, baseURL);
    const line = await silent(page, new RegExp(`/api/v1/entries/${id}$`), true);
    const { version } = await entryOf(bea.page, id);
    await api(bea.page, 'POST', `/entries/${id}/edits`, { version, edits: [{ do: 'set_title', title: 'Their bakery' }] });
    await expect.poll(() => line.asked.length).toBe(1);
    await editor.write(page, 'First one', ' ann');
    line.end();
    await isBack['the line is back'](page);
    await expect.poll(() => stored(page, id)).toContain('First one ann');
    await isSaved(page);
    await expect(titleOf(page)).toHaveValue('Their bakery');
    await bea.context.close();
    quiet(problems);
  });

  test(`M. ${name}: nobody answers the save of a closed window that the next one sends, and the line is back: it's stored once`, async ({ page, context, browserName, problems }) => {
    const { id } = await open(page, browserName, editor);
    const first = await silent(page, '**/edits', true);
    await editor.write(page, 'First one', ' ann');
    await expect.poll(() => first.asked.length).toBe(1);
    const next = await context.newPage();
    const second = await silent(next, '**/edits', false);
    await close(page);
    await expect.poll(() => context.pages().length).toBe(1);
    const opening = editor.go(next, id);
    await expect.poll(() => second.asked.length).toBe(1);
    second.end();
    await isBack['the line is back'](next);
    await opening;
    await isSaved(next);
    expect((await stored(next, id)).split('First one ann').length).toBe(2);
    await expect.poll(() => editor.screen(next)).toContain('First one ann');
    quiet(problems);
  });
}
