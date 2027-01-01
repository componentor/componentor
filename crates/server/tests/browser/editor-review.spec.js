// What a reviewer who didn't build the editor found in it (record 0005, step 4), and looked for. Each test says what should happen.
import { MOD, api, bring, build, element, go, on } from './building.js';
import { photo, put } from './pictures.js';
import { expect, forgetLostRequests, join, test } from './support.js';

const heading = (text, level = 2) => element('heading', { level, text });
const text = (words, more) => element('paragraph', { text: words, ...more });
const section = (...inside) => element('section', { width: 'wide' }, inside);
const END = process.platform === 'darwin' ? 'Meta+ArrowRight' : 'End';
const bakery = () => [section(heading('Our bread'), text('We bake every morning.'), text('Rye and wheat.'))];

/** What an AI tool or somebody else does meanwhile. */
const others = async (page, id, make) => {
  const entry = await api(page, 'GET', `/entries/${id}`);
  return api(page, 'POST', `/entries/${id}/edits`, { version: entry.version, edits: make(entry.content.root) });
};
const openCode = async (page, it) => {
  await page.getByRole('button', { name: 'Code', exact: true }).first().click();
  await expect(it.code).toBeVisible();
};
const at = (it, words, isAfter = true) => it.code.evaluate((input, [words, isAfter]) => {
  const place = input.value.indexOf(words) + (isAfter ? words.length : 0);
  input.focus();
  input.setSelectionRange(place, place);
}, [words, isAfter]);
const words = async (it) => JSON.stringify(await it.stored());
/** A save begins a moment after the last letter, so what is stored is looked at until it's right. */
const has = (it, part, message) => expect.poll(() => words(it), { message, timeout: 5000 }).toContain(part);

/** What has the focus, also in the frame and in its shadow roots. */
const focused = async (page) => {
  const outside = await page.evaluate(() => { const one = document.activeElement; return `${one.tagName.toLowerCase()} ${one.className} ${one.getAttribute('aria-label') ?? one.textContent.trim().slice(0, 40)}`; });
  if (!outside.startsWith('iframe')) return outside;
  const frame = page.frames().find((one) => one.url().includes('/build/page'));
  return `in the frame: ${await frame.evaluate(() => { let one = document.activeElement; while (one?.shadowRoot?.activeElement) one = one.shadowRoot.activeElement; return `${one?.tagName.toLowerCase()} ${one?.getAttribute('aria-label') ?? ''}`; })}`;
};

