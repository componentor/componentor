// Someone whose browser has no passkeys: a site is set up, signed in to and looked after with a password alone.
import {
  anHourLater, check, expect, heading, invitation, join, notice, press, saveCodes, signOut, test, withoutPasskeys,
} from './support.js';
import { command, linkIn, portOf } from './setting-up.js';

test.skip(Boolean(process.env.BROWSER_TEST_URL), 'it needs a site with known users');

const PASSWORD = 'quiet boats in the fog';
const DESK = { width: 1440, height: 844 };
const field = (page) => page.getByLabel('Password', { exact: true });

async function signIn(page, email, password = PASSWORD) {
  await page.getByLabel('Your email address').fill(email);
  await field(page).fill(password);
  await press(page, 'Sign in with a password');
}

test('without passkeys in the browser, a password is all that is asked for', async ({ page }) => {
  test.slow();
  await withoutPasskeys(page);
  const { link, email } = invitation('administrator');
  await page.goto(link);
  await heading(page, 'You’re invited to Harbour Workshop');
  // Before anything went wrong, and with nothing on the page that can't work.
  await expect(page.getByLabel('Choose a password')).toBeVisible();
  await expect(page.getByRole('button', { name: /passkey/ })).toHaveCount(0);
  await expect(page.getByRole('alert')).toHaveCount(0);
  await check(page, 'invitation-password');
  await page.setViewportSize(DESK);
  await page.getByLabel('Your name').fill('Ivar Example');
  await page.getByLabel('Choose a password').fill(email);
  await press(page, 'Accept the invitation');
  await expect(page.getByRole('alert')).toContainText('too easy to guess');
  await page.getByLabel('Choose a password').fill(PASSWORD);
  await press(page, 'Accept the invitation');
  const codes = await saveCodes(page);
  await signOut(page, 'Ivar Example');

  // On the same page as the passkey, with what was typed still there after a mistake.
  await signIn(page, email, 'some other words');
  await expect(page.getByRole('alert').filter({ hasText: 'don’t match' })).toBeVisible();
  await expect(page.getByLabel('Your email address')).toHaveValue(email);
  await expect(page.getByRole('button', { name: /passkey/ })).toHaveCount(0);
  await expect(page.getByRole('alert')).toHaveCount(1);
  await check(page, 'sign-in-wrong');
  await page.setViewportSize(DESK);
  await signIn(page, email);
  await expect(page.getByText('Welcome, Ivar Example')).toBeVisible();

  // Only the password, so it can't go.
  await page.goto('/dashboard/profile');
  await expect(page.getByRole('button', { name: /^Remove/ })).toHaveCount(0);
  await check(page, 'profile-password');
  await page.setViewportSize(DESK);

  // Is it still you?
  anHourLater(email);
  await page.getByRole('link', { name: 'Change your password' }).click();
  await heading(page, 'Is it still you?');
  await check(page, 'confirm-password');
  await page.setViewportSize(DESK);
  await field(page).fill('some other words');
  await press(page, 'Confirm with your password');
  await notice(page).toContainText('That isn’t your password');
  await field(page).fill(PASSWORD);
  await press(page, 'Confirm with your password');
  await heading(page, 'Change your password');
  await check(page, 'password');
  await page.setViewportSize(DESK);
  await page.getByLabel('Choose a password').fill('123456789012');
  await press(page, 'Save the password');
  await expect(page.getByRole('alert')).toContainText('Many people use that one');
  await page.getByLabel('Choose a password').fill('a harbour without boats');
  await press(page, 'Save the password');
  await notice(page).toContainText('Your password is changed');
  await signOut(page, 'Ivar Example');

  // Forgotten. The link moves up when the script takes away what is about passkeys.
  await expect(page.getByRole('button', { name: /passkey/ })).toHaveCount(0);
  await page.getByRole('link', { name: 'Lost your passkey, or forgotten your password?' }).click();
  await expect(page).toHaveURL(/\/sign-in\/code$/);
  await page.getByLabel('Your email address').fill(email);
  await page.getByLabel('Recovery code').fill(codes[0]);
  await press(page, 'Sign in');
  await heading(page, 'Change your password');
  await notice(page).toContainText('choose a new one now');
  await page.getByLabel('Choose a password').fill(PASSWORD);
  await press(page, 'Save the password');
  await notice(page).toContainText('Your password is changed');
  await signOut(page, 'Ivar Example');
  await signIn(page, email);
  await expect(page.getByText('Welcome, Ivar Example')).toBeVisible();
});

test('a password beside a passkey can be added, used and removed', async ({ page, browserName }) => {
  test.slow();
  const { email } = await join(page, browserName, 'editor', 'Jorunn Example');
  await page.setViewportSize(DESK);
  await page.goto('/dashboard/profile');
  await page.getByRole('link', { name: 'Add a password' }).click();
  await heading(page, 'Add a password');
  await page.getByLabel('Choose a password').fill(PASSWORD);
  // The form goes with the password in a password field, or no password manager keeps it.
  await page.getByRole('checkbox', { name: 'Show the password' }).check();
  await press(page, 'Save the password');
  await notice(page).toContainText('Your password is ready');
  await check(page, 'profile-both');
  await page.setViewportSize(DESK);
  anHourLater(email);
  await page.goto('/dashboard/profile/codes');
  await expect(page.getByRole('button', { name: 'Confirm with a passkey' })).toBeVisible();
  await check(page, 'confirm-both');
  // The same person in a browser without passkeys gets nothing that can't work.
  const other = await page.context().newPage();
  await withoutPasskeys(other);
  await other.goto('/dashboard/profile/codes');
  await expect(other.getByRole('button', { name: 'Confirm with your password' })).toBeVisible();
  await expect(other.getByRole('button', { name: /passkey/ })).toHaveCount(0);
  await other.close();
  await page.setViewportSize(DESK);
  await field(page).fill(PASSWORD);
  await page.keyboard.press('Enter');
  await heading(page, 'Save your recovery codes');
  await page.goto('/dashboard/profile');
  await press(page, 'Remove your password');
  await notice(page).toContainText('Your password is removed');
  await expect(page.getByRole('link', { name: 'Add a password' })).toBeVisible();
});

test.describe('a new site', () => {
  test.use({ baseURL: async ({}, use, testInfo) => use(`http://localhost:${portOf(testInfo, 10)}`) });

  test('is set up with a password', async ({ page }, testInfo) => {
    test.slow();
    await withoutPasskeys(page);
    await page.goto(linkIn(command(portOf(testInfo, 10), 'setup')));
    await press(page, 'English');
    await heading(page, 'Your site');
    await expect(page.getByRole('button', { name: /passkey/ })).toHaveCount(0);
    await check(page, 'setup-site-without-passkeys');
    await page.setViewportSize(DESK);
    await page.getByLabel('Name of the site').fill('Harbour Workshop');
    await page.getByLabel('Your name').fill('Ann Example');
    await page.getByLabel('Your email address').fill('ann@example.com');
    await page.getByLabel('Choose a password').fill(PASSWORD);
    await page.keyboard.press('Enter');
    await notice(page).toContainText('Your site is ready');
    await saveCodes(page);
    await signOut(page, 'Ann Example');
    await signIn(page, 'ann@example.com');
    await expect(page.getByText('Welcome, Ann Example')).toBeVisible();
    await expect(page.getByText('You can’t sign in by yourself yet')).toHaveCount(0);
  });
});
