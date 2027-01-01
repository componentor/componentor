// What others change while a page is open: marks on what AI tools did, the text that someone is writing in, lists, and
// the connection itself.
import { check, expect, forgetLostRequests, join, PHONE, press, signOut, test } from './support.js';
import { connect } from './tool.js';

const paragraph = (text) => ({ type: 'core/paragraph', props: { text } });
const list = (...items) => ({ type: 'core/list', props: { ordered: false }, slots: { default: items.map((text) => ({ type: 'core/list-item', props: { text } })) } });

/** Ask the API as the person who is signed in on this page. */
const api = (page, method, path, body) => page.evaluate(async ([method, path, body]) => {
  const headers = body ? { 'content-type': 'application/json' } : {};
  const answer = await fetch(`/api/v1${path}`, { method, headers, body: body && JSON.stringify(body) });
  return answer.json();
}, [method, path, body]);

const ready = (page) => expect(page.locator('c-editor[data-ready]')).toBeAttached();
const text = (page) => page.getByRole('textbox', { name: 'Content' });
const saved = (page) => expect(page.locator('[data-save]')).toHaveText('Saved');
const mark = (page, words) => page.locator('.mark').filter({ hasText: words });
const button = (page, words, name) => mark(page, words).getByRole('button', { name: new RegExp(`^${name}`) });
const answer = (page, words, name) => button(page, words, name).click();
const left = (page, count) => expect(page.locator('[data-review] b')).toHaveText(count === 1 ? '1 change by AI' : `${count} changes by AI`);
/** The words that are marked as new in the text itself. */
const highlighted = (page) => page.evaluate(() => [...(CSS.highlights.get('by-ai') ?? [])].map((range) => range.toString()));

/** Put the cursor after `offset` characters of the line with these words. */
const caret = async (page, words, offset = words.length) => {
  const line = text(page).getByText(words, { exact: true });
  await line.click();
  await line.evaluate((line, offset) => {
    const node = document.createTreeWalker(line, NodeFilter.SHOW_TEXT).nextNode();
    getSelection().setBaseAndExtent(node, offset, node, offset);
  }, offset);
};
/** The text before the cursor in its line. */
const beforeCaret = (page) => page.evaluate(() => {
  const { focusNode, focusOffset } = getSelection();
  const range = document.createRange();
  range.setStart(focusNode.parentElement.closest('[data-block]'), 0);
  range.setEnd(focusNode, focusOffset);
  return range.toString();
});
const replace = (block, words) => ({ do: 'replace_text', block: block.id, text: words });

/** Someone with a tool, and an entry of theirs that is open. */
async function open(page, { browserName, request, baseURL }, root, { title = 'Opening hours', name = 'Garden Helper' } = {}) {
  await join(page, browserName, 'editor', 'Kari Writer');
  const call = await connect(page, request, baseURL, name);
  await page.goto('/dashboard');
  const entry = await api(page, 'POST', '/content/post', { title, content: { root } });
  await page.goto(`/dashboard/entries/${entry.id}`);
  await ready(page);
  /** Let the tool change it, from what it is now. */
  const edit = async (...edits) => {
    const { version } = await call('get_content', { id: entry.id });
    const said = await call('edit_content', { id: entry.id, version, edits });
    expect(said.error).toBeUndefined();
    return said;
  };
  const blocks = entry.content.root;
  return { call, edit, entry, blocks, stored: () => api(page, 'GET', `/entries/${entry.id}`) };
}

