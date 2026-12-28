// Staff look at an account with many site names, warn its owner, and decide after the 14 days. The owner answers and
// appeals. And staff close complaints.
import { randomUUID } from 'node:crypto';
import { DatabaseSync } from 'node:sqlite';
import {
  ACCOUNTS,
  DATABASE,
  OVERVIEW,
  appoint,
  check,
  code,
  comeIn,
  goTo,
  heading,
  newAccount,
  press,
  signOut,
  status,
  type,
} from './accounts.js';
import { expect, test } from './support.js';

test.use(ACCOUNTS);

const follow = (page, name) => page.getByRole('link', { name, exact: true }).first().click();
const REASON = 'You have many names of shops in one town.\nAre they for sale?';
const LONG = 'long'.repeat(60);
const DAY = 24 * 60 * 60 * 1000;
const at = (time) => new Date(time).toISOString().replace(/\.\d+Z$/, '+00:00');

function change(changes) {
  const database = new DatabaseSync(DATABASE, { timeout: 10_000 });
  const result = changes(database);
  database.close();
  return result;
}

/** Give someone so many names, reserved one a week, and put the account on the list as the daily job does. */
function hoard(email, start, howMany = 21) {
  return change((database) => {
    const { account } = database
      .prepare(`select m.account_id as account from memberships m join people p on p.id = m.person_id where p.email = ?`)
      .get(email);
    const reserve = database.prepare(`insert into site_names (id, name, account_id, reserved_at) values (?, ?, ?, ?)`);
    for (let week = 0; week < howMany; week += 1) {
      reserve.run(randomUUID(), `${start}-${week}`, account, at(Date.now() - 7 * DAY * week));
    }
    const review = randomUUID();
    const now = at(Date.now());
    database.prepare(`insert into name_reviews (id, account_id, listed_at) values (?, ?, ?)`).run(review, account, now);
    database
      .prepare(`insert into name_review_signs (review_id, sign, names, accounts, seen_at) values (?, 'many', ?, 1, ?)`)
      .run(review, howMany, now);
    return { account, review };
  });
}

/** As if the 14 days of this account's warning had started so long ago that they are over. */
function twoWeeksLater(account) {
  const then = at(Date.now() - 14 * DAY - 60_000);
  change((database) =>
    database.prepare(`update name_cases set starts_at = ? where account_id = ? and decided_at is null`).run(then, account),
  );
}

async function comeInAsStaff(page, { email }, proof) {
  await comeIn(page, 'Google', email);
  await heading(page, 'One more step');
  if (proof.length > 6) {
    await page.getByText('Use a recovery code').click();
    await type(page, /^Recovery code/, proof);
  } else {
    await type(page, 'The 6 digits', proof);
  }
  await heading(page, OVERVIEW);
}

/** Leave this account for another. */
async function changeTo(page, comes) {
  await page.goto('/account');
  await signOut(page);
  await comes();
}

const start = () => `shop${randomUUID().slice(0, 8)}`;

