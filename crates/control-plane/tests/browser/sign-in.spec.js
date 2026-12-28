// Signing in with Google and GitHub, with stand-ins that let anyone say who they are.
import { randomBytes } from 'node:crypto';
import {
  ACCOUNTS,
  anOldAccount,
  approve,
  check,
  goTo,
  heading,
  newAccount,
  OVERVIEW,
  press,
  SECURITY,
  signIn,
  signOut,
  somebody,
} from './accounts.js';
import { accessibilityProblems, expect, test } from './support.js';

const port = Number(process.env.BROWSER_TEST_PORT ?? 18400);

test.use(ACCOUNTS);

/** As long as addresses get, without a place to break. */
const longAddress = () => `${randomBytes(16).toString('hex')}${'a'.repeat(32)}@example.com`;

for (const javaScriptEnabled of [true, false]) {
  test.describe(javaScriptEnabled ? 'with JavaScript' : 'without JavaScript', () => {
    test.use({ javaScriptEnabled });

    test('someone new gets an account, connects a second login and removes the first', async ({ page, outside }) => {
      const email = somebody();
      await signIn(page, 'Google', email);
      await heading(page, 'Are you new here?');
      await press(page, 'Create an account');
      await heading(page, OVERVIEW);
      await goTo(page, SECURITY);
      await expect(page.getByText('This is your only way in')).toBeVisible();
      await expect(page.getByRole('button', { name: /^Disconnect/ })).toHaveCount(0);

      await press(page, 'Connect GitHub');
      await approve(page, 'GitHub', email);
      await heading(page, SECURITY);
      await expect(page.getByText(/^GitHub was connected:/)).toBeVisible();

      await press(page, `Disconnect Google ${email}`);
      await expect(page.getByRole('status')).toContainText('Google can’t be disconnected yet');
      anOldAccount(email);
      await press(page, `Disconnect Google ${email}`);
      await expect(page.getByRole('status')).toContainText('Google is disconnected');

      await press(page, 'Sign out everywhere');
      await heading(page, 'Sign in');
      await signIn(page, 'GitHub', email);
      await heading(page, OVERVIEW);
      expect(outside).toEqual([]);
    });

    test('the same address at another provider opens nothing, until its owner connects it', async ({ page }) => {
      const email = await newAccount(page);
      await signOut(page);
      await signIn(page, 'GitHub', email);
      await heading(page, 'You already have an account');
      await page.goto('/account');
      await heading(page, 'Sign in');

      await page.goto('/sign-in/new-login');
      await press(page, 'Continue with Google');
      await approve(page, 'Google', email);
      await heading(page, 'Connect this login?');
      await press(page, 'Connect GitHub');
      await heading(page, SECURITY);
      await expect(page.getByRole('status')).toContainText('GitHub');
    });
  });
}

test('an account that was opened by mistake makes room for its login', async ({ page }) => {
  const [mine, mistake] = [somebody(), somebody()];
  await signIn(page, 'GitHub', mistake);
  await press(page, 'Create an account');
  await signOut(page);
  await newAccount(page, mine);

  await goTo(page, SECURITY);
  await press(page, 'Connect GitHub');
  await approve(page, 'GitHub', mistake);
  await heading(page, 'Move this login?');
  expect(await accessibilityProblems(page)).toEqual([]);
  await press(page, 'Delete the empty account and connect GitHub');
  await heading(page, SECURITY);
  await expect(page.getByRole('button', { name: /^Disconnect/ })).toHaveCount(2);
});

test('changing your mind at the provider leads back, and nothing has happened', async ({ page }) => {
  await page.goto('/sign-in');
  await press(page, 'Continue with GitHub');
  await press(page, 'Cancel');
  await heading(page, 'Sign in');
  await expect(page.getByRole('status')).toBeVisible();
  await page.reload();
  await expect(page.getByRole('status')).toHaveCount(0);
});

test('after signing out, the back button shows nothing of the account', async ({ page }) => {
  const email = await newAccount(page);
  await signOut(page);
  await heading(page, 'Sign in');
  await page.goBack();
  await heading(page, 'Sign in');
  await expect(page.getByText(email)).toHaveCount(0);
});

