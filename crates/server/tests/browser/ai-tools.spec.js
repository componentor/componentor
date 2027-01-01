// The tools that an open page of the dashboard offers to an AI in the browser (record 0005, decision 39a). Chromium has the real
// thing behind a flag, so these tests use that, and no stand-in. The other browsers show that nothing is different without it.
import { api, build, element, go, on } from './building.js';
import { expect, join, signOut, test } from './support.js';

test.use({ launchOptions: async ({ browserName }, use) => use(browserName === 'chromium' ? { args: ['--enable-features=WebMCP'] } : {}) });

/** What an AI in the browser sees and does. */
const names = (page) => page.evaluate(async () => (await document.modelContext.getTools()).map(({ name }) => name));
const has = (page, name) => expect.poll(() => names(page)).toContain(name);
const call = (page, name, input = {}) => page.evaluate(async ([name, input]) => {
  const tool = (await document.modelContext.getTools()).find((one) => one.name === name);
  return JSON.parse(await document.modelContext.executeTool(tool, input));
}, [name, input]);
const entryOf = (page, id) => api(page, 'GET', `/entries/${id}`);
const words = (text) => element('section', undefined, [element('paragraph', { text })]);
const idOf = async (page, id, type) => {
  const find = (all) => all.flatMap((one) => [one, ...find(one.slots?.default ?? [])]);
  return find((await entryOf(page, id)).content.root).find((one) => one.type === `core/${type}`).id;
};
/** A post in the writing editor. */
async function write(page, browserName, role = 'administrator') {
  await join(page, browserName, role, 'Kari Baker');
  const { id } = await api(page, 'POST', '/content/post', { title: 'Rye', slug: `rye-${crypto.randomUUID()}`, content: { root: [element('paragraph', { text: 'Old words' })] } });
  await page.goto(`/dashboard/entries/${id}`);
  await expect(page.locator('c-editor[data-ready]')).toBeAttached();
  return id;
}
const saved = (page) => expect(page.locator('[data-save]')).toHaveAttribute('data-save', 'saved');

