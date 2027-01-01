// Signing in, users, roles, invitations and the profile, on a site that is set up.
import {
  anHourLater, check, device, expect, forgetLostRequests, heading, invitation, join, notice, PHONE, press, saveCodes, signOut, somebody, test,
} from './support.js';

test.skip(Boolean(process.env.BROWSER_TEST_URL), 'it needs a site with known users');

const DESK = { width: 1440, height: 844 };
const table = (page) => page.getByRole('table', { name: 'Users' });

/** Opens the page of the list that has the person with `email`, and gives the row. All tests in a browser share a site, so
 * nobody knows how many pages there are. */
async function listed(page, email) {
  const row = table(page).getByRole('row').filter({ hasText: email });
  const next = page.locator('.list-end [rel=next]');
  await page.goto('/dashboard/users');
  while (!(await row.count()) && (await next.count())) await page.goto(await next.getAttribute('href'));
  return row;
}

test('whoever accepts an invitation is told what went wrong, and nothing that is typed is gone', async ({ page, browserName, problems }) => {
  await device(page, browserName);
  await page.goto(invitation('author').link);
  await page.getByLabel('Your name').fill('Bo Example');
  const accept = page.getByRole('button', { name: 'Accept with a passkey', exact: true });
  const says = async (words) => {
    await accept.click();
    await expect(page.getByRole('alert')).toHaveText(words);
    await expect(accept).toBeEnabled();
    await expect(page.getByLabel('Your name')).toHaveValue('Bo Example');
  };
  const answers = [
    // Nobody answers, the server fails, and what it says isn't what the page expects.
    [(route) => route.abort(), 'That didn’t work. Please try again in a moment.'],
    [(route) => route.fulfill({ status: 500, body: '' }), 'That didn’t work. Please try again in a moment.'],
    [(route) => route.fulfill({ body: '<!DOCTYPE html>' }), 'That didn’t work. Please try again in a moment.'],
    [(route) => route.fulfill({ json: { problem: 'It has been used.' } }), 'It has been used.'],
  ];
  for (const [answer, words] of answers) {
    await page.route('**/dashboard/invitation/passkey', answer, { times: 1 });
    await says(words);
  }
  forgetLostRequests(problems);
  // Their device makes none, once.
  await page.evaluate(() => {
    const real = navigator.credentials;
    const create = real.create.bind(real);
    real.create = async () => {
      real.create = create;
      throw new DOMException('No', 'NotAllowedError');
    };
  });
  await says('Nothing was chosen, or it took too long. Please try again.');
  // The question is answered, but it's about another one by then.
  await page.route('**/dashboard/invitation', async (route) => {
    if (route.request().method() !== 'POST') return route.fallback();
    return route.continue({ postData: 'name=Bo+Example&reply=%7B%7D' });
  }, { times: 1 });
  await accept.click();
  await expect(page.getByRole('alert')).toHaveText('The passkey couldn’t be made. Please try again.');
  await expect(page.getByLabel('Your name')).toHaveValue('Bo Example');
  await page.unrouteAll();
  await accept.click();
  await heading(page, 'Save your recovery codes');
});

test('an invitation makes someone a user, who can sign in with a passkey or a recovery code', async ({ page, browserName }) => {
  test.slow();
  await device(page, browserName);
  const { link, email } = invitation('author');
  await page.goto(link);
  await heading(page, 'You’re invited to Harbour Workshop');
  await expect(page.getByText(email)).toBeVisible();
  await check(page, 'invitation');
  await page.setViewportSize(DESK);
  await page.getByLabel('Your name').fill('Bo Example');
  await press(page, 'Accept with a passkey');
  const codes = await saveCodes(page);
  await page.goto('/dashboard');
  await check(page, 'home');
  await page.setViewportSize(DESK);
  // An author sees no users.
  await expect(page.getByRole('link', { name: 'Users' })).toHaveCount(0);
  await page.goto('/dashboard/users');
  await heading(page, 'You can’t do this');
  await check(page, 'refused');

  await page.goto(link);
  await notice(page).toContainText('That link doesn’t work any more');
  await page.goto('/dashboard/invitation');
  await heading(page, 'This invitation doesn’t work any more');
  await check(page, 'invitation-over');

  await page.setViewportSize(DESK);
  await page.goto('/dashboard');
  await signOut(page, 'Bo Example');
  await page.goto('/dashboard/profile');
  await heading(page, 'Sign in');
  await press(page, 'Sign in with a passkey');
  // Back to the page they asked for.
  await heading(page, 'Your profile');
  await signOut(page, 'Bo Example');

  await page.getByRole('link', { name: 'Lost your passkey, or forgotten your password?' }).click();
  await check(page, 'sign-in-code');
  await page.getByLabel('Your email address').fill(email);
  await page.getByLabel('Recovery code').fill('AAAA-BBBB-CCCC');
  await press(page, 'Sign in');
  await notice(page).toContainText('That didn’t match');
  await page.getByLabel('Your email address').fill(email);
  await page.getByLabel('Recovery code').fill(codes[0].toUpperCase());
  await press(page, 'Sign in');
  await notice(page).toContainText('that code is used up');
});

