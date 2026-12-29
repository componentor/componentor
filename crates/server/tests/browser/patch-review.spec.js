// What two people do to the details of a picture at the edges: while a save is on its way, when an answer gets lost, in two
// tabs, with long texts, and when the page itself says that something wasn't saved.
import { photo, put } from './pictures.js';
import { expect, forgetLostRequests, join, PHONE, press, test } from './support.js';

const api = (page, method, path, body) => page.evaluate(async ([method, path, body]) => {
  const answer = await fetch(`/api/v1${path}`, { method, headers: { 'content-type': 'application/json' }, body: body && JSON.stringify(body) });
  return answer.json();
}, [method, path, body]);

/** A picture that is open in one tab, and another tab of the same person that does what others do. */
async function open(page, browserName, first) {
  await join(page, browserName, 'editor', 'Dag Describer');
  const { id } = await put(page, photo('buns.png', { width: 700, height: 450 }));
  const other = await page.context().newPage();
  await other.goto('/dashboard');
  const now = async () => (await api(other, 'GET', `/media/${id}`)).picture;
  const theirs = async (edit) => {
    const answer = await api(other, 'POST', `/media/${id}/change`, { version: (await now()).version, ...edit });
    expect(answer.error).toBeUndefined();
  };
  if (first) await theirs(first);
  const field = (name) => page.locator(`[data-about-picture] [name=${name}]`);
  const caption = field('caption');
  /** Each save waits for `reach`, before the server has it, and for `answer`, before its answer comes. While `isAway`, no other
   * answer comes either, also to what was asked before. */
  await page.addInitScript(() => {
    const { fetch } = globalThis;
    globalThis.saves = [];
    globalThis.fetch = async (address, options) => {
      if (globalThis.isFree || !String(address).endsWith('/change')) {
        const answer = await fetch(address, options);
        if (globalThis.isAway) throw new TypeError('lost');
        return answer;
      }
      const save = {};
      const before = new Promise((go) => { save.reach = go; });
      const after = new Promise((go) => { save.answer = go; });
      globalThis.saves.push(save);
      await before;
      const answer = await fetch(address, options);
      save.isDone = answer.ok;
      if (await after === 'lost') throw new TypeError('lost');
      return answer;
    };
  });
  await page.goto(`/dashboard/media/${id}`);
  const count = () => page.evaluate(() => saves.length);
  const saves = {
    count,
    reach: (index) => page.evaluate((index) => saves[index].reach(), index),
    isDone: (index) => page.evaluate((index) => saves[index].isDone, index),
    answer: (index, how) => page.evaluate(([index, how]) => saves[index].answer(how), [index, how]),
    pass: (index) => page.evaluate((index) => { saves[index].reach(); saves[index].answer(); }, index),
  };
  const letGo = () => page.evaluate(() => { globalThis.isFree = true; });
  return { id, other, now, theirs, field, caption, saves, letGo, state: page.locator('[data-save]'), notice: page.locator('.notice').filter({ hasText: 'Someone else has changed this in the meantime' }) };
}
const button = (place, name) => place.getByRole('button', { name, exact: true });

test('news that comes before a save arrives is a choice', async ({ page, browserName }) => {
  const { theirs, caption, saves, notice, now } = await open(page, browserName);
  await caption.fill('Mine');
  await expect.poll(saves.count).toBe(1);
  await theirs({ caption: 'Theirs' });
  await page.waitForTimeout(400);
  await saves.pass(0);
  await expect(notice).toContainText('Caption: Theirs');
  await expect(caption).toHaveValue('Mine');
  expect((await now()).caption).toBe('Theirs');
  await button(notice, 'Keep mine').click();
  await expect.poll(saves.count).toBe(2);
  await saves.pass(1);
  await expect.poll(async () => (await now()).caption).toBe('Mine');
});

test('news that comes before the answer of a save is theirs, and more words are mine', async ({ page, browserName }) => {
  const { theirs, caption, field, saves, notice, now, state } = await open(page, browserName);
  await caption.fill('Mine');
  await expect.poll(saves.count).toBe(1);
  await saves.reach(0);
  await expect.poll(() => saves.isDone(0)).toBe(true);
  await theirs({ caption: 'Theirs', description: 'Buns' });
  await page.waitForTimeout(400);
  await caption.pressSequentially(' and more');
  await saves.answer(0);
  await expect(notice).toContainText('Caption: Theirs');
  await expect(caption).toHaveValue('Mine and more');
  await expect(field('description')).toHaveValue('Buns');
  expect((await now()).caption).toBe('Theirs');
  await button(notice, 'Use theirs').click();
  await expect(caption).toHaveValue('Theirs');
  await expect(state).toHaveText('Saved');
});