test.describe('1. lost or wrong work', () => {
  test('what others add while somebody has half-written code stays, also after the next letter', async ({ page, browserName }) => {
    const it = await build(page, browserName, { root: bakery() });
    await openCode(page, it);
    await at(it, 'morning.</paragraph>');
    await page.keyboard.press('Enter');
    await page.keyboard.type('<paragraph>New');
    await expect(it.code).toHaveAttribute('aria-invalid', 'true');
    await others(page, it.id, ([{ id }]) => [{ do: 'insert', at: { end_of: id }, block: { type: 'core/paragraph', props: { text: 'By a colleague.' } } }]);
    await expect(it.canvas.locator('body')).toContainText('By a colleague.');
    await page.keyboard.type('</paragraph>');
    await expect(it.code).toHaveAttribute('aria-invalid', 'false');
    await expect(it.canvas.locator('body')).toContainText('New');
    await expect(it.canvas.locator('body')).toContainText('By a colleague.');
    await at(it, '<paragraph>New');
    await page.keyboard.type('er');
    await expect(it.canvas.locator('body')).toContainText('Newer');
    await it.saved();
    await has(it, 'By a colleague.');
  });

  test('half-written code survives a change by somebody else when the cursor is elsewhere', async ({ page, browserName }) => {
    const it = await build(page, browserName, { root: bakery() });
    await openCode(page, it);
    await at(it, 'morning.</paragraph>');
    await page.keyboard.press('Enter');
    await page.keyboard.type('<paragraph>A long text that took ten minutes');
    await expect(it.code).toHaveAttribute('aria-invalid', 'true');
    await page.locator('.build-title').click();
    await others(page, it.id, ([{ slots }]) => [{ do: 'replace_text', block: slots.default[0].id, text: 'Fresh bread' }]);
    await expect(it.canvas.locator('h2')).toHaveText('Fresh bread');
    await expect(it.code).toHaveValue(/ten minutes/);
  });

  test('half-written code survives a drag', async ({ page, browserName }) => {
    const it = await build(page, browserName, { root: bakery() });
    await openCode(page, it);
    await at(it, 'morning.</paragraph>');
    await page.keyboard.press('Enter');
    await page.keyboard.type('<paragraph>A long text that took ten minutes');
    await expect(it.code).toHaveAttribute('aria-invalid', 'true');
    await it.drag(it.canvas.locator('p[data-block]').nth(1), it.canvas.locator('h2'), { y: 0.1 });
    await expect(it.canvas.locator('[data-block]').nth(1)).toHaveText('Rye and wheat.');
    await expect(it.code).toHaveValue(/ten minutes/);
  });

  test('half-written code survives that the code is closed and opened again', async ({ page, browserName }) => {
    const it = await build(page, browserName, { root: bakery() });
    await openCode(page, it);
    await at(it, 'morning.</paragraph>');
    await page.keyboard.press('Enter');
    await page.keyboard.type('<paragraph>A long text that took ten minutes');
    await page.keyboard.press(`${MOD}+e`);
    await expect(it.code).toBeHidden();
    await page.keyboard.press(`${MOD}+e`);
    await expect(it.code).toHaveValue(/ten minutes/);
  });

  test('somebody who leaves with half-written code is asked', async ({ page, browserName }) => {
    const it = await build(page, browserName, { root: bakery() });
    await openCode(page, it);
    await at(it, 'morning.</paragraph>');
    await page.keyboard.press('Enter');
    await page.keyboard.type('<paragraph>A long text that took ten minutes');
    await expect(it.code).toHaveAttribute('aria-invalid', 'true');
    let asked = 0;
    page.on('dialog', (dialog) => { asked += 1; dialog.accept(); });
    await page.reload();
    expect(asked).toBe(1);
  });

  test('undo in the code while something is half written', async ({ page, browserName }) => {
    const it = await build(page, browserName, { root: bakery() });
    await openCode(page, it);
    await at(it, 'Our bread');
    await page.keyboard.type(' today');
    await expect(it.canvas.locator('h2')).toHaveText('Our bread today');
    await at(it, 'morning.</paragraph>');
    await page.keyboard.press('Enter');
    await page.keyboard.type('<');
    await expect(it.code).toHaveAttribute('aria-invalid', 'true');
    // The one that was written last is what somebody wants back, and not the heading from before.
    await page.keyboard.press(`${MOD}+z`);
    await expect(it.canvas.locator('h2')).toHaveText('Our bread today');
    await expect(it.code).not.toHaveValue(/<\n|<$/m);
  });

  test('two write in the same text: whose words are lost is said, and none silently', async ({ page, browserName }) => {
    const it = await build(page, browserName, { root: bakery() });
    const one = it.canvas.locator('p[data-block]').first();
    await one.dblclick();
    await page.keyboard.press(END);
    // Neither has seen what the other wrote: what is written here is sent when theirs is there.
    let go;
    const theirs = new Promise((done) => { go = done; });
    await page.route('**/edits', async (route) => {
      if (route.request().postDataJSON().save) await theirs;
      await route.continue();
    });
    await page.keyboard.type(' Mine');
    await others(page, it.id, ([{ slots }]) => [{ do: 'replace_text', block: slots.default[1].id, text: 'Theirs: we bake at night.' }]);
    go();
    await page.keyboard.type(' more');
    await it.saved();
    await page.waitForTimeout(1500);
    const now = await words(it);
    const notice = await page.locator('[data-notices] .notice:not([hidden])').allTextContents();
    expect(now.includes('Theirs') || notice.join().includes('Theirs')).toBe(true);
    expect(now.includes('Mine more')).toBe(true);
  });

  test('when somebody takes away the text that is being written in, the words are kept or it is said', async ({ page, browserName }) => {
    const it = await build(page, browserName, { root: bakery() });
    await it.canvas.locator('p[data-block]').first().dblclick();
    await page.keyboard.press(END);
    await page.keyboard.type(' First words');
    await it.saved();
    await others(page, it.id, ([{ slots }]) => [{ do: 'remove', block: slots.default[1].id }]);
    await expect(it.canvas.locator('p[data-block]')).toHaveCount(1);
    await page.keyboard.type(' and many more words after it');
    // They are only in the message, so nothing is called saved.
    await expect(page.locator('[data-save]')).toHaveText('Not all of it is saved');
    const said = [await page.locator('[data-notices]').innerText(), await page.locator('[data-announce]').textContent(), await page.locator('.toast').allTextContents()].join('|');
    expect(said).toMatch(/removed|took|taken|deleted/i);
  });

  test('a drag during which others change the page lands where the line was', async ({ page, browserName }) => {
    const it = await build(page, browserName, { root: bakery() });
    await it.drag(it.tile('Text'), it.canvas.locator('p[data-block]').nth(1), { y: 0.9, drop: false });
    await others(page, it.id, ([{ slots }]) => [{ do: 'replace_text', block: slots.default[0].id, text: 'Fresh bread' }, { do: 'remove', block: slots.default[2].id }]);
    await page.waitForTimeout(800);
    await page.mouse.up();
    await expect(page.locator('.build-ghost')).toHaveCount(0);
    await it.write('Dropped');
    await page.waitForTimeout(1500);

    await expect(it.canvas.locator('h2')).toHaveText('Fresh bread');
    await it.saved();
    await expect.poll(it.stored).toEqual([['section', null, ['heading', 'Fresh bread'], ['paragraph', 'We bake every morning.'], ['paragraph', 'Dropped']]]);
  });

  test('a save that is answered in the middle of a drag disturbs nothing', async ({ page, browserName }) => {
    const it = await build(page, browserName, { root: bakery() });
    let go;
    const wait = new Promise((resolve) => { go = resolve; });
    await page.route('**/edits', async (route) => { await wait; await route.continue(); });
    await it.canvas.locator('h2').click();
    await it.panel.getByLabel('Text', { exact: true }).fill('Fresh bread');
    await it.drag(it.canvas.locator('p[data-block]').nth(1), it.canvas.locator('h2'), { y: 0.1, drop: false });
    go();
    await page.waitForTimeout(800);
    await expect(page.locator('.build-ghost')).toHaveCount(1);
    await page.mouse.up();
    await expect(page.locator('.build-ghost')).toHaveCount(0);
    await it.saved();
    expect(await it.stored()).toEqual([['section', null, ['paragraph', 'Rye and wheat.'], ['heading', 'Fresh bread'], ['paragraph', 'We bake every morning.']]]);
  });

  test('without a connection: words are kept through a closed page', async ({ page, browserName, context, problems }) => {
    const it = await build(page, browserName, { root: bakery() });
    await it.canvas.locator('p[data-block]').first().dblclick();
    await page.keyboard.press(END);
    await context.setOffline(true);
    await page.keyboard.type(' Offline words');
    await expect(page.locator('[data-problem-saving]')).toBeVisible();
    await expect(page.locator('[data-problem-saving]')).toContainText('kept in this browser');
    // Letters that are still on their way from the frame when the page closes can be lost: a known limit, which "Q" in
    // editor-review-3.spec.js holds. This waits its way past it.
    await expect.poll(() => page.evaluate(() => JSON.stringify(document.querySelector('c-builder, c-editor').saver.now()))).toContain('Offline words');
    await context.setOffline(false);
    await page.route('**/edits', (route) => route.abort());
    page.on('dialog', (dialog) => dialog.accept());
    await page.goto('about:blank');
    await page.unroute('**/edits');
    await go(page, it.id);
    await expect(it.canvas.locator('p[data-block]').first()).toContainText('Offline words');
    await it.saved();
    await has(it, 'Offline words');
    forgetLostRequests(problems);
  });

  test('new paragraphs from a time without a connection are not lost when somebody took away the one before them', async ({ page, browserName, problems }) => {
    const it = await build(page, browserName, { root: bakery() });
    await page.route('**/edits', (route) => route.abort());
    await it.canvas.locator('p[data-block]').last().dblclick();
    await page.keyboard.press(END);
    for (const line of ['First new', 'Second new', 'Third new']) {
      await page.keyboard.press('Enter');
      await page.keyboard.type(line);
    }
    await expect(page.locator('[data-problem-saving]')).toBeVisible();
    // Somebody else, whose connection works.
    const other = await page.context().newPage();
    await other.goto('/dashboard');
    await others(other, it.id, ([{ slots }]) => [{ do: 'remove', block: slots.default[2].id }]);
    await page.unroute('**/edits');
    await expect(page.locator('[data-save]')).toHaveAttribute('data-save', 'saved', { timeout: 30_000 });
    forgetLostRequests(problems);
    await has(it, '["heading","Our bread"],["paragraph","We bake every morning."],["paragraph","First new"],["paragraph","Second new"],["paragraph","Third new"]');
  });

  test('when the sign-in has ended, it is said and the words wait', async ({ page, browserName, context, problems }) => {
    const it = await build(page, browserName, { root: bakery() });
    await it.canvas.locator('p[data-block]').first().dblclick();
    await page.keyboard.press(END);
    const cookies = await context.cookies();
    await context.clearCookies();
    await page.keyboard.type(' Signed out words');
    await expect(page.locator('[data-problem-saving]')).toBeVisible();
    await expect(page.locator('[data-problem-saving] a')).toHaveCount(1);
    // As if they had signed in again in another window.
    await context.addCookies(cookies);
    await page.keyboard.type(' and on');
    await expect(page.locator('[data-save]')).toHaveAttribute('data-save', 'saved');
    await has(it, 'Signed out words and on');
    forgetLostRequests(problems);
  });

  for (const [what, act] of [['put in the trash', (page, id) => api(page, 'POST', `/entries/${id}/trash`, {})]]) {
    test(`when the page is ${what}, it is said`, async ({ page, browserName }) => {
      const it = await build(page, browserName, { root: bakery() });
      await it.canvas.locator('p[data-block]').first().dblclick();
      await page.keyboard.press(END);
      await act(page, it.id);
      await page.keyboard.type(' Words');
      await expect(page.locator('[data-problem-saving]')).toBeVisible();
      await expect(page.locator('[data-problem-saving]')).toContainText('trash');
    });
  }

  test('undo steps back over the page, the panel, the code and a drag, one by one', async ({ page, browserName }) => {
    const it = await build(page, browserName, { root: bakery() });
    const seen = [await words(it)];
    const note = async (part) => { await expect.poll(() => words(it)).toContain(part); seen.push(await words(it)); };
    await it.canvas.locator('p[data-block]').first().dblclick();
    await page.keyboard.press(END);
    await page.keyboard.type('Word');
    await page.keyboard.press('Escape');
    await note('.Word"');
    await it.panel.getByLabel('Text', { exact: true }).fill('From the panel');
    await note('From the panel');
    await page.locator('#build-tab-tree').click();
    await it.tree.getByRole('treeitem', { name: /Rye/ }).click();
    await it.drag(it.canvas.locator('p[data-block]').nth(1), it.canvas.locator('h2'), { y: 0.1 });
    await note('[["section",null,["paragraph","Rye');
    await openCode(page, it);
    await at(it, 'Our bread');
    await page.keyboard.type('X');
    await note('Our breadX');
    expect(new Set(seen).size).toBe(5);
    for (const wanted of seen.slice(0, -1).reverse()) {
      await page.getByRole('button', { name: 'Undo', exact: true }).first().click();
      await it.saved();
      await expect.poll(() => words(it)).toBe(wanted);
    }
    for (const wanted of seen.slice(1)) {
      await page.getByRole('button', { name: /redo|again/i }).first().click();
      await expect.poll(() => words(it)).toBe(wanted);
    }
  });

  test('fast writing with Enter, marks and undo keeps every letter', async ({ page, browserName }) => {
    const it = await build(page, browserName, { root: bakery() });
    await it.canvas.locator('p[data-block]').last().dblclick();
    await page.keyboard.press(END);
    let wanted = '';
    for (let line = 0; line < 8; line += 1) {
      await page.keyboard.press('Enter');
      const one = `Line ${line} with some words`;
      await page.keyboard.type(one);
      wanted += `["paragraph","${one}"]${line < 7 ? ',' : ''}`;
    }
    await it.saved();
    await has(it, wanted);
  });

  test('Enter in the middle of a bold word, and undo, gives the text back', async ({ page, browserName }) => {
    const it = await build(page, browserName, { root: [section(text('One two three', { marks: [{ type: 'bold', from: 4, to: 7 }] }))] });
    const p = it.canvas.locator('p[data-block]');
    await p.first().dblclick();
    await page.keyboard.press(END);
    for (let index = 0; index < 8; index += 1) await page.keyboard.press('ArrowLeft');
    await page.keyboard.press('Enter');
    await expect(p).toHaveCount(2);
    await expect(p.nth(0)).toHaveText('One t');
    await expect(p.nth(1)).toHaveText('wo three');
    await expect(p.nth(1).locator('strong')).toHaveText('wo');
    await page.keyboard.press(`${MOD}+z`);
    await page.keyboard.press(`${MOD}+z`);
    await it.saved();
    await expect.poll(it.stored).toEqual([['section', null, ['paragraph', 'One two three']]]);
  });

  test('Backspace at the start of a text joins it with the one before', async ({ page, browserName }) => {
    const it = await build(page, browserName, { root: bakery() });
    await it.canvas.locator('p[data-block]').first().dblclick();
    await page.keyboard.press(END);
    await page.keyboard.press('Enter');
    await page.keyboard.type('Next');
    for (let index = 0; index < 4; index += 1) await page.keyboard.press('ArrowLeft');
    await page.keyboard.press('Backspace');
    await it.saved();
    await has(it, 'We bake every morning.Next');
  });

  test('a page is not published while half-written code is left out, without a word about it', async ({ page, browserName }) => {
    const it = await build(page, browserName, { root: bakery() });
    await openCode(page, it);
    await at(it, 'morning.</paragraph>');
    await page.keyboard.press('Enter');
    await page.keyboard.type('<paragraph>Half');
    await expect(it.code).toHaveAttribute('aria-invalid', 'true');
    await page.getByRole('button', { name: 'Publish', exact: true }).click();
    await page.waitForTimeout(1500);
    const { status } = await api(page, 'GET', `/entries/${it.id}`);
    await expect(page.getByRole('dialog')).toContainText('Your code isn’t on the page yet');
    expect(status).not.toBe('publish');
  });
});