test('what an AI tool changes shows at once, with marks to keep or undo', async ({ page, browserName, request, baseURL }) => {
  const { edit, blocks, stored } = await open(page, { browserName, request, baseURL }, [
    paragraph('Come and visit us in the old town, by the harbour.'), list('Monday to Friday: 07:00 to 17:00', 'Saturday: 10:00 to 16:00', 'Sunday: closed'),
    paragraph('We take no cards.'), paragraph('Welcome!'),
  ]);
  const [first, hours, cards, last] = blocks;
  const saturday = hours.slots.default[1];
  await edit(
    { do: 'replace_text', block: saturday.id, text: 'Saturday: 10:00 to 14:00' },
    { do: 'remove', block: cards.id },
    { do: 'insert', at: { after: first.id }, block: paragraph('We are closed on 24 December.') },
    { do: 'set_title', title: 'Opening hours and address' },
  );
  await expect(mark(page, 'removed this')).toContainText('We take no cards.');
  await left(page, 4);
  await expect(page.getByRole('textbox', { name: 'Title' })).toHaveValue('Opening hours and address');
  await expect(text(page)).toContainText('We are closed on 24 December.');
  await expect(text(page)).not.toContainText('cards');
  await expect(page.locator('.mark small').first()).toHaveText('Connected by Kari Writer');
  expect(await highlighted(page)).toEqual(expect.arrayContaining(['We are closed on 24 December.']));
  await check(page, 'marks');
  await page.setViewportSize({ width: 1280, height: 800 });

  await answer(page, 'removed this', 'Undo');
  await expect(text(page)).toContainText('We take no cards.');
  await left(page, 3);
  await check(page, 'marks-undone');
  await page.setViewportSize({ width: 1280, height: 800 });
  await answer(page, 'Undone by you', 'Do it again');
  await expect(text(page)).not.toContainText('cards');
  await expect(mark(page, 'cards')).toHaveCount(0);

  await answer(page, 'changed the text', 'Keep');
  await left(page, 2);
  // Kept is kept, also after the page is opened again.
  await page.reload();
  await ready(page);
  await left(page, 2);
  await press(page, 'Undo all');
  await expect(page.locator('[data-review]')).toBeHidden();
  await expect(page.getByRole('textbox', { name: 'Title' })).toHaveValue('Opening hours');
  await expect(text(page)).not.toContainText('24 December');
  expect((await stored()).content.root.map(({ id }) => id)).toEqual([first.id, hours.id, last.id]);
});

test('a press on Publish counts, also when a tool changes something in the middle of it', async ({ page, browserName, request, baseURL }) => {
  const { edit, blocks: [first], stored } = await open(page, { browserName, request, baseURL }, [paragraph('We open at ten.')]);
  await page.getByRole('button', { name: 'Publish', exact: true }).hover();
  await page.mouse.down();
  await edit(replace(first, 'We open at nine.'));
  await expect(text(page)).toContainText('We open at nine.');
  await left(page, 1);
  await page.mouse.up();
  await expect(page.locator('[data-status="published"]')).toBeVisible();
  expect((await stored()).status).toBe('publish');
});

test('a long text that nobody knows the writer of each word of shows what it was', async ({ page, browserName, request, baseURL }) => {
  // So many words between the first and the last that differ that they aren't compared one by one.
  const words = [...Array(700)].map((_, index) => `word${index}`);
  const long = (first, price, last) => [first, ...words.slice(0, 350), `costs ${price} kroner`, ...words.slice(350), last].join(' ');
  const [was, now] = [long('First', 100, 'last.'), long('Foremost', 900, 'end.')];
  const { edit, blocks } = await open(page, { browserName, request, baseURL }, [paragraph(was), paragraph('Welcome!')]);
  await edit(replace(blocks[0], now));
  const said = mark(page, 'changed the text');
  await expect(said.locator('del')).toHaveText(was);
  await expect(said.locator('ins')).toHaveCount(0);
  const [before, after] = [said.getByRole('group', { name: 'Before', exact: true }), said.getByRole('group', { name: 'Now', exact: true })];
  await expect(before.getByRole('deletion')).toHaveText(was);
  await expect(after).toHaveText(now);
  expect(await highlighted(page)).toEqual([]);
  await check(page, 'marks-long');

  // On a phone, both are read by scrolling in them, and the buttons are right below.
  for (const box of [before, after]) {
    await box.focus();
    await expect(box).toBeFocused();
    expect(await box.evaluate((box) => box.scrollHeight > box.clientHeight && box.clientHeight < 160)).toBe(true);
  }
  await said.getByRole('button', { name: /^Undo/ }).scrollIntoViewIfNeeded();
  await expect(before).toBeInViewport();
  await expect(after).toBeInViewport();
  await answer(page, 'changed the text', 'Undo');
  await expect(text(page)).toContainText('costs 100 kroner');
  await expect(text(page)).not.toContainText('Foremost');
});