test('two saves right after each other are nobody else’s', async ({ page, browserName }) => {
  const { caption, saves, notice, now, state } = await open(page, browserName);
  await caption.fill('One');
  await expect.poll(saves.count).toBe(1);
  await saves.reach(0);
  await expect.poll(() => saves.isDone(0)).toBe(true);
  await caption.fill('Two');
  await page.waitForTimeout(900);
  await saves.answer(0);
  await expect.poll(saves.count).toBe(2);
  await caption.fill('Three');
  await saves.pass(1);
  await expect.poll(saves.count).toBe(3);
  await saves.pass(2);
  await expect(state).toHaveText('Saved');
  await expect(notice).toHaveCount(0);
  expect((await now()).caption).toBe('Three');
});

test('an answer that got lost doesn’t make somebody else of me', async ({ page, browserName, problems }) => {
  const { caption, saves, notice, now } = await open(page, browserName);
  await caption.fill('One');
  await expect.poll(saves.count).toBe(1);
  await saves.reach(0);
  await expect.poll(() => saves.isDone(0)).toBe(true);
  await caption.pressSequentially(' two');
  await saves.answer(0, 'lost');
  await page.waitForTimeout(1_200);
  const asked = await notice.count();
  expect((await now()).caption).toBe('One');
  await expect(caption).toHaveValue('One two');
  forgetLostRequests(problems);
  expect(asked).toBe(0);
});

test('only the first words after an answer that got lost can be mine', async ({ page, browserName, problems }) => {
  const { theirs, caption, saves, letGo, notice, now, state } = await open(page, browserName);
  await caption.fill('A');
  await expect.poll(saves.count).toBe(1);
  await saves.reach(0);
  await expect.poll(() => saves.isDone(0)).toBe(true);
  await saves.answer(0, 'lost');
  await expect(state).toHaveText('Saved');
  await theirs({ caption: 'B' });
  await expect(caption).toHaveValue('B');
  await caption.fill('C');
  await expect.poll(saves.count).toBe(2);
  await theirs({ caption: 'A' });
  await saves.pass(1);
  await expect(notice).toContainText('Caption: A');
  expect((await now()).caption).toBe('A');
  await letGo();
  forgetLostRequests(problems);
});

test('what was typed about a picture in the trash is still there when the scripts come', async ({ page, browserName, problems }) => {
  const { id, other, caption, theirs } = await open(page, browserName);
  const scripts = /dashboard\/(media\/picture|live|refresh)\.js/;
  await page.route(scripts, (route) => route.abort());
  await page.goto(`/dashboard/media/${id}`);
  await theirs({ name: 'their-name.png' });
  await api(other, 'POST', `/media/${id}/trash`, {});
  await page.unroute(scripts);
  await caption.fill('Mine');
  await caption.press('Enter');
  await expect(page.locator('.notice').filter({ hasText: 'What you wrote is still here' })).toHaveCount(1);
  await expect(page).toHaveURL(new RegExp(`/dashboard/media/${id}$`));
  await expect(caption).toHaveValue('Mine');
  problems.length = 0;
});

test('a picture that is replaced while someone writes keeps the words', async ({ page, browserName }) => {
  const { id, other, caption, letGo, now, notice, state } = await open(page, browserName);
  await letGo();
  await caption.fill('Mine');
  const { buffer } = photo('new.png', { width: 500, height: 300 });
  const { status, said } = await other.evaluate(async ([id, bytes]) => {
    const body = Uint8Array.from(atob(bytes), (letter) => letter.charCodeAt(0));
    const answer = await fetch(`/api/v1/media/${id}/replace`, { method: 'POST', headers: { 'content-type': 'application/octet-stream' }, body });
    return { status: answer.status, said: await answer.text() };
  }, [id, buffer.toString('base64')]);
  expect(status, said).toBeLessThan(300);
  await expect(state).toHaveText('Saved');
  await expect(notice).toHaveCount(0);
  await expect.poll(async () => (await now()).caption).toBe('Mine');
});

test('whoever stands on a choice keeps a place when the picture goes to the trash', async ({ page, browserName }) => {
  const { id, other, theirs, caption, notice, saves } = await open(page, browserName);
  await caption.fill('Mine');
  await expect.poll(saves.count).toBe(1);
  await theirs({ caption: 'Theirs' });
  await saves.pass(0);
  await expect(notice).toHaveCount(1);
  await button(notice, 'Keep mine').focus();
  await api(other, 'POST', `/media/${id}/trash`, {});
  await expect(page.locator('.notice').filter({ hasText: 'isn’t there any more' })).toHaveCount(1);
  expect(await page.evaluate(() => document.activeElement === document.body)).toBe(false);
});