test.describe('1b. what the next key does', () => {
  test('after undo while writing, the next letters and Backspace go on in the text', async ({ page, browserName }) => {
    const it = await build(page, browserName, { root: bakery() });
    const p = it.canvas.locator('p[data-block]').first();
    await p.dblclick();
    await page.keyboard.press(END);
    await page.keyboard.type(' And cakes');
    await has(it, 'And cakes');
    await page.keyboard.press(`${MOD}+z`);
    await expect(p).toHaveText(/^We bake every morning\.( And)?\s*$/);
    await expect.poll(() => focused(page)).toBe('in the frame: p Text');
    await page.keyboard.press('Backspace');
    await has(it, 'We bake every morning');
  });

  // One Escape is enough, whether the pages to choose from have come by then or not.
  for (const isThere of [true, false]) test(`after a link that was cancelled ${isThere ? 'with' : 'before'} the list of pages, Backspace takes a letter and not the whole text`, async ({ page, browserName }) => {
    const it = await build(page, browserName, { root: bakery() });
    if (!isThere) await page.route('**/dashboard/leads?*', () => {});
    const p = it.canvas.locator('p[data-block]').first();
    await p.dblclick();
    await page.keyboard.press(END);
    await page.keyboard.press(`${MOD}+k`);
    const window = page.locator('#build-address');
    await expect(window).toBeVisible();
    if (isThere) await expect(window.getByRole('option').first()).toBeVisible();
    await page.keyboard.press('Escape');
    await expect.poll(() => focused(page)).toBe('in the frame: p Text');
    await page.keyboard.press('Backspace');
    await has(it, '"We bake every morning"');
    expect(await focused(page)).toBe('in the frame: p Text');
  });

  test('when others make the heading that is being written in smaller, the letters go on', async ({ page, browserName }) => {
    const it = await build(page, browserName, { root: bakery() });
    await it.canvas.locator('h2').dblclick();
    await page.keyboard.press(END);
    await page.keyboard.type(' today');
    await has(it, 'bread today');
    await others(page, it.id, ([{ slots }]) => [{ do: 'set', block: slots.default[0].id, settings: { level: 3 } }]);
    await expect(it.canvas.locator('h3')).toHaveCount(1);
    await page.keyboard.type(' only');
    await page.keyboard.press('Backspace');
    await has(it, 'Our bread today onl');
  });

  test('what others add inside the point that is being written in is shown', async ({ page, browserName }) => {
    const it = await build(page, browserName, { root: [section(element('list', null, [element('list-item', { text: 'Bread' }, [element('list', null, [element('list-item', { text: 'Rye' })])])]))] });
    const point = it.canvas.locator('li[data-block]').first();
    await point.click({ position: { x: 20, y: 8 } });
    await point.dblclick({ position: { x: 20, y: 8 } });
    await expect(it.canvas.locator('[contenteditable]')).toHaveCount(1);
    await others(page, it.id, ([{ slots }]) => [{ do: 'insert', at: { end_of: slots.default[0].slots.default[0].slots.default[0].id }, block: { type: 'core/list-item', props: { text: 'Wheat' } } }]);
    await expect(page.locator('#build-structure')).toContainText('Wheat');
    await page.keyboard.press('Escape');
    await expect(it.canvas.locator('.text')).toContainText('Wheat', { timeout: 4000 });
  });

  test('letters that are put together (as in Japanese) survive a change by others', async ({ page, browserName }) => {
    test.skip(browserName !== 'chromium');
    const it = await build(page, browserName, { root: bakery() });
    await it.canvas.locator('p[data-block]').first().dblclick();
    await page.keyboard.press(END);
    const chrome = await page.context().newCDPSession(page);
    await chrome.send('Input.imeSetComposition', { text: 'に', selectionStart: 1, selectionEnd: 1 });
    await others(page, it.id, ([{ slots }]) => [{ do: 'replace_text', block: slots.default[0].id, text: 'Fresh bread' }]);
    await expect(it.canvas.locator('h2')).toHaveText('Fresh bread');
    await chrome.send('Input.imeSetComposition', { text: 'にほん', selectionStart: 3, selectionEnd: 3 });
    await chrome.send('Input.insertText', { text: '日本' });
    await has(it, 'We bake every morning.日本"');
  });

  test('a text that is too long says so, and what is written after it is not lost in silence', async ({ page, browserName }) => {
    const it = await build(page, browserName, { root: bakery() });
    await it.canvas.locator('p[data-block]').first().dblclick();
    await page.keyboard.press(END);
    // As when it's written, because a test can't paste in Firefox.
    await page.keyboard.insertText('word '.repeat(10_500));
    await expect(page.locator('[data-save]')).toHaveText('Not all of it is saved');
    await expect(page.locator('[data-notices]')).toContainText('50,000');
    await page.keyboard.type('and on');
    await expect(it.canvas.locator('p[data-block]').first()).toContainText('word and on');
    // It's kept, also when the window is closed with it.
    page.on('dialog', (dialog) => dialog.accept());
    await page.reload();
    await expect(page.locator('[data-notices] textarea')).toHaveValue(/word and on$/);
  });
});

