// The second look at menus: what the window about other people's changes does at its edges.
import { expect, forgetLostRequests, join, test } from './support.js';
import { photo, put } from './pictures.js';

const api = (page, method, path, body) => page.evaluate(async ([method, path, body]) => {
  const headers = body ? { 'content-type': 'application/json' } : {};
  const answer = await fetch(`/api/v1${path}`, { method, headers, body: body && JSON.stringify(body) });
  return answer.json();
}, [method, path, body]);

async function open(page, browserName) {
  await join(page, browserName, 'editor', 'Mia Menu');
  const items = [{ address: '/bread', names: { en: 'Bread' } }, { address: '/cakes', names: { en: 'Cakes' } }];
  const menu = await api(page, 'POST', '/menus', { name: `Menu ${crypto.randomUUID().slice(0, 8)}`, items });
  await page.goto(`/dashboard/menus/${menu.id}`);
  const now = () => api(page, 'GET', `/menus/${menu.id}`);
  /** What someone else does to the first item. */
  const theirs = async (first) => {
    const { version, items } = await now();
    const answer = await api(page, 'POST', `/menus/${menu.id}/change`, { version, items: items.map(({ id }, index) => ({ id, ...(index ? {} : first) })) });
    expect(answer.error).toBeUndefined();
  };
  await page.locator('.tree-open').first().click();
  const dialog = page.getByRole('dialog');
  return { menu, now, theirs, dialog, name: dialog.getByLabel('Name in the menu'), goes: dialog.locator('[name=address]'), notice: dialog.locator('.notice') };
}
const button = (place, name) => place.getByRole('button', { name, exact: true });

test('taking theirs leaves what was typed in another field', async ({ page, browserName }) => {
  const { theirs, name, goes, notice } = await open(page, browserName);
  await goes.fill('/typed-here');
  // Only the other one has written a name so far, so it's simply there.
  await theirs({ names: { en: 'Buns' } });
  await expect(name).toHaveValue('Buns');
  await expect(notice).toHaveCount(0);
  await expect(goes).toHaveValue('/typed-here');
  await name.fill('Mine');
  await theirs({ names: { en: 'Loaves' } });
  await expect(notice).toContainText('Loaves');
  await expect(notice).not.toContainText('/typed-here');
  await button(notice, 'Use theirs').click();
  await expect(name).toHaveValue('Loaves');
  await expect(goes).toHaveValue('/typed-here');
});

test('keeping mine never takes theirs, also when nothing was typed', async ({ page, browserName }) => {
  const { theirs, name, notice } = await open(page, browserName);
  await theirs({ names: { en: 'Loaves' } });
  // Not asking is just as good.
  await expect(page.locator('.tree-item b').first()).toHaveText('Loaves');
  if (await notice.count()) {
    await button(notice, 'Keep mine').click();
    await expect(name).toHaveValue('Bread');
  }
});

test('a second change while someone chooses is what they choose about', async ({ page, browserName }) => {
  const { theirs, name, goes, notice, dialog, now } = await open(page, browserName);
  await name.fill('Mine');
  await theirs({ names: { en: 'First' } });
  await expect(notice).toContainText('First');
  await theirs({ names: { en: 'Second' }, address: '/second' });
  await expect(notice).toContainText('Second');
  await expect(notice).toHaveCount(1);
  await button(notice, 'Keep mine').click();
  await theirs({ names: { en: 'Third' } });
  await expect(notice).toContainText('Third');
  await button(dialog, 'Save').click();
  await expect(dialog.getByRole('alert').filter({ hasText: 'Someone has changed this' })).toBeVisible();
  expect((await now()).items[0].names.en).toBe('Third');
  await button(notice, 'Use theirs').click();
  await expect(name).toHaveValue('Third');
  await expect(goes).toHaveValue('/second');
});

test('someone who stands on a choice isn’t thrown out of the window by a second change', async ({ page, browserName }) => {
  const { theirs, name, notice, dialog } = await open(page, browserName);
  await name.fill('Mine');
  await theirs({ names: { en: 'First' } });
  await button(notice, 'Keep mine').focus();
  await theirs({ names: { en: 'Second' } });
  await expect(notice).toContainText('Second');
  expect(await dialog.evaluate((dialog) => dialog.contains(document.activeElement))).toBe(true);
});