test('an administrator invites, changes a role and removes someone', async ({ page, browser, browserName, extraHTTPHeaders, baseURL }) => {
  test.slow();
  await join(page, browserName, 'administrator', 'Cato Example');
  const email = somebody();
  await page.goto('/dashboard/users/invite');
  await check(page, 'invite');
  await page.goto('/dashboard/users/00000000-0000-7000-8000-000000000000');
  await heading(page, 'Nothing here');
  await check(page, 'missing');
  await page.goto('/dashboard/users/invite');
  await page.setViewportSize(DESK);
  await page.getByLabel('Their email address').fill(email);
  await page.getByRole('radio', { name: 'Editor' }).check();
  await press(page, 'Make the link');
  const link = await page.getByLabel('The link', { exact: true }).inputValue();
  expect(link).toMatch(/\/dashboard\/link#[0-9a-f]{64}$/);
  await check(page, 'users');
  await page.setViewportSize(DESK);

  const other = await browser.newContext({ baseURL, extraHTTPHeaders });
  const theirs = await other.newPage();
  await device(theirs, browserName);
  await theirs.goto(link);
  await theirs.getByLabel('Your name').fill('Dina Example');
  await press(theirs, 'Accept with a passkey');
  await saveCodes(theirs);

  const row = await listed(page, email);
  await expect(row).toContainText('Editor');
  await row.getByRole('link', { name: 'Dina Example' }).click();
  await heading(page, 'Dina Example');
  await check(page, 'user');
  await page.setViewportSize(DESK);
  await page.getByRole('radio', { name: 'Administrator' }).check();
  await press(page, 'Save');
  await notice(page).toContainText('The role is changed');
  // It counts at their next page.
  await theirs.goto('/dashboard/users/invite');
  await heading(theirs, 'Invite someone');

  // The question starts at the safe answer.
  await listed(page, email);
  await row.getByRole('link', { name: 'Dina Example' }).click();
  const open = page.getByRole('button', { name: 'Remove from the site' });
  await open.focus();
  await page.keyboard.press('Enter');
  const dialog = page.getByRole('alertdialog', { name: 'Remove Dina Example?' });
  await expect(dialog.getByRole('button', { name: 'Cancel' })).toBeFocused();
  await check(page, 'user-remove');
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
  await page.setViewportSize(DESK);
  await open.click();
  await dialog.getByRole('button', { name: 'Remove' }).click();
  await notice(page).toContainText('Dina Example is removed from the site');
  await listed(page, email);
  await expect(row).toHaveCount(0);
  await theirs.goto('/dashboard');
  await heading(theirs, 'Sign in');
  await press(theirs, 'Sign in with a passkey');
  await notice(theirs).toContainText('That passkey doesn’t work here');
  await other.close();
});

test('an invitation can be cancelled', async ({ page, browserName }) => {
  await join(page, browserName, 'administrator', 'Eli Example');
  const { email, link } = invitation('author');
  await page.goto('/dashboard/users');
  await press(page, `Cancel the invitation for ${email}`);
  await notice(page).toContainText('The invitation doesn’t work any more');
  await expect(page.getByText(email)).toHaveCount(0);
  await page.goto(link);
  await notice(page).toContainText('That link doesn’t work any more');
});

test('the profile: colors, language, passkeys and browsers', async ({ page, browserName }) => {
  test.slow();
  const { email, codes } = await join(page, browserName, 'editor', 'Frida Example');
  await page.goto('/dashboard/profile');
  await heading(page, 'Your profile');
  await check(page, 'profile');
  await page.setViewportSize(DESK);
  await page.emulateMedia({ colorScheme: 'light' });

  await page.getByText('Dark', { exact: true }).click();
  await page.getByText('Norsk bokmål', { exact: true }).click();
  const save = page.locator('section', { has: page.locator('#look') }).getByRole('button');
  await save.click();
  await heading(page, 'Profilen din');
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
  await page.getByText('English', { exact: true }).click();
  await page.getByText('Som enheten', { exact: true }).click();
  await save.click();
  await heading(page, 'Your profile');

  // The only passkey can't be removed, so there's no button for it.
  await expect(page.getByRole('button', { name: /^Remove/ })).toHaveCount(0);
  await page.goto('/dashboard/profile/passkeys/new');
  await heading(page, 'Add a passkey');
  await check(page, 'new-passkey');
  anHourLater(email);
  await page.goto('/dashboard/profile/codes');
  await heading(page, 'Is it still you?');
  await page.getByText('Use a recovery code instead').click();
  await check(page, 'confirm');
  await page.getByLabel('Recovery code').fill(codes[1]);
  await press(page, 'Confirm');
  await saveCodes(page);
});

test.describe('on a phone', () => {
  // From the start, as a phone is. Firefox's driver can wait forever when a size is changed while one page takes over from another.
  test.use({ viewport: PHONE });

  test('the pages with a menu work on a phone', async ({ page, browserName }) => {
    await join(page, browserName, 'administrator', 'Geir Example');
    await page.goto('/dashboard');
    await page.getByRole('button', { name: 'Open the menu' }).click();
    const menu = page.getByRole('dialog', { name: 'Main menu' });
    await expect(menu).toBeVisible();
    await check(page, 'menu', { widths: [PHONE.width] });
    await menu.getByRole('link', { name: 'Users' }).click();
    await expect(table(page)).toBeVisible();
    await page.getByRole('button', { name: 'Open the menu' }).click();
    await signOut(page, 'Geir Example');
  });
});

test('someone who guesses links is asked to wait', async ({ page }) => {
  for (let guess = 0; guess <= 20; guess += 1) {
    await page.goto('/dashboard/link');
    await page.getByLabel('Link', { exact: true }).fill('0'.repeat(64));
    await press(page, 'Continue');
    if (guess < 20) await notice(page).toContainText('That link doesn’t work any more');
  }
  await heading(page, 'Too many tries');
  await check(page, 'slow-down');
});

test('without a passkey on the device, the page says so and can be used again', async ({ page }) => {
  await page.addInitScript(() => {
    window.PublicKeyCredential ??= class {};
    const get = async () => { throw new DOMException('No', 'NotAllowedError'); };
    Object.defineProperty(navigator, 'credentials', { value: { get } });
  });
  await page.goto('/dashboard/sign-in');
  await press(page, 'Sign in with a passkey');
  await expect(page.getByRole('alert')).toHaveText('Nothing was chosen, or it took too long. Please try again.');
  await expect(page.getByRole('button', { name: 'Sign in with a passkey' })).toBeEnabled();
});

test.describe('without scripts', () => {
  test.use({ javaScriptEnabled: false });

  test('a link can be pasted, and an invitation is accepted with a password', async ({ page }) => {
    const { link, email } = invitation('author');
    await page.goto(link);
    await heading(page, 'Open your link');
    await page.getByLabel('Link', { exact: true }).fill(`http://localhost${link}`);
    await press(page, 'Continue');
    await heading(page, 'You’re invited to Harbour Workshop');
    // There are no passkeys without scripts, so the page asks for a password at once, and offers nothing that can't work.
    await expect(page.getByRole('button', { name: /passkey/ })).toHaveCount(0);
    await expect(page.getByText('Show the password')).toBeHidden();
    await page.getByLabel('Your name').fill('Hanna Example');
    await page.getByLabel('Choose a password').fill('too short');
    await press(page, 'Accept the invitation');
    await expect(page.getByRole('alert')).toHaveText('That’s too short. Use at least 12 characters.');
    await expect(page.getByLabel('Your name')).toHaveValue('Hanna Example');
    await page.getByLabel('Choose a password').fill('quiet boats in the fog');
    await press(page, 'Accept the invitation');
    await heading(page, 'Save your recovery codes');
    await page.context().clearCookies();
    await page.goto('/dashboard/sign-in');
    await expect(page.locator('noscript p').filter({ visible: true })).toContainText('Passkeys need JavaScript');
    await page.getByLabel('Your email address').fill(email);
    await page.getByLabel('Password', { exact: true }).fill('quiet boats in the fog');
    await press(page, 'Sign in with a password');
    await expect(page.getByText('Welcome, Hanna Example')).toBeVisible();
  });
});
