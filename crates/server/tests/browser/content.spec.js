// The lists, the history and the first page. The lists and the history also work without scripts.
import { go } from './building.js';
import { check, expect, heading, join, notice, PHONE, press, test } from './support.js';

const send = (page, method, path, body) => page.evaluate(async ([method, path, body]) => {
  const answer = await fetch(`/api/v1${path}`, { method, headers: { 'content-type': 'application/json' }, body: body && JSON.stringify(body) });
  return answer.json();
}, [method, path, body]);

const TITLES = ['Rye bread', 'Cinnamon buns', 'Opening hours in the summer', '', 'Sourdough, and how to keep it alive for a very long time without a refrigerator'];

/** Some entries of the person's own, one of each state. */
async function fill(page) {
  const entries = [];
  for (const title of TITLES) entries.push(await send(page, 'POST', '/content/post', { title, content: { root: [{ type: 'core/paragraph', props: { text: 'We bake on Mondays' } }] } }));
  const [rye, buns, , , sourdough] = entries;
  for (const { id, version } of [rye, buns]) await send(page, 'POST', `/entries/${id}/publish`, { version });
  const { version, content } = await send(page, 'GET', `/entries/${buns.id}`);
  await send(page, 'POST', `/entries/${buns.id}/edits`, { version, edits: [{ do: 'replace_text', block: content.root[0].id, text: 'We bake on Fridays, too' }] });
  await send(page, 'POST', `/entries/${sourdough.id}/trash`, {});
  return entries;
}

test('the lists, the history and the first page are easy to use for everyone', async ({ page, browserName }) => {
  await join(page, browserName, 'editor', 'Kari Writer');
  await page.goto('/dashboard/content/page?search=nothing-is-called-this');
  await check(page, 'list-nothing');
  const [, buns] = await fill(page);
  await page.goto('/dashboard/content/post?author=me');
  await check(page, 'list');
  await page.getByRole('checkbox', { name: /Cinnamon/ }).check();
  await check(page, 'list-chosen');
  await page.goto('/dashboard/content/post?author=me&status=trash');
  await check(page, 'list-trash');
  await page.getByRole('button', { name: /More for/ }).click();
  await page.getByRole('menuitem', { name: 'Delete for good' }).click();
  await heading(page, 'Delete this for good?');
  await check(page, 'delete');
  await page.goto('/dashboard');
  await check(page, 'home');
  await page.goto(`/dashboard/entries/${buns.id}/history`);
  await page.getByRole('link', { name: /Edited/ }).click();
  await expect(page.locator('ins')).toHaveText('Fridays, too');
  await check(page, 'history');
  await press(page, 'Take back this change');
  await notice(page).toContainText('It’s taken back.');
  await page.getByRole('link', { name: /Published/ }).click();
  await expect(page.getByRole('heading', { name: 'Status' })).toBeVisible();
  await check(page, 'history-status');
});

test('the trail and the window say what something is called as soon as it is saved', async ({ page, browserName }) => {
  await join(page, browserName, 'editor', 'Tina Title');
  const site = 'Harbour Workshop';
  const save = page.locator('[data-save]');
  const { id: post } = await send(page, 'POST', '/content/post', { title: '' });
  await page.goto(`/dashboard/entries/${post}`);
  const here = page.locator('.crumbs [aria-current="page"]');
  await expect(here).toHaveText('No title');
  await expect(page).toHaveTitle(`No title · ${site}`);
  await page.getByRole('textbox', { name: 'Title', exact: true }).fill('Rye bread');
  await expect(here).toHaveText('Rye bread');
  await expect(page).toHaveTitle(`Rye bread · ${site}`);
  await expect(save).toHaveAttribute('data-save', 'saved');
  await page.getByRole('textbox', { name: 'Title', exact: true }).fill('');
  await expect(here).toHaveText('No title');
  await expect(page).toHaveTitle(`No title · ${site}`);

  const { id } = await send(page, 'POST', '/content/page', { title: '' });
  await go(page, id);
  await expect(page).toHaveTitle(`No title · ${site}`);
  await page.getByRole('textbox', { name: 'Title', exact: true }).fill('Our bakery');
  await expect(page).toHaveTitle(`Our bakery · ${site}`);
});

test('taking something back that has changed again shows both', async ({ page, browserName }) => {
  await join(page, browserName, 'editor', 'Kari Writer');
  const entry = await send(page, 'POST', '/content/post', { title: 'Bread', content: { root: [{ type: 'core/paragraph', props: { text: 'One' } }] } });
  const [{ id: block }] = entry.content.root;
  const write = (version, text) => send(page, 'POST', `/entries/${entry.id}/edits`, { version, edits: [{ do: 'replace_text', block, text }] });
  const { entry: second } = await write(entry.version, 'Two');
  await send(page, 'POST', `/entries/${entry.id}/publish`, { version: second.version });
  await write((await send(page, 'GET', `/entries/${entry.id}`)).version, 'Three');
  const { changes } = await send(page, 'GET', `/entries/${entry.id}/history`);
  const older = changes.filter(({ action }) => action === 'edit').at(-1);
  await page.goto(`/dashboard/entries/${entry.id}/history?change=${older.change}`);
  await press(page, 'Take back this change');
  await expect(page.getByRole('alert')).toContainText('This can’t be taken back by itself');
  await expect(page.getByRole('alert')).toContainText('Three');
  await expect(page.getByRole('alert')).toContainText('One');
  await check(page, 'history-refused');
});