test('a link that goes somewhere else is shown with both addresses, as text', async ({ page, browserName, request, baseURL }) => {
  const to = (href) => [{ type: 'link', from: 0, to: 4, href }];
  const linked = (href) => ({ type: 'core/paragraph', props: { text: 'Book a table.', marks: to(href) } });
  const { edit, blocks, entry } = await open(page, { browserName, request, baseURL }, [linked('https://harbour.example/book')]);
  // What it looks like at first isn't where it goes: another letter, and characters that turn the text around.
  const evil = `https://h\u0430rbour.example/\u202Ekoob/${'x'.repeat(300)}`;
  await edit({ do: 'set_marks', block: blocks[0].id, marks: to(evil) });
  const said = mark(page, 'changed a link');
  await expect(said).toContainText('Link on “Book”');
  const addresses = said.locator('.link-address');
  const written = `https://h\u0430rbour.example/%E2%80%AEkoob/${'x'.repeat(300)}`;
  await expect(addresses).toHaveText(['https://harbour.example/book', written]);
  await expect(addresses.locator('b')).toHaveText(['harbour.example', 'h\u0430rbour.example']);
  await expect(said).toContainText('goes to xn--hrbour-3nf.example');
  await expect(said.locator('a')).toHaveCount(0);
  // The window gets narrow, and no script has had its turn yet.
  await page.evaluate(() => { window.requestAnimationFrame = () => 0; });
  await page.setViewportSize({ width: 390, height: 844 });
  expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBe(0);
  await page.reload();
  await expect(said).toContainText('Link on “Book”');
  await check(page, 'marks-link');
  await page.setViewportSize({ width: 1280, height: 800 });

  await page.goto(`/dashboard/entries/${entry.id}/history`);
  await page.getByRole('link', { name: /Edited/ }).first().click();
  const changes = page.locator('.changes');
  await expect(changes).toContainText('link changed');
  await expect(changes.locator('.link-address')).toHaveText(['https://harbour.example/book', written]);
  await expect(changes.locator('.parts a')).toHaveCount(0);
  await check(page, 'history-link');
});

test('a change that arrives while someone writes leaves the words, the cursor and the page where they are', async ({ page, browserName, request, baseURL }) => {
  const many = [...Array(30)].map((_, index) => paragraph(`Line ${index}`));
  const { edit, blocks, stored } = await open(page, { browserName, request, baseURL }, [...many, paragraph('We bake bread.')]);
  const last = blocks.at(-1);
  await caret(page, 'We bake bread.', 'We bake'.length);
  await page.keyboard.type(' good');
  await saved(page);
  const line = text(page).getByText(/^We bake/);
  const top = async () => Math.round((await line.boundingBox()).y);
  const before = await top();

  // Above: the page grows, and what is written stays where it is on the screen.
  await edit({ do: 'insert', at: { after: blocks[1].id }, block: paragraph('Something long. '.repeat(40)) }, { do: 'remove', block: blocks[2].id });
  await expect(mark(page, 'added this')).toBeAttached();
  expect(Math.abs((await top()) - before)).toBeLessThanOrEqual(2);
  await page.keyboard.type(' and');
  await expect(line).toHaveText('We bake good and bread.');
  await saved(page);

  // In the same paragraph, on both sides of the cursor.
  await edit(replace(last, 'Every day, we bake good and dark bread.'), replace(last, 'Every day, we bake good and dark bread. Come in!'));
  await expect(text(page).getByText(/^Every day/)).toHaveText('Every day, we bake good and dark bread. Come in!');
  expect(await beforeCaret(page)).toBe('Every day, we bake good and');
  await page.keyboard.type(' very');
  await saved(page);
  expect((await stored()).content.root.at(-1).props.text).toBe('Every day, we bake good and very dark bread. Come in!');
  // What the person wrote in it isn't the tool's.
  await expect.poll(() => highlighted(page)).not.toContain(' very');
  // The person wrote in the middle of the tool's words, so it can't be taken back by itself. Both are told apart.
  await answer(page, 'changed the text', 'Undo');
  await expect(page.locator('[data-notice="clash"]')).toContainText('nothing was done');
  await expect(text(page).getByText(/bake good/)).toHaveText('Every day, we bake good and very dark bread. Come in!');
  await left(page, 3);
});