for (const javaScriptEnabled of [true, false]) {
  test.describe(javaScriptEnabled ? 'with JavaScript' : 'without JavaScript', () => {
    test.use({ javaScriptEnabled });

    test('an owner is warned, answers, loses a name and gets it back', async ({ page, outside }) => {
      test.slow();
      const person = await newAccount(page);
      const shop = start();
      const { account, review } = hoard(person, shop);
      await signOut(page);
      const staff = await appoint(page);

      await comeInAsStaff(page, staff, code(staff.key, 1));
      await page.goto('/staff');
      await follow(page, `Open the review of ${account}`);
      await heading(page, 'An account to review');
      await expect(page.getByText('21 names', { exact: true })).toBeVisible();
      await follow(page, 'Warn the owner');
      await page.getByLabel(`${shop}-0`, { exact: true }).check();
      await page.getByLabel(`${shop}-1`, { exact: true }).check();
      await page.getByLabel(/^Why\./).fill(REASON);
      await press(page, 'Send the warning');
      await heading(page, 'A warning about site names');
      await expect(page.getByText(person)).toBeVisible();
      await press(page, 'The email was sent');
      await status(page).toContainText('The email was sent');
      await expect(page.getByRole('button', { name: 'End the warning, and keep every name' })).toBeVisible();
      await expect(page.getByRole('button', { name: 'Decide' })).toHaveCount(0);
      const there = page.url();

      await changeTo(page, () => comeIn(page, 'Google', person));
      const notice = page.getByRole('region', { name: 'We may have to release some of your site names' });
      await expect(notice).toContainText('Hoarding names, or holding them for resale, is not allowed.');
      await page.goto('/account/names/new');
      await expect(page.getByText('You can’t reserve more names until')).toBeVisible();
      await expect(page.getByLabel('Site name', { exact: true })).toHaveCount(0);
      await page.goto('/account/details');
      await notice.getByText('See why, and answer').click();
      await expect(notice.getByText('Are they for sale?')).toBeVisible();
      await notice.getByLabel('What do you plan to use the names for?').fill('I build sites for shops.\nReally.');
      await press(page, 'Send the answer');
      await status(page).toContainText('We’ve got your answer');
      await heading(page, 'A warning about your site names');

      twoWeeksLater(account);
      await changeTo(page, () => comeInAsStaff(page, staff, staff.codes[0]));
      await page.goto(there);
      await expect(page.getByText('I build sites for shops.')).toBeVisible();
      await page.getByRole('group', { name: `${shop}-0` }).getByLabel('Release').check();
      await page.getByRole('group', { name: `${shop}-1` }).getByLabel('Keep').check();
      await page.getByLabel(/^Why\./).fill('This one is for sale on another site.');
      await press(page, 'Decide');
      await status(page).toContainText('1 name is released');

      await changeTo(page, () => comeIn(page, 'Google', person));
      await expect(notice).toHaveCount(0);
      await expect(page.getByText('Some names were released or frozen.')).toBeVisible();
      await goTo(page, 'Site names', 'Your site names');
      await follow(page, `See why for ${shop}-0`);
      await heading(page, 'What we decided about your site names');
      await expect(page.getByText('This one is for sale on another site.')).toBeVisible();
      await page.getByLabel('Why should we change it?').fill('That isn’t me.');
      await press(page, 'Send the appeal');
      await status(page).toContainText('We’ve got your appeal');
      await expect(page.getByText('Nobody else can have what we released until we’ve answered your appeal')).toBeVisible();

      await changeTo(page, () => comeInAsStaff(page, staff, staff.codes[1]));
      await page.goto('/staff');
      await follow(page, `Open the appeal of ${account}`);
      await expect(page.getByText('That isn’t me.')).toBeVisible();
      await expect(page.getByText('What was released waits for the answer to the appeal.')).toBeVisible();
      await page.getByLabel(/^Why it’s undone/).fill('We believe you.');
      await press(page, 'Undo');
      await status(page).toContainText('Undone.');
      await page.goto(`/staff/reviews/${review}`);
      await heading(page, 'A closed review');

      await changeTo(page, () => comeIn(page, 'Google', person));
      await goTo(page, 'Site names', 'Your site names');
      await expect(page.getByRole('link', { name: `Release ${shop}-0`, exact: true })).toBeVisible();
      expect(outside).toEqual([]);
    });
  });
}

test('staff close a complaint, also with the keyboard alone', async ({ page, browserName }) => {
  test.slow();
  // Safari on a Mac passes over buttons unless Alt is held.
  const next = browserName === 'webkit' && process.platform === 'darwin' ? 'Alt+Tab' : 'Tab';
  const person = await newAccount(page);
  const shop = start();
  hoard(person, shop, 2);
  await signOut(page);
  const staff = await appoint(page);
  await comeInAsStaff(page, staff, code(staff.key, 1));
  await page.goto('/staff/complaints/new');
  await page.getByLabel('Site name').focus();
  await page.keyboard.type(`${shop}-1`);
  await page.keyboard.press(next);
  await page.keyboard.type('Mr. Baker, baker@example.org');
  await page.keyboard.press(next);
  await page.keyboard.type('That is my shop.');
  await page.keyboard.press(next);
  await expect(page.getByRole('button', { name: 'Save the complaint' })).toBeFocused();
  await page.keyboard.press('Enter');
  await heading(page, 'A complaint about a site name');
  await expect(page.getByText('That is my shop.')).toBeVisible();

  const nothing = page.getByRole('radio', { name: /^Nothing\./ });
  await nothing.focus();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  await expect(page.getByRole('radio', { name: /^Freeze the name\./ })).toBeChecked();
  await page.keyboard.press(next);
  await page.keyboard.type('It’s somebody’s brand.');
  await page.keyboard.press(next);
  await page.keyboard.press('Enter');
  await status(page).toContainText('The complaint is closed.');
  await heading(page, 'A decision about site names');

  await changeTo(page, () => comeIn(page, 'Google', person));
  await goTo(page, 'Site names', 'Your site names');
  await follow(page, `See why for ${shop}-1`);
  await expect(page.getByText('It’s somebody’s brand.')).toBeVisible();
  await expect(page.locator('body')).not.toContainText('Baker');
});

