// Notices at the top of the account pages, the question for another address, and the list of deleted accounts.
import { randomUUID } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import {
  ACCOUNTS,
  DATABASE,
  OVERVIEW,
  check,
  code,
  goTo,
  heading,
  longProtected,
  newAccount,
  press,
  status,
  turnOn,
  type,
} from './accounts.js';
import { expect, test } from './support.js';

test.use(ACCOUNTS);

function change(sql, ...values) {
  const database = new DatabaseSync(DATABASE, { timeout: 10_000 });
  const rows = database.prepare(sql).all(...values);
  database.close();
  return rows;
}

/** Tell this person something, as if someone had run `notice:add` on the server. Only they and the
 * other people of this file see it: everyone else came later, because the account and the notice are from long ago. */
function tell(email, { title, text, link = null, changes = null, applies = null }) {
  const then = '2020-01-01T00:00:00+00:00';
  change('update people set created_at = ? where email = ? returning id', then, email);
  change(
    `insert into notices (id, title, text, link, changes_link, applies_at, made_by, made_at)
     values (?, ?, ?, ?, ?, ?, 'Test', ?) returning id`,
    randomUUID(), title, text, link, changes, applies, then,
  );
}

const TERMS = {
  text: 'We added a part about site names.\nEverything else is as before.',
  link: '/terms',
  changes: '/privacy',
  applies: '2030-03-01T00:00:00+00:00',
};

test('a notice stays until it is closed, and then in the list', async ({ page }) => {
  const title = `New terms ${randomUUID().slice(0, 8)}`;
  tell(await newAccount(page), { title, ...TERMS });
  await page.goto('/account');
  await expect(page.getByRole('heading', { name: title })).toBeVisible();
  await expect(page.getByRole('region', { name: title })).toContainText('The new terms apply from March 1, 2030.');
  await check(page, OVERVIEW);
  await page.goto('/account/details');
  await check(page, 'Your details');

  // With the keyboard alone.
  const close = page.getByRole('button', { name: `Close the notice “${title}”` });
  await close.focus();
  await expect(close).toBeFocused();
  await page.keyboard.press('Enter');
  await status(page).toContainText('The notice is closed.');
  await expect(page.getByRole('heading', { name: title })).toHaveCount(0);
  await page.getByRole('link', { name: 'Read it again' }).click();
  await heading(page, 'Notices from us');
  await expect(page.getByRole('heading', { name: title })).toBeVisible();
  await check(page, 'Notices from us');
});

test('an address that our emails do not reach asks for another one', async ({ page }) => {
  const email = await newAccount(page);
  change(
    `insert into unreachable_addresses (person_id, address, since)
     select id, email, '2026-01-01T00:00:00+00:00' from people where email = ? returning person_id`,
    email,
  );
  await page.goto('/account');
  await expect(page.getByText(`Our emails don’t reach you at ${email}.`)).toBeVisible();
  await check(page, OVERVIEW);
  await press(page, 'It works now');
  await status(page).toContainText(`We write to ${email} again.`);
  await expect(page.getByText('Our emails don’t reach you')).toHaveCount(0);
});

test('a deleted account is on the list outside the database', async ({ page }) => {
  const email = await newAccount(page);
  await goTo(page, 'Your details');
  const id = await page.getByText('Your account ID').locator('.mono').textContent();
  const { key } = await turnOn(page);
  longProtected(email);
  await page.goto('/account/delete');
  if (new URL(page.url()).pathname === '/account/confirm') {
    await type(page, /code/i, code(key, 1));
  }
  await check(page, 'Delete your account');
  await expect(page.getByText('in a list outside the database')).toBeVisible();
  await press(page, 'Delete my account now');
  await heading(page, 'Your account is deleted');
  // The day and a signature, and nothing about who it was.
  expect(readFileSync(join(process.env.DELETED_ACCOUNTS_DIR, id), 'utf8')).toMatch(/^\d{4}-\d\d-\d\d\n[0-9a-f]{64}\n$/);
});

test.describe('without JavaScript', () => {
  test.use({ javaScriptEnabled: false });

  test('a notice can be read and closed', async ({ page }) => {
    const title = `We move ${randomUUID().slice(0, 8)}`;
    tell(await newAccount(page), { title, text: 'Words.', link: 'https://example.com/more' });
    await page.goto('/account');
    await expect(page.getByRole('region', { name: title }).getByRole('link', { name: 'Read more' })).toBeVisible();
    await page.getByRole('button', { name: `Close the notice “${title}”` }).click();
    await status(page).toContainText('The notice is closed.');
    await expect(page.getByRole('heading', { name: title })).toHaveCount(0);
  });
});