test('the core keeps what is new when the one before it is gone', async ({ page, browserName }) => {
  await build(page, browserName, { root: bakery() });
  const kept = await page.evaluate(() => {
    const { book } = document.querySelector('c-builder');
    const [base, mine, theirs] = [0, 0, 0].map(() => structuredClone(book.page));
    mine.root[0].slots.default.push(...['One', 'Two'].map((text, index) => ({ id: `${index}bbbbbbbbb`, type: 'core/paragraph', version: 1, props: { text } })));
    theirs.root[0].slots.default.pop();
    return JSON.stringify(book.ask({ do: 'merge', base, mine, theirs }));
  });
  expect(kept).toContain('Two');
});

test.describe('2. what comes from outside', () => {
  /** Firefox gives nothing of what a test puts in such an event. */
  const noPaste = (browserName) => test.skip(browserName === 'firefox', 'a test can not paste there');
  const drop = (target, data) => target.evaluate((host, data) => {
    const transfer = new DataTransfer();
    for (const [type, value] of Object.entries(data)) transfer.setData(type, value);
    host.dispatchEvent(new ClipboardEvent('paste', { clipboardData: transfer, bubbles: true, cancelable: true }));
  }, data);

  test('pasted HTML is words, and addresses that run something are not kept', async ({ page, browserName }) => {
    noPaste(browserName);
    const it = await build(page, browserName, { root: bakery() });
    await it.canvas.locator('p[data-block]').first().dblclick();
    await page.keyboard.press(END);
    const host = it.canvas.locator('[contenteditable]');
    await drop(host, { 'text/plain': '<img src=x onerror=alert(1)>', 'text/html': '<p>&lt;img src=x onerror=alert(1)&gt;<img src=x onerror=alert(1)><a href="javascript:alert(1)">x</a></p>' });
    await expect(host).toContainText('<img src=x');
    await expect(host.locator('a')).toHaveCount(0);
    expect(await it.canvas.locator('.text img').count()).toBe(0);
    await it.saved();
    await has(it, '<img src=x onerror=alert(1)>');
  });

  test('foreign HTML that a browser puts in by itself (dropped, or by a tool for spelling) costs no words', async ({ page, browserName }) => {
    const it = await build(page, browserName, { root: bakery() });
    await it.canvas.locator('p[data-block]').first().dblclick();
    await page.keyboard.press(END);
    const host = it.canvas.locator('[contenteditable]');
    await host.evaluate(() => document.execCommand('insertHTML', false, ' <a href="javascript:alert(1)">pressed</a> <b>bold</b>'));
    await page.keyboard.type(' and my own words');
    await has(it, 'pressed bold and my own words');
    await expect(host.locator('a')).toHaveCount(0);
  });

  test('a pasted text that is too long, or has a sign that is not a letter, is said and nothing is lost', async ({ page, browserName }) => {
    noPaste(browserName);
    const it = await build(page, browserName, { root: bakery() });
    await it.canvas.locator('p[data-block]').first().dblclick();
    await page.keyboard.press(END);
    const host = it.canvas.locator('[contenteditable]');
    await drop(host, { 'text/plain': ' a\u0007bell\u000bin Word\u2028line' });
    await page.keyboard.type(' own words');
    await has(it, 'abell\\nin Word\\nline own words');
    await page.keyboard.press('Escape');
    expect.soft(await it.canvas.locator('p[data-block]').first().textContent()).toContain('own words');
  });

  test('many lines that are pasted become paragraphs', async ({ page, browserName }) => {
    noPaste(browserName);
    const it = await build(page, browserName, { root: bakery() });
    await it.canvas.locator('p[data-block]').last().dblclick();
    await page.keyboard.press(END);
    await drop(it.canvas.locator('[contenteditable]'), { 'text/plain': '\n\nFirst part.\n\nSecond part.' });
    await it.saved();
    await has(it, '["paragraph","Rye and wheat.First part."],["paragraph","Second part."]');
  });

  test('a link that is asked for refuses an address that runs something', async ({ page, browserName }) => {
    const it = await build(page, browserName, { root: bakery() });
    await it.canvas.locator('p[data-block]').first().dblclick();
    await page.keyboard.press(`${MOD}+k`);
    const field = page.locator('#build-address').getByLabel('Address', { exact: true });
    for (const bad of ['javascript:alert(1)', 'data:text/html,x', ' java\nscript:alert(1)', 'vbscript:x']) {
      await field.fill(bad);
      await page.keyboard.press('Enter');
      await expect(page.locator('#build-address-error')).toBeVisible();
      await expect(field).toHaveAttribute('aria-invalid', 'true');
    }
  });

  test('those who may not change the page get neither the builder nor its frame', async ({ page, browser, browserName, baseURL }) => {
    const it = await build(page, browserName, { root: [section(heading('Secret plan'))], title: 'Not published' });
    for (const role of ['subscriber', 'contributor', 'author', 'editor']) {
      const context = await browser.newContext({ baseURL, extraHTTPHeaders: { 'x-forwarded-for': `10.9.${Math.floor(Math.random() * 250)}.${Math.floor(Math.random() * 250) + 1}` } });
      const other = await context.newPage();
      await join(other, browserName, role, `Some ${role}`);
      for (const path of ['', '/build', '/build/page']) {
        const answer = await other.request.get(`/dashboard/entries/${it.id}${path}`, { maxRedirects: 0 });
        const body = await answer.text();
        // An editor may change everybody's pages.
        const may = role === 'editor';
        // Whoever may is sent from the page to the builder.
        if (may && !path) {
          expect(answer.headers().location, role).toMatch(/\/build$/);
          continue;
        }
        expect([body.includes('Secret plan'), body.includes('Not published') && path !== '/build/page'], `${role} ${path}`).toEqual([may, may && path !== '/build/page']);
      }
      expect((await other.request.get(`/api/v1/entries/${it.id}`)).ok(), role).toBe(role === 'editor');
      await context.close();
    }
    const signedOut = await browser.newContext({ baseURL });
    const nobody = await signedOut.newPage();
    for (const path of ['/build', '/build/page']) expect((await nobody.request.get(`/dashboard/entries/${it.id}${path}`, { maxRedirects: 0 })).status(), path).toBeGreaterThanOrEqual(300);
    await signedOut.close();
  });

  test('a link to the site itself, pressed with the wheel, does not take the page out of the builder', async ({ page, browserName }) => {
    const it = await build(page, browserName, { root: [section(text('Home is here', { marks: [{ type: 'link', from: 0, to: 4, href: '/' }] }))] });
    const link = it.canvas.locator('p[data-block] a');
    await link.click({ button: 'middle' });
    await link.click({ modifiers: [MOD] });
    expect(page.context().pages()).toHaveLength(1);
    await expect(it.canvas.locator('p[data-block]')).toHaveText('Home is here', { timeout: 3000 });
  });

  test('the frame stays where it is, whatever is pressed on the page', async ({ page, browserName }) => {
    await page.context().route('https://example.com/**', (route) => route.abort());
    const it = await build(page, browserName, { root: [section(text('A link here', { marks: [{ type: 'link', from: 2, to: 6, href: 'https://example.com/' }] }), element('button', { text: 'Go', link: 'https://example.com/' }))] });
    const opened = [];
    page.context().on('page', (one) => opened.push(one.url()));
    const link = it.canvas.locator('p[data-block] a');
    await link.click();
    await link.click({ modifiers: [MOD] });
    await link.click({ button: 'middle' });
    await link.click({ modifiers: ['Shift'] });
    await it.canvas.locator('a[data-block]').click({ button: 'middle' });
    await page.waitForTimeout(500);
    expect(opened).toEqual([]);
    await expect(it.canvas.locator('.text')).toContainText('A link here');
  });
});