test('the pages about site names are easy to use everywhere', async ({ page }) => {
  // More than twenty pages, one after the other: two minutes in Firefox on a computer that is busy.
  test.setTimeout(480_000);
  const person = await newAccount(page);
  // As long as a name can be.
  const shop = `${start()}-${'x'.repeat(24)}`;
  const { account, review } = hoard(person, shop);
  await signOut(page);
  const staff = await appoint(page);
  const other = await appoint(page);
  await comeInAsStaff(page, staff, code(staff.key, 1));
  await page.goto('/staff');
  await check(page, 'Componentor staff');
  await page.goto(`/staff/reviews/${review}`);
  await check(page, 'An account to review');
  await page.goto(`/staff/reviews/${review}/warn`);
  await check(page, 'Warn the owner');
  await page.getByLabel(`${shop}-0`, { exact: true }).check();
  await page.getByLabel(`${shop}-1`, { exact: true }).check();
  await page.getByLabel(/^Why\./).fill(`${REASON} ${LONG}`);
  await press(page, 'Send the warning');
  await check(page, 'A warning about site names');
  const there = page.url();
  await press(page, 'The email was sent');
  await status(page).toContainText('The email was sent');

  await page.goto('/staff/complaints/new');
  await check(page, 'Add a complaint');
  await page.getByLabel('Site name').fill(`${shop}-2`);
  await page.getByLabel(/^Who complained/).fill(LONG);
  await page.getByLabel('What they say').fill(LONG);
  await press(page, 'Save the complaint');
  await check(page, 'A complaint about a site name');
  await page.getByRole('radio', { name: /^Freeze the name\./ }).check();
  await page.getByLabel(/^Why\./).fill(LONG);
  await press(page, 'Close the complaint');
  await check(page, 'A decision about site names');

  await changeTo(page, () => comeIn(page, 'Google', person));
  await check(page, OVERVIEW);
  await page.getByText('See why, and answer').click();
  await check(page, OVERVIEW);
  await page.goto('/account/names/new');
  await check(page, 'Reserve a site name');
  await page.goto(`/account/cases/${there.split('/').at(-1)}`);
  await check(page, 'A warning about your site names');
  await page.getByLabel('What do you plan to use the names for?').fill(LONG);
  await press(page, 'Send the answer');
  await status(page).toContainText('We’ve got your answer');
  await check(page, 'A warning about your site names');
  await page.goto('/account/names');
  await check(page, 'Your site names');
  await follow(page, `See why for ${shop}-2`);
  await check(page, 'What we decided about your site names');
  await page.goto('/account/names');
  await follow(page, `${shop}-2`);
  await check(page, 'Your name is reserved');

  twoWeeksLater(account);
  await changeTo(page, () => comeInAsStaff(page, staff, staff.codes[0]));
  await page.goto(there);
  await check(page, 'A warning about site names');
  await page.getByRole('group', { name: `${shop}-0` }).getByLabel('Release').check();
  await page.getByRole('group', { name: `${shop}-1` }).getByLabel('Keep').check();
  await page.getByLabel(/^Why\./).fill(LONG);
  await press(page, 'Decide');
  await status(page).toContainText('1 name is released');
  await check(page, 'A decision about site names');

  await changeTo(page, () => comeIn(page, 'Google', person));
  await goTo(page, 'Site names', 'Your site names');
  await follow(page, `${shop}-0`);
  await check(page, 'This name is released');
  await follow(page, 'See why, and how to appeal');
  await page.getByLabel('Why should we change it?').fill(LONG);
  await press(page, 'Send the appeal');
  await status(page).toContainText('We’ve got your appeal');
  await check(page, 'What we decided about your site names');

  // Someone else answers the appeal than whoever decided.
  await changeTo(page, () => comeInAsStaff(page, other, code(other.key, 1)));
  await page.goto('/staff');
  await check(page, 'Componentor staff');
  await follow(page, `Open the appeal of ${account}`);
  await check(page, 'A decision about site names');
  await page.getByLabel(/^Why the decision stays/).fill(LONG);
  await press(page, 'Answer that it stays');
  await status(page).toContainText('The appeal is answered');
  await page.goto('/staff');
  await page.getByLabel('Account ID or email address').fill(person);
  await press(page, 'Find');
  await check(page, 'An account');
  await changeTo(page, () => comeIn(page, 'Google', person));
  await page.goto(`/account/cases/${there.split('/').at(-1)}`);
  await check(page, 'What we decided about your site names');
});
