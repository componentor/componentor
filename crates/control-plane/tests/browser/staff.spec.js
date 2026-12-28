// Staff block an account, and the person who is blocked reads why, appeals, and leaves.
import {
  ACCOUNTS,
  appoint,
  check,
  code,
  comeIn,
  goTo,
  heading,
  newAccount,
  OVERVIEW,
  press,
  send,
  signOut,
  status,
  type,
} from './accounts.js';
import { expect, test } from './support.js';

test.use(ACCOUNTS);

const follow = (page, name) => page.getByRole('link', { name, exact: true }).click();
const BLOCKED = 'Your account is blocked';
const REASON = 'You sent false messages in our name.\nWe have the messages.';

/** Sign in as staff and open the first page. `proof` is a code from the app or a recovery code. */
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
  await goTo(page, 'Cases and people', 'Componentor staff');
}

async function find(page, who) {
  await page.getByLabel('Account ID or email address').fill(who);
  await press(page, 'Find');
}

test('staff see how many installations there are', async ({ page }) => {
  test.slow();
  const staff = await appoint(page);
  await comeInAsStaff(page, staff, code(staff.key, 1));
  // Whatever the other browsers' tests have sent, this one is there.
  const number = crypto.randomUUID().replaceAll('-', '');
  const call = async (body) => page.request.post('/installations', { data: body, headers: { 'content-type': 'application/json' } });
  const answer = await call({ number, version: '0.1.0' });
  expect(answer.status()).toBe(200);
  expect(await answer.json()).toEqual({ newest: '0.3.0' });
  expect((await call({ number, version: '0.1.0', site: 'https://a.example' })).status()).toBe(400);
  await goTo(page, 'Installations');
  await expect(page.getByRole('row').filter({ hasText: 'Called in the last 7 days' }).getByRole('cell')).toHaveText(/^[1-9]\d*$/);
  await expect(page.getByRole('rowheader', { name: '0.1.0' })).toBeVisible();
  await expect(page.getByText(number)).toHaveCount(0);
  await check(page, 'Installations');
});

for (const javaScriptEnabled of [true, false]) {
  test.describe(javaScriptEnabled ? 'with JavaScript' : 'without JavaScript', () => {
    test.use({ javaScriptEnabled });

    test('someone is blocked, appeals, and gets their account back', async ({ page, outside }) => {
      const person = await newAccount(page);
      await signOut(page);
      const staff = await appoint(page);

      await comeInAsStaff(page, staff, code(staff.key, 1));
      await find(page, person);
      await heading(page, 'An account');
      await page.getByLabel(/^Why\./).fill(REASON);
      await press(page, 'Block the account');
      await heading(page, 'A blocked account');
      await status(page).toContainText('The account is blocked');
      await page.getByRole('navigation', { name: 'Where you are' }).getByRole('link', { name: 'Cases and people' }).click();
      await heading(page, 'Componentor staff');
      await goTo(page, OVERVIEW);
      await signOut(page);

      await comeIn(page, 'Google', person);
      await heading(page, BLOCKED);
      await expect(page.getByText('We have the messages.')).toBeVisible();
      // No other page opens.
      await page.goto('/account/details');
      await heading(page, BLOCKED);
      await page.getByLabel('Why should we lift the block?').fill('It wasn’t me.\nSomeone else had my login.');
      await press(page, 'Send the appeal');
      await status(page).toContainText('We’ve got your appeal');
      await expect(page.getByText('Someone else had my login.')).toBeVisible();
      await follow(page, 'Download my data');
      await heading(page, 'Download your data');
      await page.goto('/account');
      await signOut(page);

      await comeInAsStaff(page, staff, staff.codes[0]);
      await find(page, person);
      await expect(page.getByText('Someone else had my login.')).toBeVisible();
      await page.getByLabel(/^Why the block is lifted/).fill('We believe you.');
      await press(page, 'Lift the block');
      await heading(page, 'An account');
      await status(page).toContainText('The block is lifted');
      await page.goto('/account');
      await signOut(page);

      await comeIn(page, 'Google', person);
      await heading(page, OVERVIEW);
      await expect(page.getByText('We believe you.')).toBeVisible();
      expect(outside).toEqual([]);
    });
  });
}

test('everyone else gets the page for an address that doesn’t exist', async ({ page }) => {
  const opens = async (path) => {
    const answer = await page.goto(path);
    return [answer.status(), await page.locator('body').innerText()];
  };
  const missing = await opens('/no-such-page');
  expect(missing[0]).toBe(404);
  expect(await opens('/staff')).toEqual(missing);
  await newAccount(page);
  expect(await opens('/staff')).toEqual(missing);
  await page.goto('/account');
  await expect(page.getByRole('link', { name: 'Cases and people' })).toHaveCount(0);
  await expect(page.getByText('Staff', { exact: true })).toHaveCount(0);
});

test('the staff pages and the page of a blocked person are easy to use everywhere', async ({ page }) => {
  test.slow();
  const person = await newAccount(page);
  await signOut(page);
  const staff = await appoint(page);
  const other = await appoint(page);
  await comeInAsStaff(page, staff, code(staff.key, 1));
  await check(page, 'Componentor staff');
  await find(page, 'nobody@example.com');
  await status(page).toContainText('No account has');
  await find(page, person);
  await check(page, 'An account');
  // A name for something can be long, and so can a word in a reason.
  await page.getByLabel(/^Why\./).fill(`${REASON}\n${'long'.repeat(60)}`);
  await press(page, 'Block the account');
  await check(page, 'A blocked account');
  const there = page.url();
  await page.goto('/account');
  await signOut(page);

  await comeIn(page, 'Google', person);
  await check(page, BLOCKED);
  await page.getByLabel('Why should we lift the block?').fill(`It wasn’t me. ${'long'.repeat(60)}`);
  await press(page, 'Send the appeal');
  await status(page).toContainText('We’ve got your appeal');
  await check(page, BLOCKED);
  await page.goto('/account/delete');
  await check(page, 'Delete your account');
  await page.goto('/account');
  await signOut(page);

  // Someone else answers the appeal than whoever blocked the account.
  await comeInAsStaff(page, other, code(other.key, 1));
  await check(page, 'Componentor staff');
  await follow(page, `Open ${there.split('/').at(-1)}`);
  await check(page, 'A blocked account');
  await page.getByLabel(/^Why the block stays/).fill('We looked at everything again.');
  await press(page, 'Answer that the block stays');
  await status(page).toContainText('The appeal is answered');
  await page.goto('/account');
  await signOut(page);
  await comeIn(page, 'Google', person);
  await check(page, BLOCKED);
});

test('a blocked person who asks to delete the account can still keep it', async ({ page }) => {
  const person = await newAccount(page);
  await signOut(page);
  const staff = await appoint(page);
  await comeInAsStaff(page, staff, code(staff.key, 1));
  await find(page, person);
  await page.getByLabel(/^Why\./).fill(REASON);
  await press(page, 'Block the account');
  await heading(page, 'A blocked account');
  await page.goto('/account');
  await signOut(page);
  await comeIn(page, 'Google', person);
  await heading(page, BLOCKED);
  await send(page, '/account/delete', {});
  await page.goto('/account');
  await expect(page.getByText('Until then you can still keep it.')).toBeVisible();
  await check(page, BLOCKED);
});