test.describe('3. without a mouse, and for everyone', () => {
  test('an element is moved, copied, deleted and brought back from the tree, and the focus stays there', async ({ page, browserName }) => {
    const it = await build(page, browserName, { root: bakery() });
    await page.getByRole('tab', { name: 'Structure' }).or(page.locator('#build-tab-tree')).first().click();
    const row = (name) => it.tree.getByRole('treeitem', { name });
    await row(/Rye/).click();
    const log = [];
    const note = async (what) => log.push([what, await focused(page), (await page.locator('[data-announce]').textContent()).trim()]);
    await note('chosen');
    await page.keyboard.press('Alt+ArrowUp');
    await note('moved up');
    await page.keyboard.press(`${MOD}+d`);
    await note('copied');
    await page.keyboard.press('Delete');
    await note('deleted');
    await page.keyboard.press(`${MOD}+z`);
    await note('undone');
    await page.keyboard.press('Escape');
    await note('escape');
    for (const [what, where] of log) expect.soft(where, what).toMatch(/^div/);
    await it.saved();
    expect((await it.stored())[0].slice(2).map(([, words]) => words)).toEqual(['Our bread', 'Rye and wheat.', 'Rye and wheat.', 'We bake every morning.']);
  });

  test('the tools at an element are reached with the keyboard, and the focus is somewhere after each', async ({ page, browserName }) => {
    test.skip(browserName === 'webkit', 'Tab only goes to buttons when somebody turns that on');
    const it = await build(page, browserName, { root: bakery() });
    await it.canvas.locator('p[data-block]').first().click();
    await expect(it.canvas.getByRole('toolbar')).toBeVisible();
    const log = [];
    const seen = [];
    // When the page is drawn anew right after the click, Firefox begins at the top of it, with the links there.
    for (let turn = 0; turn < 20 && !seen.at(-1)?.includes('Move: Text'); turn += 1) { await page.keyboard.press('Tab'); seen.push(await focused(page)); }
    expect(seen.join()).toContain('Move: Text');
    for (const name of [/down/i, /copy|duplicate/i, /remove|delete/i]) {
      const button = it.canvas.getByRole('toolbar').getByRole('button', { name });
      await button.focus();
      await page.keyboard.press('Enter');
      await page.waitForTimeout(400);
      log.push([String(name), await focused(page), (await page.locator('[data-announce]').textContent()).trim()]);
    }
    for (const [what, where] of log) expect.soft(where, what).toMatch(/button/);
  });

  test('the keyboard can lift something and carry it (the move button)', async ({ page, browserName }) => {
    const it = await build(page, browserName, { root: bakery() });
    await it.canvas.locator('p[data-block]').last().click();
    const grip = it.canvas.getByRole('toolbar').getByRole('button').first();
    await expect(grip).toHaveAccessibleName('Move: Text');
    await grip.focus();
    await page.keyboard.press('Enter');
    await expect(page.locator('.build-ghost')).toHaveCount(1);
    await expect(page.locator('[data-announce]')).toContainText('Lifted: Text');
    await page.keyboard.press('ArrowUp');
    await expect(page.locator('[data-announce]')).toContainText('We bake every morning.');
    await page.keyboard.press('Enter');
    await expect(page.locator('.build-ghost')).toHaveCount(0);
    await expect.poll(async () => (await it.stored())[0].slice(2).map(([, words]) => words)).toEqual(['Our bread', 'Rye and wheat.', 'We bake every morning.']);
    await expect.poll(() => focused(page)).toBe('in the frame: button Move: Text');
    // And Escape leaves it where it was.
    await page.keyboard.press('Enter');
    await expect(page.locator('.build-ghost')).toHaveCount(1);
    await page.keyboard.press('ArrowUp');
    await page.keyboard.press('Escape');
    await expect(page.locator('.build-ghost')).toHaveCount(0);
    await it.saved();
    expect((await it.stored())[0][3][1]).toBe('Rye and wheat.');
  });

  test('closing what is opened gives the focus back', async ({ page, browserName }) => {
    const it = await build(page, browserName, { root: bakery() });
    await it.canvas.locator('p[data-block]').first().dblclick();
    await page.keyboard.press(`${MOD}+a`);
    await page.keyboard.press(`${MOD}+k`);
    await expect(page.locator('#build-address')).toBeVisible();
    await page.keyboard.press('Escape');
    await page.waitForTimeout(200);
    expect.soft(await focused(page)).toContain('in the frame');
    await page.keyboard.press('Escape');
    const plus = it.canvas.getByRole('button', { name: /after/i });
    await plus.focus();
    await page.keyboard.press('Enter');
    await expect(page.locator('#build-adder')).toBeVisible();
    await page.keyboard.press('Escape');
    await page.waitForTimeout(200);
    await expect(page.locator('#build-adder')).toBeHidden();
    expect.soft(await focused(page)).toContain('in the frame');
  });
});