test('an input method isn’t disturbed by what a tool changes in the same paragraph', async ({ page, browserName, request, baseURL }) => {
  test.skip(browserName !== 'chromium', 'only Chromium lets a test write with an input method');
  const { edit, blocks, stored } = await open(page, { browserName, request, baseURL }, [paragraph('東'), paragraph('End')]);
  await caret(page, '東');
  const chrome = await page.context().newCDPSession(page);
  for (const words of ['k', 'きょ']) await chrome.send('Input.imeSetComposition', { text: words, selectionStart: words.length, selectionEnd: words.length });
  await edit(replace(blocks[0], '西東'), replace(blocks[1], 'The end'));
  await expect(page.locator('[data-announce]')).toContainText('changed this page');
  await expect(text(page)).toHaveText('東きょEnd');
  await chrome.send('Input.imeSetComposition', { text: 'きょう', selectionStart: 3, selectionEnd: 3 });
  await chrome.send('Input.insertText', { text: '京' });
  await saved(page);
  await expect(text(page)).toHaveText('東京The end');
  // The same words: the last one wins, and is told what the tool had made of it.
  await expect(page.locator('[data-notice="overwritten"] blockquote')).toHaveText('西東');
  expect((await stored()).content.root.map(({ props }) => props.text)).toEqual(['東京', 'The end']);
});