test('choosing several works with the keyboard, and filters answer at once', async ({ page, browserName }) => {
  await join(page, browserName, 'editor', 'Kari Writer');
  await fill(page);
  await page.goto('/dashboard/content/post?author=me');
  await page.getByLabel('Order').selectOption('Newest first');
  await expect(page).toHaveURL(/sort=created/);
  await expect(page).toHaveURL(/author=me/);
  await page.getByRole('checkbox', { name: 'Select all' }).focus();
  await page.keyboard.press('Space');
  const rows = page.locator('[data-row]');
  await expect(page.locator('[data-count]')).toContainText(String(await rows.count()));
  await page.getByRole('button', { name: 'Move to trash', exact: true }).first().focus();
  await page.keyboard.press('Enter');
  await notice(page).toContainText('4 are moved to the trash.');
  await expect(page.getByRole('link', { name: 'Rye bread' })).toHaveCount(0);
});

test.describe('before the scripts have started', () => {
  /** Open a page whose script takes its time. Gives what lets the script through. */
  async function openSlowly(page, address) {
    const script = Promise.withResolvers();
    await page.route('**/dashboard/parts.js', async (route) => {
      await script.promise;
      await route.continue();
    });
    await page.goto(address, { waitUntil: 'commit' });
    return async () => {
      expect(await page.evaluate(() => customElements.get('c-list'))).toBeUndefined();
      script.resolve();
    };
  }

  test('what is chosen in a list counts', async ({ page, browserName }) => {
    await join(page, browserName, 'editor', 'Kari Writer');
    await fill(page);
    const start = await openSlowly(page, '/dashboard/content/post?author=me');
    const all = page.getByRole('checkbox', { name: 'Select all' });
    const rows = page.locator('[data-row]');
    await all.focus();
    await page.keyboard.press('Space');
    await expect(all).toBeChecked();
    await expect(page.locator('[data-row]:checked')).toHaveCount(0);
    await start();
    await expect(page.locator('[data-count]')).toHaveText('4 selected');
    await expect(all).toBeChecked();
    await expect(page.locator('[data-row]:checked')).toHaveCount(await rows.count());

    const again = await openSlowly(page, '/dashboard/content/post?author=me');
    await rows.first().focus();
    await page.keyboard.press('Space');
    await again();
    await expect(page.locator('[data-count]')).toHaveText('1 selected');
    await rows.last().click({ modifiers: ['Shift'] });
    await expect(page.locator('[data-count]')).toHaveText('4 selected');
  });

  test('a filter asks for its list, once', async ({ page, browserName }) => {
    await join(page, browserName, 'editor', 'Kari Writer');
    await fill(page);
    const start = await openSlowly(page, '/dashboard/content/post?author=me');
    const asked = [];
    page.on('request', (request) => request.isNavigationRequest() && asked.push(new URL(request.url()).search));
    const order = page.getByLabel('Order');
    await order.selectOption('Newest first');
    await start();
    await expect(page).toHaveURL(/sort=created/);
    await expect(page).toHaveURL(/author=me/);
    // Going back from another choice shows the list as it was, and stays there.
    await page.waitForLoadState();
    await order.selectOption('Last changed first');
    await expect(page).not.toHaveURL(/sort=created/);
    await page.waitForLoadState();
    await page.goBack();
    await expect(page).toHaveURL(/sort=created/);
    await expect(order).toHaveValue('created');
    await page.getByRole('checkbox', { name: 'Select all' }).check();
    await expect(page.locator('[data-count]')).toHaveText('4 selected');
    expect(asked.map((search) => new URLSearchParams(search).get('sort'))).toEqual(['created', '', 'created']);
  });

  test('a menu that is open is used with the keyboard', async ({ page, browserName }) => {
    await join(page, browserName, 'editor', 'Kari Writer');
    await fill(page);
    const start = await openSlowly(page, '/dashboard/content/post?author=me');
    await page.getByRole('button', { name: 'More for Rye bread' }).focus();
    await page.keyboard.press('Enter');
    await expect(page.locator(':popover-open')).toHaveCount(1);
    await start();
    await expect(page.getByRole('menuitem', { name: 'Edit' })).toBeFocused();
    await page.keyboard.press('ArrowDown');
    await expect(page.getByRole('menuitem', { name: 'Preview' })).toBeFocused();
  });
});

test.describe('without scripts', () => {
  test('the lists, the history and the buttons work', async ({ page, browser, browserName }) => {
    await join(page, browserName, 'editor', 'Kari Writer');
    const [, buns] = await fill(page);
    const plain = await browser.newContext({
      javaScriptEnabled: false, storageState: await page.context().storageState(), baseURL: new URL(page.url()).origin, viewport: PHONE,
    });
    const quiet = await plain.newPage();
    await quiet.goto('/dashboard/content/post');
    await quiet.getByLabel('Show by author').selectOption('By you');
    await quiet.getByRole('searchbox').fill('cinnamon');
    await quiet.getByRole('button', { name: 'Show', exact: true }).click();
    await expect(quiet).toHaveURL(/author=me/);
    await expect(quiet.getByRole('row')).toHaveCount(2);
    await quiet.getByRole('link', { name: 'Cinnamon buns' }).click();
    await expect(quiet.getByText('Writing needs JavaScript.')).toBeVisible();
    await expect(quiet.getByText('We bake on Fridays, too')).toBeVisible();
    await quiet.getByRole('button', { name: 'Publish changes' }).click();
    await expect(quiet.getByRole('status').first()).toContainText('It’s published.');
    await quiet.goto(`/dashboard/entries/${buns.id}/history`);
    await quiet.getByRole('link', { name: /Edited/ }).click();
    await expect(quiet.locator('ins')).toHaveText('Fridays, too');
    await quiet.goto('/dashboard/content/post?author=me');
    await quiet.getByRole('checkbox', { name: /Rye/ }).check();
    await quiet.getByRole('button', { name: 'Move to trash' }).first().click();
    await expect(quiet.getByRole('status').first()).toContainText('1 is moved to the trash.');
    await plain.close();
  });
});