test.describe('3b. small windows', () => {
  for (const [width, height] of [[390, 844], [360, 740], [320, 640], [640, 400]]) {
    test(`${width} by ${height}: everything is inside, and the words can be read`, async ({ page, browserName }) => {
      const it = await build(page, browserName, { root: bakery() });
      await page.setViewportSize({ width, height });
      await page.reload();
      await expect(page.locator('c-builder[data-ready]')).toBeAttached();
      const outside = await page.locator('.build-top, .build-bar').evaluateAll((all) => all.flatMap((one) => [...one.querySelectorAll('a, button, input')]).filter((one) => one.checkVisibility({ visibilityProperty: true }) && !one.closest('[popover]')).filter((one) => { const { left, right, width: wide } = one.getBoundingClientRect(); return wide > 1 && (left < -1 || right > innerWidth + 1); }).map((one) => one.getAttribute('aria-label') ?? one.textContent.trim()));
      const scale = await page.locator('.build-frame').evaluate((one) => new DOMMatrix(getComputedStyle(one).transform).a);
      const letter = scale * await it.canvas.locator('p[data-block]').first().evaluate((one) => parseFloat(getComputedStyle(one).fontSize));
      expect.soft(outside).toEqual([]);
      expect.soft(letter).toBeGreaterThan(11);
    });
  }
});