test('two people see the same marks, and what one of them keeps is kept for both', async ({ page, browser, browserName, request, baseURL }) => {
  const { edit, blocks, call } = await open(page, { browserName, request, baseURL }, [paragraph('One'), paragraph('Two')]);
  const elsewhere = await browser.newContext({ extraHTTPHeaders: { 'x-forwarded-for': '10.9.8.6' }, baseURL });
  const other = await elsewhere.newPage();
  await join(other, browserName, 'administrator', 'Jonas Lie');
  await other.goto(page.url());
  await ready(other);
  await edit(replace(blocks[0], 'One by AI'), replace(blocks[1], 'Two by AI'));
  for (const one of [page, other]) await left(one, 2);
  await expect(other.locator('.mark small').first()).toHaveText('Connected by Kari Writer');
  await answer(other, 'One', 'Keep');
  for (const one of [page, other]) await left(one, 1);
  await answer(page, 'Two', 'Undo');
  for (const one of [page, other]) await expect(one.locator('[data-review]')).toBeHidden();
  await expect(text(other)).toHaveText('One by AITwo');

  // Both answer at the same moment. The first one counts, and nothing breaks.
  await edit(replace(blocks[1], 'Two again by AI'));
  for (const one of [page, other]) await left(one, 1);
  // Both buttons are found first: after the first answer the other one is gone, and a click would wait for it for ever.
  const buttons = await Promise.all([button(page, 'Two', 'Undo'), button(other, 'Two', 'Keep')].map((one) => one.elementHandle()));
  await Promise.all(buttons.map((one) => one.evaluate((element) => element.click())));
  for (const one of [page, other]) await expect(one.locator('[data-review]')).toBeHidden();
  // Both have heard of everything: what someone hasn't seen can't be published.
  for (const one of [page, other]) await expect(one.locator('[data-marks][data-busy]')).toHaveCount(0);
  const { version } = await call('get_content', { id: page.url().split('/').at(-1) });
  for (const one of [page, other]) await expect(one.locator('#entry [data-version]')).toHaveValue(String(version));
  const words = (await text(page).textContent());
  await expect(text(other)).toHaveText(words);
  expect(['One by AITwo', 'One by AITwo again by AI']).toContain(words);

  // What a person does shows too, without marks. The state at the side and the buttons follow.
  await press(other, 'Publish');
  await expect(page.locator('[data-status="published"]')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Publish changes' })).toBeDisabled();
  await expect(page.locator('[data-announce]')).toContainText('Jonas Lie changed this page');
  // A tool that changes a title, with nothing of it on the public page before it's published.
  await call('get_content', { id: page.url().split('/').at(-1) });
  await elsewhere.close();
});

test('a change that comes while the one before is being fetched is shown too', async ({ page, browserName, request, baseURL }) => {
  const { edit, blocks } = await open(page, { browserName, request, baseURL }, [paragraph('One')]);
  await page.evaluate(() => {
    window.heard = 0;
    document.addEventListener('live', () => { window.heard += 1; });
  });
  let release;
  const held = new Promise((done) => { release = done; });
  let isAsked;
  const asked = new Promise((done) => { isAsked = done; });
  // The answer is from before the second change, and comes after the news of it.
  await page.route(/\/api\/v1\/entries\/[^/]+$/, async (route) => {
    const answer = await route.fetch();
    isAsked();
    await held;
    await route.fulfill({ response: answer });
  }, { times: 1 });
  await edit(replace(blocks[0], 'First by AI'));
  await asked;
  const before = await page.evaluate(() => window.heard);
  await edit(replace(blocks[0], 'Second by AI'));
  await expect.poll(() => page.evaluate(() => window.heard)).toBeGreaterThan(before);
  release();
  await expect(text(page)).toHaveText('Second by AI');
  await saved(page);
});

test('a request that is lost is made again when there is news since', async ({ page, browserName, request, baseURL, problems }) => {
  const { edit, blocks } = await open(page, { browserName, request, baseURL }, [paragraph('One')]);
  await page.evaluate(() => {
    window.heard = 0;
    document.addEventListener('live', () => { window.heard += 1; });
  });
  let release;
  const held = new Promise((done) => { release = done; });
  let isAsked;
  const asked = new Promise((done) => { isAsked = done; });
  await page.route(/\/api\/v1\/entries\/[^/]+$/, async (route) => {
    isAsked();
    await held;
    await route.abort();
  }, { times: 1 });
  await edit(replace(blocks[0], 'First by AI'));
  await asked;
  const before = await page.evaluate(() => window.heard);
  await edit(replace(blocks[0], 'Second by AI'));
  await expect.poll(() => page.evaluate(() => window.heard)).toBeGreaterThan(before);
  release();
  await expect(text(page)).toHaveText('Second by AI');
  await saved(page);
  forgetLostRequests(problems);
});

test('lists, the history and the first page follow what happens, and leave what someone does alone', async ({ page, context, browserName, request, baseURL }) => {
  const { call, entry, edit } = await open(page, { browserName, request, baseURL }, [paragraph('One')], { title: 'Followed' });
  const first = await context.newPage();
  await first.goto('/dashboard');
  await page.goto('/dashboard/content/post?author=me');
  const row = (words) => page.getByRole('row').filter({ hasText: words });
  await row('Followed').getByRole('checkbox').check();
  await row('Followed').getByRole('button', { name: /^More/ }).click();
  await expect(page.getByRole('menuitem', { name: 'Preview' })).toBeVisible();
  const made = await call('create_content', { type: 'post', title: 'By the tool <img src=x onerror=alert(1)>' });
  await expect(row('By the tool <img')).toBeVisible();
  await expect(first.getByRole('link', { name: /By the tool/ }).first()).toBeVisible();
  // The menu is still open, and the row still chosen.
  await expect(page.getByRole('menuitem', { name: 'Preview' })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(row('Followed').getByRole('checkbox')).toBeChecked();
  await expect(page.locator('.list-chosen p')).toHaveText('1 selected');
  await expect(page.locator('[data-live-said]')).toContainText('up to date');
  // A row that came later works like the others.
  await row('By the tool').getByRole('checkbox').check();
  await expect(page.locator('.list-chosen p')).toHaveText('2 selected');
  await row('By the tool').getByRole('button', { name: /^More/ }).click();
  await expect(page.getByRole('menuitem', { name: 'Edit' })).toBeFocused();
  await page.keyboard.press('Escape');

  await page.goto(`/dashboard/entries/${entry.id}/history`);
  await expect(page.locator('.changes > li')).toHaveCount(1);
  await edit(replace(entry.content.root[0], 'Two'));
  await expect(page.locator('.changes > li')).toHaveCount(2);
  expect(made.id).toBeTruthy();
});

test('a menu stays open when its row goes to another place in the list', async ({ page, browserName, request, baseURL }) => {
  const { edit, entry } = await open(page, { browserName, request, baseURL }, [paragraph('One')], { title: 'Moves up' });
  for (const title of ['Between', 'On top']) await api(page, 'POST', '/content/post', { title, content: { root: [] } });
  await page.goto('/dashboard/content/post?author=me');
  const titles = page.locator('tbody .cell-title a');
  await expect(titles).toHaveText(['On top', 'Between', 'Moves up']);
  await page.getByRole('row').filter({ hasText: 'Moves up' }).getByRole('button', { name: /^More/ }).click();
  await expect(page.getByRole('menuitem', { name: 'Edit' })).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await edit(replace(entry.content.root[0], 'Two'));
  await expect(titles).toHaveText(['Moves up', 'On top', 'Between']);
  // Still the same menu, and the keyboard is where it was.
  await expect(page.getByRole('menuitem', { name: 'Preview' })).toBeFocused();
  await page.getByRole('menuitem', { name: 'Preview' }).click();
  await expect(page).toHaveURL(new RegExp(`/dashboard/entries/${entry.id}/preview`));
});

test('windows share one connection, and nothing is missed while it’s gone', async ({ page, context, browserName, request, baseURL, problems }) => {
  const streams = new Set();
  context.on('request', (sent) => sent.url().includes('/dashboard/live?') && streams.add(sent));
  for (const name of ['requestfinished', 'requestfailed']) context.on(name, (sent) => streams.delete(sent));
  const { edit, blocks } = await open(page, { browserName, request, baseURL }, [paragraph('One'), paragraph('Two')]);
  const others = [];
  for (let count = 0; count < 7; count += 1) {
    const other = await context.newPage();
    await other.goto(page.url());
    await ready(other);
    others.push(other);
  }
  await edit(replace(blocks[0], 'One more'));
  for (const one of [page, ...others]) await expect(text(one)).toHaveText('One moreTwo');
  expect(streams.size).toBe(1);

  // Nothing on the way may hold it back until it's finished.
  const headers = await page.evaluate(async () => {
    const stop = new AbortController();
    const { headers } = await fetch('/dashboard/live', { signal: stop.signal });
    stop.abort();
    return ['content-type', 'content-encoding', 'cache-control', 'x-accel-buffering'].map((name) => headers.get(name));
  });
  expect(headers).toEqual(['text/event-stream', null, expect.stringMatching(/no-(cache|store)/), 'no']);

  // The window that listened for all is closed. Another goes on from there.
  await page.close();
  await edit(replace(blocks[1], 'Two more'));
  for (const one of others) await expect(text(one)).toHaveText('One moreTwo more');

  // No connection for a while.
  await context.setOffline(true);
  await edit(replace(blocks[0], 'One after'));
  await edit(replace(blocks[1], 'Two after'));
  await context.setOffline(false);
  for (const one of others) await expect(text(one)).toHaveText('One afterTwo after', { timeout: 30_000 });
  await left(others[0], 2);
  forgetLostRequests(problems);
});

test('signed out in one window is signed out in all, also in the text', async ({ page, context, browserName, request, baseURL }) => {
  await open(page, { browserName, request, baseURL }, [paragraph('One')]);
  const list = await context.newPage();
  await list.goto('/dashboard/content/post');
  const third = await context.newPage();
  await third.goto('/dashboard/profile');
  await signOut(third, 'Kari Writer');
  await expect(page.locator('[data-notice="saving"]')).toContainText('You’re signed out.', { timeout: 20_000 });
  await expect(list).toHaveURL(/sign-in/, { timeout: 20_000 });
});

test('“Do it again” counts at once, also while the undo is still on its way to the page', async ({ page, browserName, request, baseURL }) => {
  const { edit, blocks } = await open(page, { browserName, request, baseURL }, [paragraph('One')]);
  await edit(replace(blocks[0], 'One by AI'));
  await left(page, 1);
  await saved(page);
  let release;
  const held = new Promise((done) => { release = done; });
  await page.route(/\/api\/v1\/entries\/[^/]+$/, async (route) => {
    await held;
    await route.continue();
  });
  await answer(page, 'One', 'Undo');
  // Twice, as someone with a quick finger does.
  await page.getByRole('button', { name: 'Do it again' }).dblclick();
  release();
  await expect(page.getByRole('button', { name: 'Do it again' })).toBeHidden();
  await expect(text(page)).toHaveText('One by AI');
  await expect(page.locator('[data-notice="clash"]')).toBeHidden();
});

test('an answer that is given while the one before is on its way counts too', async ({ page, browserName, request, baseURL }) => {
  const { edit, blocks, stored } = await open(page, { browserName, request, baseURL }, [paragraph('One'), paragraph('Two'), paragraph('Three')]);
  await edit(replace(blocks[0], 'One by AI'), replace(blocks[1], 'Two by AI'), replace(blocks[2], 'Three by AI'));
  await left(page, 3);
  await saved(page);
  let release;
  const held = new Promise((done) => { release = done; });
  let isAsked;
  const asked = new Promise((done) => { isAsked = done; });
  await page.route(/\/marks\/undo$/, async (route) => {
    isAsked();
    await held;
    await route.continue();
  }, { times: 1 });
  await answer(page, 'One', 'Undo');
  await asked;
  await answer(page, 'Two', 'Keep');
  // Twice, as someone with a quick finger does.
  await button(page, 'Three', 'Undo').dblclick();
  release();
  await expect(page.locator('[data-review]')).toBeHidden();
  await expect(text(page)).toHaveText('OneTwo by AIThree');
  await expect(page.getByRole('button', { name: 'Do it again' })).toHaveCount(2);
  await expect(page.locator('[data-notice="clash"]')).toBeHidden();
  expect((await stored()).content.root.map(({ props }) => props.text)).toEqual(['One', 'Two by AI', 'Three']);
});

test('marks that were asked for before an answer don’t come back after it', async ({ page, browserName, request, baseURL }) => {
  const { edit, blocks } = await open(page, { browserName, request, baseURL }, [paragraph('One'), paragraph('Two')]);
  await edit(replace(blocks[0], 'One by AI'));
  await left(page, 1);
  await saved(page);
  let release;
  const held = new Promise((done) => { release = done; });
  let isAsked;
  const asked = new Promise((done) => { isAsked = done; });
  await page.route(/\/marks$/, async (route) => {
    const before = await route.fetch();
    isAsked();
    await held;
    await route.fulfill({ response: before });
  }, { times: 1 });
  await edit(replace(blocks[1], 'Two by AI'));
  await asked;
  await answer(page, 'One', 'Undo');
  const again = page.getByRole('button', { name: 'Do it again' });
  await expect(again).toBeVisible();
  release();
  await left(page, 1);
  await expect(mark(page, 'Two')).toBeVisible();
  await expect(again).toBeVisible();
});

test('news that comes while an answer is on its way doesn’t take the keyboard elsewhere', async ({ page, browserName, request, baseURL }) => {
  const { edit, blocks } = await open(page, { browserName, request, baseURL }, [paragraph('One'), paragraph('Two')]);
  await edit(replace(blocks[0], 'One by AI'));
  await left(page, 1);
  await saved(page);
  // The site has done it, and the page doesn’t know yet.
  await page.evaluate(() => {
    const { fetch } = window;
    const held = new Promise((done) => { window.release = done; });
    window.fetch = async (address, ...more) => {
      const said = await fetch(address, ...more);
      if (String(address).endsWith('/marks/undo')) {
        window.isDone = true;
        await held;
      }
      return said;
    };
  });
  await button(page, 'One', 'Undo').focus();
  await page.keyboard.press('Enter');
  await page.waitForFunction(() => window.isDone);
  await edit(replace(blocks[1], 'Two by AI'));
  await expect(text(page)).toHaveText('OneTwo by AI');
  // Time for the marks to come too.
  await page.waitForTimeout(500);
  await page.evaluate(() => window.release());
  await expect(page.getByRole('button', { name: 'Do it again' })).toBeFocused();
  await expect(mark(page, 'Two')).toBeVisible();
});

test('the marks work from the keyboard, on a phone, and say what they are', async ({ page, browserName, request, baseURL }) => {
  const { edit, blocks, entry } = await open(page, { browserName, request, baseURL }, [paragraph('One'), paragraph('Two')], { name: '<b>Shed</b> & <script>alert(1)</script>' });
  await edit(replace(blocks[0], 'One more'), { do: 'insert', at: { end_of: null }, block: list('In', 'a list') });
  await left(page, 2);
  const panels = page.getByRole('region', { name: 'Changes by AI' }).getByRole('group');
  await expect(panels).toHaveCount(2);
  await expect(panels.first()).toHaveAccessibleName(/: changed the text$/);
  await page.setViewportSize(PHONE);
  await panels.first().getByRole('button', { name: /^Keep/ }).focus();
  await page.keyboard.press('Enter');
  await left(page, 1);
  // The next one is at hand.
  await expect(panels.first().getByRole('button', { name: /^Undo/ })).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('button', { name: 'Do it again' })).toBeFocused();
  await expect(text(page)).toHaveText('One moreTwo');
  await page.keyboard.press('Enter');
  await expect(text(page)).toHaveText('One moreTwoIna list');
  await expect(page.locator('[data-review]')).toBeHidden();
  // Nothing of the marks is in the entry or on the page for visitors.
  const { content, version } = await api(page, 'GET', `/entries/${entry.id}`);
  expect(JSON.stringify(content)).not.toMatch(/mark-|by-ai|Shed/);
  await edit(replace(blocks[1], 'Two more'));
  await left(page, 1);
  const live = await api(page, 'POST', `/entries/${entry.id}/publish`, { version: (await api(page, 'GET', `/entries/${entry.id}`)).version });
  const visitor = await (await request.get(`/post/${live.slug}`)).text();
  expect(visitor).toContain('Two more');
  expect(visitor).not.toMatch(/Shed|class="mark|<ins|<del/);
  expect(version).toBeTruthy();
});
