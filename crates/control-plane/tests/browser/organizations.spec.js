// Someone makes an organization and invites others with a link, and staff decide something about it.
import {
  ACCOUNTS,
  appoint,
  approve,
  check,
  code,
  comeIn,
  goTo,
  heading,
  newAccount,
  OVERVIEW,
  PHONE,
  press,
  send,
  signOut,
  somebody,
  status,
  turnOn,
  type,
  unique,
} from './accounts.js';
import { expect, test } from './support.js';

test.use(ACCOUNTS);

const follow = (page, name) => page.getByRole('link', { name, exact: true }).click();
const choose = (page, role) => page.getByRole('radio', { name: new RegExp(`^${role}`) }).check();
const linkOn = (page) => page.getByLabel('Invitation link').inputValue();
const LOOKED = /I’ve looked for an appeal by email/;

/** Make an organization, and stay on its page. */
async function organize(page, name) {
  await page.goto('/account/organizations/new');
  await page.getByLabel('Name', { exact: true }).fill(name);
  await press(page, 'Create the organization');
  await heading(page, name);
  return page.url();
}

/** Make a link on the page of an organization. */
async function invite(page, role) {
  await choose(page, role);
  await press(page, 'Make a link');
  await heading(page, 'Your link is ready');
  return linkOn(page);
}

/** Open a link. Without scripts, people paste it. */
async function open(page, link, javaScriptEnabled = true) {
  await page.goto(link);
  if (!javaScriptEnabled) {
    await heading(page, 'Open your invitation');
    await page.getByLabel('Invitation link').fill(link);
    await press(page, 'Open');
  }
}