test.describe('4. the same everywhere', () => {
  test('what is made in the page, in the panel and as code is stored alike, with spaces, lines and signs', async ({ page, browserName }) => {
    const said = 'A  b < c & "d" {e} 🍞 `f` \\ g';
    const it = await build(page, browserName, { root: [section(text('x'), text('x'), text('x'))] });
    const p = it.canvas.locator('p[data-block]');
    await p.nth(0).dblclick();
    await page.keyboard.press(`${MOD}+a`);
    await page.keyboard.type(said);
    await page.keyboard.press('Shift+Enter');
    await page.keyboard.type('second');
    await page.keyboard.press('Escape');
    await page.locator('#build-tab-tree').click();
    await it.tree.getByRole('treeitem').nth(2).click();
    await it.panel.getByLabel('Text', { exact: true }).fill(`${said}\nsecond`);
    await it.saved();
    const before = await it.stored();
    expect.soft(before[0][2][1]).toBe(before[0][3][1]);
    await openCode(page, it);
    const code = await it.code.inputValue();
    const lines = code.split('\n');
    const own = lines.slice(1, lines.findIndex((line, index) => index > 0 && line.includes('</paragraph>')) + 1).join('\n');
    await it.code.fill(code.replace('  <paragraph>x</paragraph>', own));
    await expect(it.code).toHaveAttribute('aria-invalid', 'false');
    await it.saved();
    const after = await it.stored();
    expect(after[0][4][1]).toBe(before[0][2][1]);
    // And it's the same after it's read again.
    await page.reload();
    await expect(page.locator('c-builder[data-ready]')).toBeAttached();
    expect(await it.stored()).toEqual(after);
  });

  test('the published page looks as it did in the builder', async ({ page, browserName }) => {
    const root = [
      section(heading('Our bread', 1), text('We bake every morning, and the dough rests through the night.'), element('button', { text: 'Order', link: '/about' })),
      section(element('grid', null, [text('Rye'), text('Wheat'), element('container', null, [heading('Inside', 3), text('Boxed')])])),
      section(element('list', null, [element('list-item', { text: 'One' }, [element('list', null, [element('list-item', { text: 'Deeper' })])]), element('list-item', { text: 'Two' })]), element('quote', null, [text('Lovely.')]), text('A line\nand another')),
      element('section', { width: 'full' }, [element('columns', null, [])].slice(1)),
    ];
    const it = await build(page, browserName, { root });
    // Measured with the site's own letters: those of the computer stand in until they are here.
    const measure = (where) => where.evaluate(async () => {
      const main = document.querySelector('.text'); main.getBoundingClientRect(); await document.fonts.ready;
      const all = main.querySelectorAll('section, h1, h2, h3, p, li, ul, a, blockquote, div');
      return [...all].filter((one) => one.getClientRects().length).map((one) => { const { left, top, width, height } = one.getBoundingClientRect(); const start = main.getBoundingClientRect().top; const { fontSize, color, backgroundColor } = getComputedStyle(one); return [one.tagName, ...[left, top - start, width, height].map(Math.round), fontSize, color, backgroundColor].join(' '); });
    });
    const frame = page.frames().find((one) => one.url().includes('/build/page'));
    for (const [name, size] of [['base', 1200], ['tablet', 820], ['phone', 390]]) {
      await page.setViewportSize({ width: 1000, height: 900 });
      await page.locator(`[name="width"][value="${name}"]`).check({ force: true });
      await expect.poll(() => frame.evaluate(() => innerWidth)).toBe(size);
      const inBuilder = await measure(frame);
      const other = await page.context().newPage();
      await other.setViewportSize({ width: size, height: 900 });
      await other.goto(`/dashboard/entries/${it.id}/preview`);
      const inner = other.frames().length > 1 ? other.frames()[1] : other.mainFrame();
      await other.waitForTimeout(500);
      const live = await inner.locator('.text').count() ? await measure(inner) : [];
      const different = inBuilder.map((one, index) => [one, live[index]]).filter(([one, two]) => one !== two);
      expect.soft(different, `${name}, before it's published`).toEqual([]);
      await other.close();
    }
    await api(page, 'POST', `/entries/${it.id}/publish`, { version: (await api(page, 'GET', `/entries/${it.id}`)).version });
    const { url, slug } = await api(page, 'GET', `/entries/${it.id}`);
    await expect(page.getByRole('button', { name: 'Publish changes' })).toBeVisible();
    for (const [name, size] of [['base', 1200], ['tablet', 820], ['phone', 390]]) {
      await page.locator(`[name="width"][value="${name}"]`).check({ force: true });
      await expect.poll(() => frame.evaluate(() => innerWidth)).toBe(size);
      const inBuilder = await measure(frame);
      const other = await page.context().newPage();
      await other.setViewportSize({ width: size, height: 900 });
      await other.goto(url ?? `/${slug}`);
      const live = await measure(other);
      expect.soft(live, name).toEqual(inBuilder);
      await other.close();
    }
  });
});

