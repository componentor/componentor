// Someone makes a site from the account page, stops it, starts it, deletes it and brings it back (record 0011). The
// program that makes sites is played by the tests here. The folder `hosting` has the real one.
import { createHash, createHmac, randomBytes } from 'node:crypto';
import { ACCOUNTS, check, heading, newAccount, PHONE, press, send, unique } from './accounts.js';
import { expect, test } from './support.js';

const port = Number(process.env.BROWSER_TEST_PORT ?? 18400);
const KEY = Buffer.from('only for tests, nowhere else at.');

test.use({ ...ACCOUNTS, baseURL: `http://localhost:${port + 3}`, standIns: `http://127.0.0.1:${port + 4}` });

/** Ask as the program does, with its proof. */
async function wishes(request, sites = []) {
  const body = JSON.stringify({ sites, knows: null });
  const first = `${Math.floor(Date.now() / 1000)}.${randomBytes(16).toString('hex')}`;
  const code = createHmac('sha256', KEY);
  for (const part of ['componentor hosting 1', 'question', first, body]) {
    const length = Buffer.alloc(8);
    length.writeBigUInt64BE(BigInt(Buffer.byteLength(part)));
    code.update(length).update(part);
  }
  const headers = { 'content-type': 'application/json', 'hosting-proof': `${first}.${code.digest('hex')}` };
  const answer = await request.post('/hosting/wishes', { data: Buffer.from(body), headers });
  expect(answer.status()).toBe(200);
  return (await answer.json()).sites;
}

/** Do what is wished for this site, or say that it went another way. */
async function work(page, name, other) {
  const { id, wish, round } = (await wishes(page.request)).find((site) => site.name === name);
  await wishes(page.request, [{ id, round, state: other ?? { runs: 'runs', stopped: 'stopped', gone: 'kept' }[wish] }]);
  return id;
}

async function reserve(page) {
  const name = unique();
  await newAccount(page);
  await page.goto('/account/names/new');
  await page.getByLabel('Site name', { exact: true }).fill(name);
  await press(page, 'Reserve');
  await heading(page, 'Your name is reserved');
  return name;
}

const says = (page, text) => expect(page.getByRole('status').filter({ hasText: text })).toBeVisible();

for (const javaScriptEnabled of [true, false]) {
  test.describe(javaScriptEnabled ? 'with JavaScript' : 'without JavaScript', () => {
    test.use({ javaScriptEnabled, viewport: PHONE });

    test('someone makes a site, stops it, starts it, deletes it and brings it back', async ({ page, outside }) => {
      test.slow();
      /**
       * The page says by itself that it's done. Without scripts there's a link to press. First it must say that it's on
       * its way: until then the program could be asked before the click has arrived, and answer the wish before it.
       */
      const done = async (name, onItsWay, text) => {
        await says(page, onItsWay);
        await work(page, name);
        if (!javaScriptEnabled) await page.getByRole('link', { name: 'Look again' }).click();
        await says(page, text);
      };
      const name = await reserve(page);
      const title = page.getByLabel('What is the site called?');
      await expect(title).toHaveValue(name[0].toUpperCase() + name.slice(1));
      await title.fill('The Bakery');
      await page.getByLabel('Norsk bokmål').check();
      await press(page, 'Make the site');
      await done(name, 'We’re getting it ready.', `It’s running at https://${name}.componentor.app.`);
      const open = page.getByRole('link', { name: 'Open the site' });
      await expect(open).toHaveAttribute('href', `https://${name}.componentor.app/dashboard/sign-in/componentor`);

      await press(page, 'Stop it');
      await done(name, 'We’re stopping it.', 'It’s stopped.');
      await expect(open).toHaveCount(0);
      await press(page, 'Start it');
      await done(name, 'We’re getting it ready.', 'It’s running');

      await page.getByRole('link', { name: 'Delete it' }).click();
      await heading(page, 'Delete a site');
      await page.getByRole('link', { name: 'Keep it' }).click();
      await page.getByRole('link', { name: 'Delete it' }).click();
      await press(page, 'Delete the site');
      await done(name, 'We’re deleting it.', 'It’s deleted. Until');
      await press(page, 'Bring it back');
      await done(name, 'We’re getting it ready.', 'It’s running');
      expect(outside).toEqual([]);
    });
  });
}

test('the pages of a site are easy to use on a phone and a desk, in light and dark', async ({ page }) => {
  test.slow();
  const name = await reserve(page);
  await check(page, 'Your name is reserved');
  // Longer than a line on a phone.
  await page.getByLabel('What is the site called?').fill('Baker '.repeat(16));
  await press(page, 'Make the site');
  await says(page, 'We’re getting it ready.');
  await check(page, 'Your site');
  /** A page that waits for something loads itself again. */
  const news = async (state) => {
    const waits = await page.locator('[data-follow]').count();
    const id = await work(page, name, state);
    if (!waits) await page.reload();
    return id;
  };
  const states = { runs: 'It’s running', failed: 'Something went wrong with it', full: 'There’s no room' };
  for (const [state, text] of Object.entries(states)) {
    await news(state);
    await says(page, text);
    await check(page, 'Your site');
  }
  await news();
  await says(page, 'It’s running');
  await page.getByRole('link', { name: 'Delete it' }).click();
  await check(page, 'Delete a site');
  await press(page, 'Delete the site');
  await says(page, 'We’re deleting it.');
  const id = await news();
  await says(page, 'It’s deleted.');
  await check(page, 'Your site');

  // Whoever follows a link of a site that doesn't open for them.
  const challenge = createHash('sha256').update('secret').digest('hex');
  await page.goto(`/account/sites/${id}/sign-in?challenge=${challenge}&state=${'a'.repeat(43)}`);
  await check(page, 'You can’t open that site from here');
});

test('going on to a site takes a code there, and only there', async ({ page }) => {
  const name = await reserve(page);
  await press(page, 'Make the site');
  await says(page, 'We’re getting it ready.');
  const id = await work(page, name);
  const secret = 's'.repeat(43);
  const challenge = createHash('sha256').update(secret).digest('hex');
  const there = `/account/sites/${id}/sign-in?challenge=${challenge}&state=${'a'.repeat(43)}`;
  const leaves = await page.request.get(there, { maxRedirects: 0 });
  const back = new URL(leaves.headers().location);
  expect(back.origin + back.pathname).toBe(`https://${name}.componentor.app/dashboard/sign-in/componentor/back`);
  const ask = () => page.request.post('/hosting/sign-ins', { data: { site: id, code: back.searchParams.get('code'), secret } });
  expect(await (await ask()).json()).toMatchObject({ name: 'Ann Example', language: 'en' });
  expect((await ask()).status()).toBe(404);
});

test('where there is no hosting, its addresses are like any other that does not exist', async ({ page }) => {
  const without = `http://localhost:${port}`;
  const ways = [['GET', '/hosting.js'], ['POST', '/hosting/wishes'], ['POST', '/hosting/sign-ins']];
  for (const [method, path] of ways) {
    expect((await page.request.fetch(without + path, { method })).status(), path).toBe(404);
  }
  expect((await send(page, `${without}/hosting/wishes`, {})).status()).toBe(404);
});