for (const javaScriptEnabled of [true, false]) {
  test.describe(javaScriptEnabled ? 'with JavaScript' : 'without JavaScript', () => {
    test.use({ javaScriptEnabled, viewport: PHONE });

    test('someone makes an organization, and someone new joins with a link', async ({ page, outside }) => {
      const [first, second] = [await newAccount(page), somebody()];
      const name = unique();
      await goTo(page, 'Organizations');
      await follow(page, 'Create an organization');
      const there = await organize(page, 'The Bakers');
      await status(page).toContainText('Your organization is ready');
      const link = await invite(page, 'Admin');
      expect(link).toMatch(/\/invitation#[A-Za-z0-9]{43}$/);
      await expect(page.getByRole('button', { name: 'Copy the link' })).toHaveCount(javaScriptEnabled ? 1 : 0);
      await page.goto('/account');
      await signOut(page);

      // The page says what it is before anyone signs in, and the code isn't in the address.
      await open(page, link, javaScriptEnabled);
      await heading(page, 'You’re invited');
      expect(new URL(page.url()).hash).toBe('');
      await expect(page.getByText('The Bakers')).toBeVisible();
      await follow(page, 'Continue to sign in');
      await press(page, 'Continue with GitHub');
      await approve(page, 'GitHub', second);
      await page.getByRole('button', { name: /^Create/ }).click();
      await heading(page, 'You’re invited');
      await expect(page.getByText(second)).toBeVisible();
      await press(page, 'Join');
      await heading(page, 'The Bakers');
      expect(page.url()).toBe(there);

      // An admin reserves a name for all of them.
      await follow(page, 'Reserve a site name');
      await expect(page.getByRole('radio', { name: 'The Bakers' })).toBeChecked();
      await page.getByLabel('Site name', { exact: true }).fill(name);
      await press(page, 'Reserve');
      await heading(page, 'Your name is reserved');
      await page.goto('/account');
      await signOut(page);

      await comeIn(page, 'Google', first);
      await heading(page, OVERVIEW);
      await expect(page.getByText(name).first()).toBeVisible();
      await goTo(page, 'Organizations');
      await follow(page, 'Open The Bakers');
      // It doesn't work twice.
      await expect(page.getByText('Used by Ann Example')).toBeVisible();
      await page.goto('about:blank');
      await open(page, link, javaScriptEnabled);
      await heading(page, 'This link doesn’t work');

      await page.goto(there);
      await page.getByRole('listitem').filter({ hasText: second }).getByRole('link').click();
      await heading(page, 'A member');
      await choose(page, 'Owner');
      await press(page, 'Save the role');
      await heading(page, 'The Bakers');
      await follow(page, 'Leave the organization');
      await press(page, 'Leave');
      await heading(page, 'Organizations');
      await expect(page.getByRole('link', { name: 'Open The Bakers' })).toHaveCount(0);
      expect(outside).toEqual([]);
    });
  });
}

test('the link can be copied, and is not in the history', async ({ page, context, browserName }) => {
  await newAccount(page);
  await organize(page, 'The Bakers');
  // Only Chromium lets a test read what was copied. The others show that the page says how it went.
  if (browserName === 'chromium') await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  const link = await invite(page, 'Member');
  await press(page, 'Copy the link');
  await expect(page.locator('#copied')).toHaveText(/^(The link is copied\.|Your browser didn’t allow that\.)/);
  if (browserName === 'chromium') expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(link);

  await page.goto('/account');
  await open(page, link);
  await heading(page, 'You’re a member already');
  const seen = [];
  page.on('framenavigated', (frame) => seen.push(frame.url()));
  await page.goBack();
  await heading(page, /./);
  expect(seen.join()).not.toContain(link.split('#')[1]);
});

test('an organization that needs two-factor sign-in opens only with it', async ({ page }) => {
  const [owner, member] = [await newAccount(page), somebody()];
  const there = await organize(page, 'The Bakers');
  const link = await invite(page, 'Member');
  await turnOn(page);
  await page.goto(there);
  await follow(page, 'Ask it of every member');
  await press(page, 'Ask it of every member');
  await heading(page, 'The Bakers');
  await page.goto('/account');
  await signOut(page);

  await newAccount(page, member);
  await open(page, link);
  await expect(page.getByText('Its members need two-factor sign-in')).toBeVisible();
  await check(page, 'You’re invited');
  await press(page, 'Join');
  await expect(page.getByText('This organization needs two-factor sign-in')).toBeVisible();
  await check(page, 'The Bakers');
  await expect(page.getByText(owner)).toHaveCount(0);
  await turnOn(page);
  await page.goto(there);
  await expect(page.getByRole('heading', { name: 'Members' })).toBeVisible();
});

test('staff stop an organization from reserving names, and ask an admin to be its owner', async ({ page }) => {
  test.slow();
  const [owner, admin] = [await newAccount(page), somebody()];
  // As long as people make them, without a place to break it.
  const long = `Bakers${'long'.repeat(20)}`;
  const there = await organize(page, long);
  const id = there.split('/').at(-1);
  await send(page, '/account/names', { name: unique(40), account: id });
  const link = await invite(page, 'Admin');
  await page.goto('/account');
  await signOut(page);
  await newAccount(page, admin);
  await open(page, link);
  await press(page, 'Join');
  await heading(page, long);
  await page.goto('/account');
  await signOut(page);

  const staff = await appoint(page);
  const comeInAsStaff = async (proof) => {
    await comeIn(page, 'Google', staff.email);
    await type(page, 'The 6 digits', proof);
    await heading(page, OVERVIEW);
    await page.goto('/staff');
  };
  const find = async (who) => {
    await page.getByLabel(/^Account ID/).fill(who);
    await press(page, 'Find');
  };
  await comeInAsStaff(code(staff.key, 1));
  await find(id);
  await check(page, 'An organization');
  await page.getByLabel(/^Why\./).fill(`These names are for sale.\n${'long'.repeat(60)}`);
  await press(page, 'Stop it');
  await status(page).toBeVisible();
  await check(page, 'An organization');
  await page.goto('/staff');
  await find(owner);
  await expect(page.getByText(long).first()).toBeVisible();
  await page.getByLabel(/^Why\./).fill('False messages.');
  await press(page, 'Block the account');
  await heading(page, 'A blocked account');
  await page.goto('/staff');
  await check(page, 'Componentor staff');
  await find(id);
  await expect(page.getByRole('heading', { name: 'No owner can act' })).toBeVisible();
  await page.getByLabel(LOOKED).check();
  await press(page, 'Ask its members');
  await expect(page.getByText('All its admins are asked')).toBeVisible();
  await check(page, 'An organization');
  await page.goto('/account');
  await signOut(page);

  await comeIn(page, 'Google', admin);
  await check(page, OVERVIEW);
  await page.goto(there);
  await check(page, long);
  await follow(page, 'See why, and how to appeal');
  await check(page, 'No more names for now');
  await page.getByLabel(/^Why should it/).fill('We bake.');
  await press(page, 'Send the appeal');
  await expect(page.getByText('We bake.')).toBeVisible();
  await check(page, 'No more names for now');
  await page.goto(there);
  await follow(page, 'Read what that means, and answer');
  await check(page, 'Be the owner?');
  await press(page, 'Yes, make me the owner');
  await heading(page, long);
  await expect(page.getByText('Your role: Owner')).toBeVisible();
  await page.goto('/account');
  await signOut(page);

  await comeIn(page, 'Google', owner);
  await check(page, 'Your account is blocked');
  await page.goto('/account/delete');
  await check(page, 'Delete your account');
});

for (const javaScriptEnabled of [true, false]) {
  test.describe(javaScriptEnabled ? 'with JavaScript' : 'without JavaScript', () => {
    test.use({ javaScriptEnabled });

    test('nobody wants an organization, and someone keeps it at the end', async ({
      page,
      browser,
      baseURL,
      extraHTTPHeaders,
    }) => {
      test.slow();
      // The looks of a page are the same without scripts.
      const look = javaScriptEnabled ? check : heading;
      const another = async () =>
        (await browser.newContext({ baseURL, extraHTTPHeaders, javaScriptEnabled, viewport: PHONE })).newPage();
      const [owner, name] = [await newAccount(page), `Bakers${'long'.repeat(20)}`];
      const there = await organize(page, name);
      const link = await invite(page, 'Member');
      const theirs = await another();
      await newAccount(theirs);
      await open(theirs, link, javaScriptEnabled);
      await press(theirs, 'Join');
      await heading(theirs, name);

      const ours = await another();
      const staff = await appoint(ours);
      await comeIn(ours, 'Google', staff.email);
      await type(ours, 'The 6 digits', code(staff.key, 1));
      await heading(ours, OVERVIEW);
      const find = async (who) => {
        await ours.goto('/staff');
        await ours.getByLabel(/^Account ID/).fill(who);
        await press(ours, 'Find');
      };
      await find(owner);
      await ours.getByLabel(/^Why\./).fill('False messages.');
      await press(ours, 'Block the account');
      await heading(ours, 'A blocked account');
      await find(there.split('/').at(-1));
      await look(ours, 'An organization');
      await expect(ours.getByRole('button', { name: 'Delete it in 30 days' })).toHaveCount(0);
      await ours.getByLabel(LOOKED).check();
      await press(ours, 'Ask its members');
      await expect(ours.getByText('All its members who aren’t admins are asked')).toBeVisible();
      await look(ours, 'An organization');

      await theirs.goto(there);
      await follow(theirs, 'Read what that means, and answer');
      await look(theirs, 'Be the owner?');
      await press(theirs, 'No, thank you');
      await status(theirs).toContainText('Your role is the same as before');

      await ours.reload();
      await look(ours, 'An organization');
      await ours.getByLabel(LOOKED).check();
      await press(ours, 'Delete it in 30 days');
      await status(ours).toContainText('It will be deleted in 30 days');
      await look(ours, 'An organization');
      await ours.goto('/staff');
      await look(ours, 'Componentor staff');

      // The blocked owner learns when the account can go.
      await page.goto('about:blank');
      await comeIn(page, 'Google', owner);
      await look(page, 'Your account is blocked');
      await expect(page.getByText(`${name} will be deleted on`)).toBeVisible();
      await follow(page, 'Delete my account');
      await look(page, 'Delete your account');
      await expect(page.getByText('unless it gets an owner before that')).toBeVisible();

      // A member sees the day, and keeps the organization.
      await theirs.goto('/account');
      await look(theirs, OVERVIEW);
      await expect(theirs.getByText(`The organization ${name} will be deleted on`)).toBeVisible();
      await goTo(theirs, 'Organizations');
      await look(theirs, 'Organizations');
      await follow(theirs, `Open ${name}`);
      await look(theirs, name);
      await expect(theirs.getByText('This organization will be deleted on')).toBeVisible();
      await follow(theirs, 'Read what that means, and become the owner');
      await look(theirs, 'Be the owner?');
      await expect(theirs.getByRole('button', { name: 'No, thank you' })).toHaveCount(0);
      await press(theirs, 'Yes, make me the owner');
      await heading(theirs, name);
      await expect(theirs.getByText('Your role: Owner')).toBeVisible();
      await expect(theirs.getByText('This organization will be deleted on')).toHaveCount(0);
    });
  });
}

test('the pages of an organization are easy to use everywhere', async ({ page }) => {
  test.slow();
  const [owner, member] = [await newAccount(page), somebody()];
  await page.goto('/account/organizations/new');
  await check(page, 'Create an organization');
  const name = `Bakers${'long'.repeat(20)}`;
  const there = await organize(page, name);
  await check(page, name);
  const link = await invite(page, 'Billing');
  await check(page, 'Your link is ready');
  await page.goto('/account');
  await signOut(page);
  await page.goto('/invitation');
  await check(page, 'Open your invitation');
  await page.goto('/invitation?say=over');
  await check(page, 'This link doesn’t work');
  await page.goto('/invitation?say=closed');
  await check(page, 'You can’t join right now');
  await page.goto('about:blank');
  await open(page, link);
  await check(page, 'You’re invited');
  await newAccount(page, member);
  await page.goto('about:blank');
  await open(page, link);
  await press(page, 'Join');
  await check(page, name);
  await page.goto(`${there}/leave`);
  await check(page, 'Leave the organization');
  await page.goto('/account');
  await signOut(page);

  await comeIn(page, 'Google', owner);
  await page.goto(there);
  await check(page, name);
  await page.getByRole('listitem').filter({ hasText: member }).getByRole('link').click();
  await check(page, 'A member');
  await page.goto('/account/delete');
  await check(page, 'Delete your account');
  await page.goto('/account/names/new');
  await check(page, 'Reserve a site name');
  for (const [path, title] of [
    ['leave', 'Leave the organization'],
    ['delete', 'Delete the organization'],
    ['two-factor', 'Ask for two-factor sign-in'],
  ]) {
    await page.goto(`${there}/${path}`);
    await check(page, title);
  }
  await page.goto(`${there}/delete`);
  await press(page, 'Delete it now');
  await heading(page, 'Organizations');
  await page.goto(there);
  await expect(page.getByText(name)).toHaveCount(0);
});

test('without a provider there are no pages about organizations', async ({ request }) => {
  const port = Number(process.env.BROWSER_TEST_PORT ?? 18400);
  for (const path of ['/account/organizations/new', '/invitation', '/invitation.js']) {
    expect((await request.get(`http://localhost:${port}${path}`)).status(), path).toBe(404);
  }
});