test.describe('in a browser with tools', () => {
  test.skip(({ browserName }) => browserName !== 'chromium', 'no other browser has them yet');

  test('a page offers what belongs there, said once for all AI tools', async ({ page, browserName }) => {
    const it = await build(page, browserName, { root: [words('Bread')] });
    await has(page, 'write_page');
    const all = await page.evaluate(async () => (await document.modelContext.getTools()).map(({ name, description, inputSchema, annotations }) => ({ name, description, inputSchema: String(inputSchema?.properties ? JSON.stringify(inputSchema) : inputSchema), hints: { reads: annotations.readOnlyHint, asks: annotations.consequentialHint, others: annotations.untrustedContentHint } })));
    const one = (name) => all.find((tool) => tool.name === name);
    expect(all.every(({ name, description }) => name.length <= 30 && description.length <= 500)).toBe(true);
    expect(one('trash_content').hints).toEqual({ reads: false, asks: true, others: true });
    expect(one('get_content').hints).toEqual({ reads: true, asks: false, others: true });
    expect(one('get_content').inputSchema).toContain(it.id);
    // This site doesn't let AI tools publish. One that does is in setup.spec.js.
    for (const never of ['publish_content', 'get_preview', 'get_upload_address', 'create_content', 'place_menu', 'trash_picture']) expect(all.map(({ name }) => name)).not.toContain(never);
    // The page that is shown in the builder is shut off, and can offer nothing.
    const frame = page.frames().find((one) => one !== page.mainFrame());
    expect(await frame.evaluate(async () => {
      try {
        await document.modelContext.registerTool({ name: 'x', description: 'x', inputSchema: { type: 'object' }, execute: async () => 1 });
        return 'offered';
      } catch (error) { return error.name; }
    })).toBe('NotAllowedError');
    // Pages about people, connections and updates have none.
    for (const path of ['/dashboard/users', '/dashboard/settings/connections']) {
      await page.goto(path);
      await expect(page.locator('body')).not.toHaveAttribute('data-tools');
      expect(await names(page)).toEqual([]);
    }
  });

  test('a change is on the open page at once, saved, marked, and undone as one step', async ({ page, browserName }) => {
    const it = await build(page, browserName, { root: [words('Bread')] });
    await has(page, 'write_page');
    const { text, version } = await call(page, 'get_content', { id: it.id, view: 'text' });
    const next = text.replace('Bread', 'Rye bread').replace('</section>', '<paragraph>Every day</paragraph><button link="/about">Come by</button></section>');
    const answer = await call(page, 'write_page', { id: it.id, version, text: next });
    expect(answer).toMatchObject({ saved: true, id: it.id });
    expect(answer.inserted).toHaveLength(2);
    await expect(it.canvas.getByText('Rye bread')).toBeVisible();
    await expect(it.canvas.getByText('Come by')).toBeVisible();
    await it.saved();
    await expect(page.locator('[data-marked]')).toBeVisible();
    const { changes } = await api(page, 'GET', `/entries/${it.id}/history`);
    expect(JSON.stringify(changes[0])).toContain('Tool in the browser');
    // The next one goes on from what it got back.
    expect(await call(page, 'edit_content', { id: it.id, version: answer.version, edits: [{ do: 'set_title', title: 'Open now' }] })).toMatchObject({ saved: true });
    await expect(page.locator('[data-title]')).toHaveValue('Open now');
    await page.locator('[data-do="undo"]').first().click();
    await expect(it.canvas.getByText('Come by')).toHaveCount(0);
    await expect(it.canvas.getByText('Every day')).toHaveCount(0);
    await it.saved();
    expect(await it.stored()).toEqual([['section', null, ['paragraph', 'Bread']]]);
  });

  test('what somebody writes while a tool works is kept, and is theirs', async ({ page, browserName }) => {
    const it = await build(page, browserName, { root: [words('Bread'), words('Below')] });
    await has(page, 'edit_content');
    const { version } = await call(page, 'get_content', { id: it.id });
    const below = (await entryOf(page, it.id)).content.root[1].slots.default[0].id;
    // The site takes its time over the first plan, and they go on writing.
    let hold;
    const waits = new Promise((done) => { hold = done; });
    let isAsked;
    const asked = new Promise((done) => { isAsked = done; });
    await page.route('**/dashboard/tools/edit_content', async (route) => {
      const response = await route.fetch({ headers: { ...await route.request().allHeaders(), 'sec-fetch-site': 'same-origin' } });
      isAsked();
      await waits;
      await route.fulfill({ response });
    });
    await it.canvas.getByText('Bread', { exact: true }).click();
    await it.canvas.getByText('Bread', { exact: true }).dblclick();
    await page.keyboard.press('End');
    const done = call(page, 'edit_content', { id: it.id, version, edits: [{ do: 'replace_text', block: below, text: 'By a tool' }] });
    await asked;
    await page.keyboard.type(' and butter');
    await expect(it.canvas.getByText('Bread and butter')).toBeVisible();
    await it.saved();
    hold();
    expect(await done).toMatchObject({ saved: true });
    await expect(it.canvas.getByText('By a tool')).toBeVisible();
    expect(await it.stored()).toEqual([['section', null, ['paragraph', 'Bread and butter']], ['section', null, ['paragraph', 'By a tool']]]);
    const { changes } = await api(page, 'GET', `/entries/${it.id}/history`);
    const by = changes.map(({ by }) => by.kind);
    expect(by[0]).toBe('mcp_client');
    expect(by.slice(1)).not.toContain('mcp_client');
  });

  test('without a connection, a tool hears that nothing is saved, and the words stay', async ({ page, browserName, problems }) => {
    const id = await write(page, browserName);
    await has(page, 'edit_content');
    const { version } = await call(page, 'get_content', { id });
    const block = await idOf(page, id, 'paragraph');
    await page.route(`**/api/v1/entries/${id}/edits`, (route) => route.abort());
    await page.locator('[data-text]').click();
    await page.keyboard.type('Mine. ');
    const answer = await call(page, 'edit_content', { id, version, edits: [{ do: 'remove', block }] });
    expect(answer).toMatchObject({ failed: true });
    expect(answer.error.message).toContain('not saved yet');
    await expect(page.locator('[data-text]')).toContainText('Mine.');
    await page.unroute(`**/api/v1/entries/${id}/edits`);
    // The live connection can have said so already, and then there's no button to press any more.
    await page.evaluate(() => dispatchEvent(new Event('online')));
    await saved(page);
    expect(JSON.stringify((await entryOf(page, id)).content)).toContain('Mine.');
    problems.splice(0, Infinity, ...problems.filter((text) => !/net::ERR/.test(text)));
  });

  test('the writing editor shows it, marks it, and undoes it as one step', async ({ page, browserName }) => {
    const id = await write(page, browserName);
    await has(page, 'edit_content');
    const { version } = await call(page, 'get_content', { id });
    const block = await idOf(page, id, 'paragraph');
    const answer = await call(page, 'edit_content', { id, version, edits: [
      { do: 'replace_text', block, text: 'New words' }, { do: 'insert', block: { type: 'core/heading', props: { text: 'Flour', level: 2 } }, at: { after: block } }, { do: 'set_title', title: 'Rye bread' },
    ] });
    expect(answer).toMatchObject({ saved: true });
    const text = page.locator('[data-text]');
    await expect(text).toContainText('New words');
    await expect(page.locator('textarea[data-title], input[data-title]').first()).toHaveValue('Rye bread');
    await expect(page.locator('.mark').first()).toContainText('In the browser of Kari Baker');
    await text.click();
    await page.locator('[data-tool="undo"]').click();
    await expect(text).toHaveText('Old words');
    await saved(page);
    expect(JSON.stringify((await entryOf(page, id)).content)).not.toContain('Flour');
  });

  test('what isn’t only in a draft is asked about, a no is a no, and a question goes away when nobody waits for it', async ({ page, browserName }) => {
    const it = await build(page, browserName, { root: [words('Bread')] });
    await has(page, 'trash_content');
    const dialog = page.getByRole('alertdialog', { name: 'Move “Our bakery” to the trash?' });
    const stopped = page.evaluate(async (id) => {
      const stop = new AbortController();
      window.stopTool = () => stop.abort();
      const tool = (await document.modelContext.getTools()).find((one) => one.name === 'trash_content');
      try {
        return await document.modelContext.executeTool(tool, { id }, { signal: stop.signal });
      } catch (error) { return error.name; }
    }, it.id);
    await expect(dialog).toBeVisible();
    await page.evaluate(() => window.stopTool());
    await expect(dialog).toHaveCount(0);
    await stopped;
    expect((await entryOf(page, it.id)).status).toBe('draft');
    // The keyboard is on no, for whoever was typing when it came.
    const no = call(page, 'trash_content', { id: it.id });
    await expect(dialog.getByRole('button', { name: 'No' })).toBeFocused();
    await page.keyboard.press('Enter');
    expect((await no).error.message).toContain('said no');
    expect((await entryOf(page, it.id)).status).toBe('draft');
    const yes = call(page, 'trash_content', { id: it.id });
    await dialog.getByRole('button', { name: 'Move to trash' }).click();
    await yes;
    expect((await entryOf(page, it.id)).status).toBe('trash');
  });

  test('whoever may not gets no such tool, and the site refuses it anyway', async ({ page, browserName }) => {
    await join(page, browserName, 'contributor', 'Per Writer');
    await page.goto('/dashboard/content/post');
    await has(page, 'find_content');
    const offered = await names(page);
    expect(offered).toContain('create_content');
    expect(offered).not.toContain('publish_content');
    expect(offered).not.toContain('create_content_type');
    const me = await page.locator('body').getAttribute('data-person');
    const ask = (name, args, person = me) => page.evaluate(async ([name, args, person]) => {
      const answer = await fetch(`/dashboard/tools/${name}`, { method: 'POST', headers: { 'content-type': 'application/json', 'x-person': person }, body: JSON.stringify({ arguments: args, agreed: true }) });
      return { status: answer.status, json: await answer.json() };
    }, [name, args, person]);
    const { answer } = (await ask('create_content', { type: 'post', title: 'Mine' })).json;
    expect((await ask('publish_content', { id: answer.id, version: answer.version })).json).toMatchObject({ failed: true });
    expect((await ask('get_site', {}, crypto.randomUUID())).status).toBe(409);
    expect((await ask('get_preview', { id: answer.id })).status).toBe(404);
  });

  test('nothing is offered any more when they sign out', async ({ page, browserName, context }) => {
    await join(page, browserName, 'administrator', 'Kari Baker');
    await page.goto('/dashboard/content/page');
    await has(page, 'find_content');
    const other = await context.newPage();
    await other.goto('/dashboard/media');
    await has(other, 'find_pictures');
    await signOut(page, 'Kari Baker');
    expect(await names(page)).toEqual([]);
    await other.bringToFront();
    await expect.poll(() => names(other).catch(() => ['on its way'])).toEqual([]);
  });

  test('the newest shape of it works too, where a browser has only that', async ({ playwright, browserName, baseURL }) => {
    const browser = await playwright.chromium.launch({ args: ['--enable-experimental-web-platform-features'] });
    const page = await browser.newPage({ baseURL, reducedMotion: 'reduce', extraHTTPHeaders: { 'x-forwarded-for': '10.7.7.7' } });
    // This one has both, and shows the same tools in both. So the older one is only for the test.
    await page.addInitScript(() => {
      window.older = document.modelContext;
      Object.defineProperty(document, 'modelContext', { value: undefined });
    });
    const id = await write(page, browserName);
    const tools = () => page.evaluate(async () => (await window.older.getTools()).map(({ name }) => name));
    await expect.poll(tools).toContain('edit_content');
    const { version, outline } = await page.evaluate(async (id) => JSON.parse(await window.older.executeTool((await window.older.getTools()).find(({ name }) => name === 'get_content'), { id })), id);
    expect(outline[0].text).toBe('Old words');
    const answer = await page.evaluate(async (input) => JSON.parse(await window.older.executeTool((await window.older.getTools()).find(({ name }) => name === 'edit_content'), input)), { id, version, edits: [{ do: 'replace_text', block: outline[0].id, text: 'New words' }] });
    expect(answer).toMatchObject({ saved: true });
    await expect(page.locator('[data-text]')).toHaveText('New words');
    await browser.close();
  });

  test('many letters come in parts', async ({ page, browserName }) => {
    const it = await build(page, browserName, { root: [element('section', undefined, [...Array(30)].map((_, at) => element('paragraph', { text: `${at} ${'bread '.repeat(20)}` })))] });
    await has(page, 'get_content');
    const first = await call(page, 'get_content', { id: it.id, view: 'text' });
    expect(first.of).toBeGreaterThan(2);
    expect(first.text.length).toBeLessThanOrEqual(1500);
    const last = await call(page, 'get_content', { id: it.id, view: 'text', part: first.of });
    expect(last.text).toContain('29 bread');
  });
});

test('a browser without them loads nothing more and shows nothing', async ({ page, browserName }) => {
  test.skip(browserName === 'chromium', 'this one has them here');
  const asked = [];
  page.on('request', (request) => asked.push(new URL(request.url()).pathname));
  const it = await build(page, browserName, { root: [words('Bread')] });
  await expect(it.canvas.locator('#content').getByText('Bread', { exact: true })).toBeVisible();
  expect([...new Set(asked)].filter((path) => path.startsWith('/dashboard/ai/') || path.startsWith('/dashboard/tools')).sort()).toEqual(['/dashboard/ai/browser.js', '/dashboard/ai/offer.js']);
  await go(page, it.id);
  await on(page, it.id).saved();
});