async function picture(page, browserName) {
  await join(page, browserName, 'editor', 'Dag Describer');
  const { id } = await put(page, photo(`p-${crypto.randomUUID().slice(0, 8)}.png`));
  await page.goto(`/dashboard/media/${id}`);
  const now = async () => (await api(page, 'GET', `/media/${id}`)).picture;
  const theirs = async (edit) => api(page, 'POST', `/media/${id}/change`, { version: (await now()).version, ...edit });
  const caption = page.getByRole('textbox', { name: 'Caption' });
  const type = (words) => caption.evaluate((field, words) => {
    field.value = words;
    field.dispatchEvent(new Event('input', { bubbles: true }));
  }, words);
  return { id, now, theirs, caption, type, notice: page.locator('.notice').filter({ hasText: 'Someone else has changed this' }), state: page.locator('[data-save]') };
}

test('someone else can write back what was sent from here before', async ({ page, browserName }) => {
  const { now, theirs, caption, type, notice, state } = await picture(page, browserName);
  await page.clock.install();
  await type('A');
  await page.clock.runFor(2_000);
  await expect.poll(async () => (await now()).caption).toBe('A');
  await expect(state).toHaveText('Saved');
  await theirs({ caption: 'B' });
  await expect(caption).toHaveValue('B');
  await type('C');
  await theirs({ caption: 'A' });
  await expect(page.locator('[data-about-picture] [name=caption]')).toHaveJSProperty('defaultValue', 'A');
  await page.clock.runFor(2_000);
  await page.waitForTimeout(500);
  expect((await now()).caption).toBe('A');
  await expect(notice).toContainText('A');
});

test('a second change to a picture is what someone chooses about', async ({ page, browserName }) => {
  const { now, theirs, caption, type, notice } = await picture(page, browserName);
  await page.clock.install();
  await type('Mine');
  await theirs({ caption: 'First' });
  await expect(notice).toContainText('First');
  await theirs({ caption: 'Second' });
  await expect(notice).toContainText('Second');
  await expect(notice).toHaveCount(1);
  await page.clock.runFor(2_000);
  expect((await now()).caption).toBe('Second');
  await button(notice, 'Use theirs').click();
  await expect(caption).toHaveValue('Second');
});

test('a picture that went to the trash while someone chose is no trouble', async ({ page, browserName, problems }) => {
  const { id, now, theirs, type, notice } = await picture(page, browserName);
  await type('Mine');
  await theirs({ caption: 'First' });
  await page.waitForTimeout(1500);
  await api(page, 'POST', `/media/${id}/trash`, { version: (await now()).version });
  await page.waitForTimeout(1500);
  if (await notice.count()) await button(notice, 'Keep mine').click();
  await page.waitForTimeout(1500);
  forgetLostRequests(problems);
});

test('whoever stands on a choice keeps a place in the window when the item is removed', async ({ page, browserName }) => {
  const { menu, now, theirs, name, notice, dialog } = await open(page, browserName);
  await name.fill('Mine');
  await theirs({ names: { en: 'Theirs' } });
  await button(notice, 'Keep mine').focus();
  const { version, items } = await now();
  await api(page, 'POST', `/menus/${menu.id}/change`, { version, items: [{ id: items[1].id }] });
  await expect(dialog).toContainText('isn’t there any more');
  expect(await dialog.evaluate((dialog) => dialog.contains(document.activeElement))).toBe(true);
});

test('a long address of someone else fits in the window on a phone', async ({ page, browserName }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  const { theirs, goes, notice, dialog } = await open(page, browserName);
  await goes.fill('/mine');
  await theirs({ address: `https://example.com/${'x'.repeat(100)}` });
  await expect(notice).toContainText('https://example.com/');
  expect(await dialog.evaluate((dialog) => dialog.scrollWidth - dialog.clientWidth)).toBeLessThanOrEqual(0);
});

test('two people who let an item lead to something else choose too', async ({ page, browserName }) => {
  const { theirs, name, notice, dialog, now } = await open(page, browserName);
  const entry = await api(page, 'POST', '/content/page', { title: `Rolls ${crypto.randomUUID().slice(0, 8)}` });
  await dialog.getByRole('link', { name: /^Change.*Leads to/ }).click();
  await button(page.getByRole('dialog', { name: 'Leads to' }), 'Front page').click();
  await expect(dialog.locator('.chosen').first()).toContainText('Front page');
  await theirs({ entry: entry.id, names: { en: 'Bread' } });
  await expect(notice).toContainText(`Leads to: Page · ${entry.title}`);
  await button(notice, 'Use theirs').click();
  await expect(dialog.locator('.chosen').first()).toContainText(entry.title);
  await expect(name).toHaveValue('Bread');
  await button(dialog, 'Save').click();
  await expect(dialog).toHaveCount(0);
  expect((await now()).items[0].entry).toBe(entry.id);
});