test('it works with only a keyboard, and shows where you are', async ({ page, browserName }) => {
  // Safari on a Mac only goes to buttons with the option key, unless its owner has chosen otherwise.
  const next = browserName === 'webkit' && process.platform === 'darwin' ? 'Alt+Tab' : 'Tab';
  const reach = async (name) => {
    const button = page.getByRole('button', { name });
    for (let step = 0; step < 20; step += 1) {
      await page.keyboard.press(next);
      if (await button.evaluate((element) => element === document.activeElement)) break;
    }
    await expect(button).toBeFocused();
    expect(await button.evaluate((element) => parseFloat(getComputedStyle(element).outlineWidth))).toBeGreaterThan(1);
    await page.keyboard.press('Enter');
  };
  await page.goto('/sign-in');
  await reach('Continue with Google');
  await approve(page, 'Google', somebody());
  await heading(page, 'Are you new here?');
  await reach('Create an account');
  await heading(page, OVERVIEW);
  // It's behind their name.
  await reach(/Ann Example$/);
  await expect(page.getByRole('menuitem', { name: 'Your details' })).toBeFocused();
  await page.keyboard.press('End');
  await expect(page.getByRole('menuitem', { name: 'Sign out' })).toBeFocused();
  await page.keyboard.press('Enter');
  await heading(page, 'Sign in');
});

test('the way to an account fits and has no accessibility problems, in light and dark, on a phone and a desk', async ({ page }) => {
  test.slow();
  const email = longAddress();
  await page.goto('/sign-in');
  await check(page, 'Sign in');
  await signIn(page, 'GitHub', email, { verified: false });
  await check(page, 'Verify your email address first');
  await signIn(page, 'Google', email);
  await check(page, 'Are you new here?');
  await press(page, 'Create an account');
  await check(page, OVERVIEW);
  await goTo(page, SECURITY);
  await check(page, SECURITY);
  await press(page, 'Connect GitHub');
  await approve(page, 'GitHub', email);
  await check(page, SECURITY);
});

test('the pages that ask again fit and have no accessibility problems, in light and dark, on a phone and a desk', async ({ page }) => {
  test.slow();
  const email = await newAccount(page, longAddress());
  await goTo(page, SECURITY);
  await press(page, 'Connect GitHub');
  await approve(page, 'GitHub', email);
  await heading(page, SECURITY);
  await page.goto('/account/confirm');
  await check(page, 'Sign in again');
  await press(page, 'Continue with Google');
  await approve(page, 'Google', email);
  await signOut(page);
  await signIn(page, 'Google', somebody());
  await press(page, 'Continue with GitHub');
  await approve(page, 'GitHub', email);
  await check(page, 'Connect this login?');
});

test('the landing page leads to the sign-in page', async ({ page }) => {
  for (const [width, inTheMenu] of [[1440, false], [1024, false], [768, true], [480, true], [390, true], [320, true]]) {
    await page.setViewportSize({ width, height: 800 });
    await page.goto('/');
    expect(await page.evaluate(() => document.documentElement.scrollWidth), `${width}`).toBeLessThanOrEqual(width);
    if (inTheMenu) await page.getByRole('button', { name: 'Menu', exact: true }).click();
    const link = page.locator(inTheMenu ? '#menu' : 'header').getByRole('link', { name: 'Sign in', exact: true });
    await expect(link).toBeVisible();
    if (width === 1440 || width === 390) expect(await accessibilityProblems(page), `${width}`).toEqual([]);
    await link.click();
    await heading(page, 'Sign in');
  }
});

test('without a provider there are no sign-in pages', async ({ request }) => {
  for (const path of ['/sign-in', '/account', '/auth/google/callback', '/auth/github/callback', '/account-pages.css', '/account.js', '/sign-in/second-step']) {
    expect((await request.get(`http://localhost:${port}${path}`)).status(), path).toBe(404);
  }
  expect(await (await request.get(`http://localhost:${port}/`)).text()).not.toContain('href="/sign-in"');
});