// Everything works on large pages, and what was written is stored. How long it takes is written down and judged by a person, because it
// says as much about the machine as about us. `MEASURE=1` also does it with a processor that is six times slower.
test.describe('5. large pages on a slow machine', () => {
  for (const [count, slower] of [[500, 1], [500, 6], [2000, 1], [2000, 6]]) {
    test(`${count} elements, ${slower} times slower`, async ({ page, browserName }) => {
      test.skip(browserName !== 'chromium');
      test.skip(slower > 1 && !process.env.MEASURE, 'MEASURE asks for it');
      test.setTimeout(240_000);
      const each = 'We bake every morning, and the dough rests through the night.';
      const sections = count / 10;
      const root = Array.from({ length: sections }, (_, index) => section(heading(`Bread ${index}`), element('container', null, [text(each), text(each), text(each)]), element('container', null, [text(each), text(each), text(each)])));
      const it = await build(page, browserName, { root });
      const chrome = await page.context().newCDPSession(page);
      await chrome.send('Emulation.setCPUThrottlingRate', { rate: slower });
      const began = Date.now();
      await page.reload();
      await expect(page.locator('c-builder[data-ready]')).toBeAttached({ timeout: 120_000 });
      const ready = Date.now() - began;
      const measured = {};
      await page.evaluate(() => { globalThis.long = []; new PerformanceObserver((list) => globalThis.long.push(...list.getEntries().map(({ duration }) => Math.round(duration)))).observe({ type: 'longtask' }); });
      const during = async (name, act) => {
        await page.evaluate(() => { globalThis.long = []; });
        const start = Date.now();
        await act();
        const took = Date.now() - start;
        await page.waitForTimeout(400);
        const long = await page.evaluate(() => globalThis.long);
        measured[name] = `${took} ms, longest block ${Math.max(0, ...long)} ms of ${long.length}`;
      };
      const p = it.canvas.locator('p[data-block]').nth(3);
      await during('choose', async () => { await p.click(); await expect(it.panel.getByLabel('Text', { exact: true })).toBeVisible(); });
      await during('10 letters in the panel', () => it.panel.getByLabel('Text', { exact: true }).pressSequentially('abcdefghij'));
      await p.dblclick();
      // The word that a double press chooses would be written over.
      await page.keyboard.press(process.platform === 'darwin' ? 'Meta+ArrowDown' : 'Control+End');
      await during('10 letters on the page', () => page.keyboard.type('abcdefghij'));
      await page.keyboard.press('Escape');
      await during('open the code', async () => { await page.keyboard.press(`${MOD}+e`); await expect(it.code).toBeVisible(); });
      await at(it, 'Bread 1');
      await during('10 letters in the code', () => page.keyboard.type('abcdefghij'));
      const profile = async (name, act) => {
        await chrome.send('Profiler.enable');
        await chrome.send('Profiler.start');
        await during(name, act);
        const { profile: { nodes, samples, timeDeltas } } = await chrome.send('Profiler.stop');
        const own = new Map();
        const known = new Map(nodes.map((node) => [node.id, node.callFrame]));
        samples.forEach((id, index) => { const { functionName, url } = known.get(id); const key = `${functionName} ${url.split('/').pop()}`; own.set(key, (own.get(key) ?? 0) + timeDeltas[index] / 1000); });
        console.log(name, [...own].sort((one, two) => two[1] - one[1]).slice(0, 7).map(([key, time]) => `${key}: ${Math.round(time)}`).join(', '));
      };
      const to = it.canvas.locator('p[data-block]').nth(1);
      await profile('lift and carry, with the code', () => it.drag(p, to, { y: 0.1, drop: false }));
      await profile('let go, with the code', async () => { await page.mouse.up(); await expect(page.locator('.build-ghost')).toHaveCount(0); });
      await page.keyboard.press(`${MOD}+e`);
      await profile('lift and carry', () => it.drag(p, to, { y: 0.1, drop: false }));
      await profile('let go', async () => { await page.mouse.up(); await expect(page.locator('.build-ghost')).toHaveCount(0); });
      await during('undo', async () => { await page.getByRole('button', { name: 'Undo', exact: true }).first().click(); });
      console.log(`SIZE ${count} x${slower}: ready ${ready} ms`, JSON.stringify(measured, null, 1), 'memory', await page.evaluate(() => Math.round(performance.memory.usedJSHeapSize / 1e6)));
      await expect(page.locator('[data-save]')).toHaveAttribute('data-save', 'saved', { timeout: 60_000 });
      // What was written in the panel, on the page and in the code.
      expect(JSON.stringify(await it.stored()).match(/abcdefghij/g)).toHaveLength(3);
    });
  }
});

test('a picture that takes a while to send goes where it was chosen for', async ({ page, browserName }) => {
  const start = await build(page, browserName, { root: [] });
  const { id: old } = await put(page, photo('old.png'));
  const { id } = await api(page, 'POST', '/content/page', { title: 'Loaves', slug: `loaves-${crypto.randomUUID()}`, content: { root: [section(element('picture', { picture: old, description: 'One' }), element('picture', { picture: old, description: 'Two' }))] } });
  void start;
  await go(page, id);
  const it = on(page, id);
  await page.locator('#build-tab-tree').click();
  const rows = it.tree.getByRole('treeitem', { name: /Picture/ });
  await rows.nth(0).click();
  await it.panel.getByRole('button', { name: 'Choose another picture' }).click();
  let arrive;
  const wait = new Promise((resolve) => { arrive = resolve; });
  await page.route('**/api/v1/media?name=*', async (route) => { await wait; await route.continue(); });
  await bring(page, photo('new.png'));
  await expect(page.locator('#picker')).toBeHidden();
  await rows.nth(1).click();
  arrive();
  const pictures = async () => (await api(page, 'GET', `/entries/${id}`)).content.root[0].slots.default.map(({ props }) => (props.picture === old ? 'old' : 'new'));
  await expect.poll(async () => (await pictures()).includes('new')).toBe(true);
  expect(await pictures()).toEqual(['new', 'old']);
});