test('a long address in a text of someone else fits on a phone', async ({ page, browserName }) => {
  const { theirs, field, notice, saves } = await open(page, browserName);
  await page.setViewportSize(PHONE);
  await field('description').fill('Mine');
  await expect.poll(saves.count).toBe(1);
  await theirs({ description: `See https://example.com/${'x'.repeat(100)}` });
  await saves.pass(0);
  await expect(notice).toHaveCount(1);
  const [wide, room] = await page.evaluate(() => [document.documentElement.scrollWidth, document.documentElement.clientWidth]);
  expect(wide).toBeLessThanOrEqual(room);
  await expect(button(notice, 'Keep mine')).toBeVisible();
});

test('a long address in a text of someone else fits on a phone without scripts', async ({ page, browserName, browser, baseURL }) => {
  const { id, theirs } = await open(page, browserName);
  const context = await browser.newContext({ baseURL, viewport: PHONE, javaScriptEnabled: false, storageState: await page.context().storageState() });
  const plain = await context.newPage();
  await plain.goto(`/dashboard/media/${id}`);
  await theirs({ description: `See https://example.com/${'x'.repeat(100)}` });
  await plain.locator('[name=description]').fill('Mine');
  await button(plain, 'Save').click();
  await expect(plain.getByText('Someone else wrote:')).toBeVisible();
  await expect(plain.locator('[name=description]')).toHaveValue('Mine');
  // The words can be there before the styles are, and then they're as wide as they like.
  await plain.waitForLoadState();
  const room = await plain.locator('[data-about-picture] bdi').boundingBox();
  expect(room.x + room.width).toBeLessThanOrEqual(PHONE.width);
  await context.close();
});

test('opening a picture changes nothing, also when a caption has more lines', async ({ page, browserName }) => {
  const { saves } = await open(page, browserName, { caption: 'One\ntwo' });
  await page.waitForTimeout(1_200);
  expect(await saves.count()).toBe(0);
});

test('a page that says something isn’t saved doesn’t say that it is', async ({ page, browserName, problems }) => {
  const { id, theirs, caption, state, notice, now, letGo } = await open(page, browserName);
  // Enter is pressed before the script is here.
  const scripts = /dashboard\/(media\/picture|live|refresh)\.js/;
  await page.route(scripts, (route) => route.abort());
  await page.goto(`/dashboard/media/${id}`);
  await theirs({ caption: 'Theirs' });
  await page.unroute(scripts);
  await caption.fill('Mine');
  await caption.press('Enter');
  // The script takes over from the page that says so.
  await expect(notice).toContainText('Caption: Theirs');
  await expect(page).toHaveURL(new RegExp(`/dashboard/media/${id}$`));
  await expect(caption).toHaveValue('Mine');
  problems.length = 0;
  await letGo();
  await expect(state).toHaveText('Not saved');
  expect((await now()).caption).toBe('Theirs');
  await button(notice, 'Keep mine').click();
  await expect(state).toHaveText('Saved');
  expect((await now()).caption).toBe('Mine');
});

test('a question that is asked again without loading the page is about what is there now', async ({ page, browserName }) => {
  await join(page, browserName, 'editor', 'Kari Writer');
  const root = [{ type: 'core/paragraph', props: { text: 'Then' } }];
  const entry = await api(page, 'POST', '/content/post', { title: 'Bread', content: { root } });
  const read = () => api(page, 'GET', `/entries/${entry.id}`);
  await api(page, 'POST', `/entries/${entry.id}/publish`, { version: (await read()).version });
  const other = await page.context().newPage();
  await other.goto('/dashboard');
  const theirs = async (title) => {
    const answer = await api(other, 'POST', `/entries/${entry.id}/edits`, { version: (await read()).version, edits: [{ do: 'set_title', title }] });
    expect(answer.error).toBeUndefined();
  };
  await theirs('First');
  await page.goto(`/dashboard/entries/${entry.id}`);
  await expect(page.locator('c-editor[data-ready]')).toBeAttached();
  const ask = async () => {
    await press(page, 'More');
    await page.getByRole('menuitem', { name: 'Throw away the changes' }).click();
  };
  const dialog = page.getByRole('dialog');
  await ask();
  await theirs('Second');
  await theirs('Third');
  await expect(page.getByRole('textbox', { name: 'Title' })).toHaveValue('Third');
  await dialog.getByRole('button', { name: 'Cancel' }).click();
  await ask();
  await dialog.getByRole('button', { name: 'Throw away the changes' }).click();
  await expect(page.locator('.notice').first()).toContainText('The changes are thrown away.');
  expect((await read()).title).toBe('Bread');
});

