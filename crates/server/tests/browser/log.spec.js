// The Event log, and what the first page says about AI tools.
import { check, expect, heading, join, PHONE, test } from './support.js';
import { connect } from './tool.js';

const api = (page, method, path, body) => page.evaluate(async ([method, path, body]) => {
  const answer = await fetch(`/api/v1${path}`, { method, headers: { 'content-type': 'application/json' }, body: body && JSON.stringify(body) });
  return answer.json();
}, [method, path, body]);

const row = (page, words) => page.getByRole('row').filter({ hasText: words });

/** An administrator, a tool, and a page that it has changed and may not publish. */
async function start(page, { browserName, request, baseURL }) {
  await join(page, browserName, 'administrator', 'Kari Owner');
  const call = await connect(page, request, baseURL, 'Garden Helper');
  await page.goto('/dashboard');
  const title = `Opening hours ${crypto.randomUUID().slice(0, 8)}`;
  const root = [{ type: 'core/paragraph', props: { text: 'We close at 16' } }];
  const { id, content } = await api(page, 'POST', '/content/post', { title, content: { root } });
  const edit = async (text) => {
    const { version } = await call('get_content', { id });
    const said = await call('edit_content', { id, version, edits: [{ do: 'replace_text', block: content.root[0].id, text }] });
    expect(said.error).toBeUndefined();
  };
  await edit('We close at 18');
  const { version } = await call('get_content', { id });
  for (let time = 0; time < 2; time += 1) expect((await call('publish_content', { id, version })).error.code).toBe('refused');
  const me = await page.locator('body').getAttribute('data-me');
  return { id, title, edit, me };
}

test('the Event log says what a tool did and what it may not', async ({ page, browserName, request, baseURL }) => {
  const { title, edit, me } = await start(page, { browserName, request, baseURL });
  await check(page, 'home-ai');
  // Whoever makes a tool names it, and the page still fits.
  await page.setViewportSize(PHONE);
  await page.locator('[data-key="home-ai"] .who > span').first().evaluate((name) => { name.textContent = 'A garden helper with a very long name '.repeat(5); });
  expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBeLessThanOrEqual(0);
  await page.setViewportSize({ width: 1280, height: 800 });
  const did = page.getByRole('region', { name: /AI tools/ });
  await expect(did).toContainText(title);
  await expect(did).toContainText('Garden Helper');
  await did.getByRole('link', { name: 'Event log' }).click();
  await expect(page.getByRole('combobox', { name: 'How' })).toHaveValue('ai');

  // A choice is asked for at once.
  await page.goto(`/dashboard/log?person=${me}`);
  await check(page, 'log');
  await page.setViewportSize({ width: 1280, height: 800 });
  await expect(row(page, 'Wasn’t allowed to publish')).toContainText('2 times');
  await expect(row(page, 'Wasn’t allowed to publish')).toContainText('Garden Helper for Kari Owner');
  await page.getByRole('combobox', { name: 'What' }).selectOption({ label: 'Content' });
  await expect(page).toHaveURL(/what=content/);
  await expect(page.getByRole('row')).toHaveCount(3);
  await expect(page.getByRole('main')).not.toContainText('We close');

  // What the tool does next shows by itself.
  await edit('We close at 19');
  await expect(page.getByRole('row')).toHaveCount(4);

  // From a change to the history, where it can be taken back.
  await row(page, 'Garden Helper').first().getByRole('link', { name: title }).click();
  await heading(page, 'History');
  await expect(page.locator('ins')).toHaveText('19');

  await page.goto('/dashboard/log?search=nothing-is-called-this');
  await expect(page.getByText('Nothing found')).toBeVisible();
  await check(page, 'log-nothing');
});

test('the Event log works without scripts, page by page', async ({ page, browser, browserName, baseURL }) => {
  await join(page, browserName, 'administrator', 'Kari Owner');
  await page.goto('/dashboard');
  await page.evaluate(() => Promise.all(Array.from({ length: 55 }, (_, number) => fetch('/api/v1/content/post', {
    method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ title: `Note ${number}` }),
  }))));
  const me = await page.locator('body').getAttribute('data-me');
  const context = await browser.newContext({ baseURL, javaScriptEnabled: false, storageState: await page.context().storageState() });
  const plain = await context.newPage();
  await plain.goto('/dashboard/log');
  await plain.getByRole('combobox', { name: 'What' }).selectOption({ label: 'Content' });
  await plain.getByRole('combobox', { name: 'Who' }).selectOption(me);
  await plain.getByRole('button', { name: 'Show', exact: true }).click();
  // The page before has as many rows, with everybody's changes.
  await expect(plain).toHaveURL((url) => url.searchParams.get('person') === me);
  await expect(plain.getByRole('row')).toHaveCount(51);
  const first = await plain.getByRole('row').allTextContents();
  await plain.getByRole('link', { name: 'Older' }).click();
  await expect(plain.getByRole('row')).toHaveCount(6);
  await expect(plain.getByRole('link', { name: 'Older' })).toHaveCount(0);
  await plain.getByRole('link', { name: 'Newer' }).click();
  await expect(plain.getByRole('row')).toHaveText(first);
  await context.close();
});