test('a caption that was emptied before the scripts load is saved once someone has chosen', async ({ page, browserName, problems }) => {
  const { id, theirs, field, caption, saves, state, notice, now, letGo } = await open(page, browserName, { caption: 'Old', decorative: true });
  const scripts = /dashboard\/(media\/picture|live|refresh)\.js/;
  await page.route(scripts, (route) => route.abort());
  await page.goto(`/dashboard/media/${id}`);
  await theirs({ caption: 'Theirs' });
  await page.unroute(scripts);
  await field('decorative').uncheck();
  await caption.fill('');
  await caption.press('Enter');
  await expect(notice).toContainText('Caption: Theirs');
  await expect(caption).toHaveValue('');
  await expect(field('decorative')).not.toBeChecked();
  problems.length = 0;
  // The tick was only changed here, so it's on its way already.
  await expect.poll(saves.count).toBe(1);
  await letGo();
  await saves.pass(0);
  await button(notice, 'Keep mine').click();
  await expect(state).toHaveText('Saved');
  await expect.poll(now).toMatchObject({ caption: '', decorative: false });
});

test('an emptied caption whose answer got lost stays empty', async ({ page, browserName, problems }) => {
  const { caption, saves, letGo, notice, now, state } = await open(page, browserName, { caption: 'Old' });
  await caption.fill('');
  await expect.poll(saves.count).toBe(1);
  await saves.reach(0);
  await expect.poll(() => saves.isDone(0)).toBe(true);
  await letGo();
  await saves.answer(0, 'lost');
  await expect(state).toHaveText('Saved');
  await expect(caption).toHaveValue('');
  await expect(notice).toHaveCount(0);
  expect((await now()).caption).toBe('');
  forgetLostRequests(problems);
});

test('what was taken back while an answer got lost stays taken back', async ({ page, browserName, problems }) => {
  const { caption, saves, letGo, notice, now, state } = await open(page, browserName, { caption: 'Old' });
  await caption.fill('Wrong');
  await expect.poll(saves.count).toBe(1);
  await saves.reach(0);
  await expect.poll(() => saves.isDone(0)).toBe(true);
  await caption.fill('Old');
  await letGo();
  await saves.answer(0, 'lost');
  await expect(state).toHaveText('Saved');
  await expect.poll(async () => (await now()).caption).toBe('Old');
  await expect(caption).toHaveValue('Old');
  await expect(notice).toHaveCount(0);
  forgetLostRequests(problems);
});

test('a save that never arrived is sent again, and theirs is still a choice', async ({ page, browserName, problems }) => {
  const { caption, theirs, saves, letGo, notice, now } = await open(page, browserName);
  await page.evaluate(() => {
    const { fetch } = globalThis;
    globalThis.fetch = (address, options) => (String(address).endsWith('/change') && !globalThis.isBack ? Promise.reject(new TypeError('lost')) : fetch(address, options));
  });
  await caption.fill('Mine');
  await expect(page.locator('[data-save]')).toHaveText('Not saved');
  expect(await saves.count()).toBe(0);
  await letGo();
  await page.evaluate(() => { globalThis.isBack = true; });
  await theirs({ caption: 'Theirs' });
  await expect(notice).toContainText('Caption: Theirs');
  await expect(caption).toHaveValue('Mine');
  expect((await now()).caption).toBe('Theirs');
  forgetLostRequests(problems);
});

test('what was taken back stays so when another field is saved first', async ({ page, browserName, problems }) => {
  const { field, caption, saves, letGo, now, state } = await open(page, browserName, { caption: 'Old' });
  await caption.fill('Wrong');
  await expect.poll(saves.count).toBe(1);
  // The connection is going, so the page can't be asked for either.
  await page.evaluate(() => { globalThis.isAway = true; });
  await saves.reach(0);
  await expect.poll(() => saves.isDone(0)).toBe(true);
  await saves.answer(0, 'lost');
  await expect(state).toHaveText('Not saved');
  await letGo();
  await page.evaluate(() => { globalThis.isAway = false; });
  await page.evaluate(() => {
    for (const [name, words] of [['caption', 'Old'], ['description', 'Buns']]) {
      const field = document.querySelector(`[data-about-picture] [name=${name}]`);
      field.value = words;
      field.dispatchEvent(new Event('input', { bubbles: true }));
    }
  });
  await expect.poll(async () => (await now()).description).toBe('Buns');
  await expect(state).toHaveText('Saved');
  await expect(field('description')).toHaveValue('Buns');
  await expect(caption).toHaveValue('Old');
  forgetLostRequests(problems);
});
