// The terms, and what people can do with their data: correct it, download it and delete it.
import { readFile } from 'node:fs/promises';
import {
  ACCOUNTS,
  approve,
  check,
  comeIn,
  goTo,
  heading,
  newAccount,
  OVERVIEW,
  press,
  SECURITY,
  signIn,
  signOut,
  somebody,
  status,
} from './accounts.js';
import { expect, test } from './support.js';

const port = Number(process.env.BROWSER_TEST_PORT ?? 18400);

test.use(ACCOUNTS);

const follow = (page, name) => page.getByRole('link', { name, exact: true }).click();

async function connectGitHub(page, email) {
  await page.goto('/account/security');
  await press(page, 'Connect GitHub');
  await approve(page, 'GitHub', email);
  await heading(page, SECURITY);
}

for (const javaScriptEnabled of [true, false]) {
  test.describe(javaScriptEnabled ? 'with JavaScript' : 'without JavaScript', () => {
    test.use({ javaScriptEnabled });

    test('someone corrects their name and address, takes a copy, and leaves', async ({ page, outside }) => {
      const [email, work] = [await newAccount(page), somebody()];
      await connectGitHub(page, work);

      await goTo(page, 'Your details');
      await page.getByLabel('Your name').fill('Anna Example');
      await press(page, 'Save the name');
      await status(page).toHaveText('Your name is changed.');
      await expect(page.getByLabel('Your name')).toHaveValue('Anna Example');
      await expect(page.getByLabel(email)).toBeChecked();
      await page.getByLabel(work).check();
      await press(page, 'Save the address');
      await status(page).toContainText(work);

      await follow(page, 'Download my data');
      await heading(page, 'Download your data');
      const [file] = await Promise.all([page.waitForEvent('download'), press(page, 'Download my data')]);
      expect(file.suggestedFilename()).toBe('componentor-data.json');
      const { person, logins } = JSON.parse(await readFile(await file.path(), 'utf8'));
      expect(person).toMatchObject({ name: 'Anna Example', contact_email: work });
      expect(logins).toHaveLength(2);

      await goTo(page, 'Your details');
      await follow(page, 'Delete my account');
      await heading(page, 'Delete your account');
      await press(page, 'Delete my account in 7 days');
      await heading(page, OVERVIEW);
      await expect(page.getByText('This account will be deleted on')).toBeVisible();

      // They think again, days later and in another browser.
      await signOut(page);
      await comeIn(page, 'GitHub', work);
      await heading(page, OVERVIEW);
      await page.goto('/account/details');
      await press(page, 'Keep my account');
      await heading(page, SECURITY);
      await status(page).toContainText('Your account stays');
      await expect(page.getByText('This account will be deleted on')).toHaveCount(0);
      expect(outside).toEqual([]);
    });
  });
}

test('the terms can be read before an account is made, and the way back still works', async ({ page }) => {
  await signIn(page, 'Google', somebody());
  await heading(page, 'Are you new here?');
  await page.getByRole('main').getByRole('link', { name: 'terms of service' }).click();
  await heading(page, 'Terms of service');
  await page.getByRole('main').getByRole('link', { name: 'privacy policy' }).first().click();
  await heading(page, 'Privacy policy');
  await page.goBack();
  await page.goBack();
  await heading(page, 'Are you new here?');
  await press(page, 'Create an account');
  await heading(page, OVERVIEW);
});

test('the terms and the policy can be read in both languages', async ({ page }) => {
  await page.goto('/terms');
  await page.getByRole('link', { name: 'Norsk versjon' }).click();
  await heading(page, 'Vilkår for bruk');
  await expect(page.locator('html')).toHaveAttribute('lang', 'nb');
  await page.getByRole('main').getByRole('link', { name: 'Personvernerklæringen' }).first().click();
  await heading(page, 'Personvernerklæring');
  await page.getByRole('link', { name: 'English version' }).click();
  await heading(page, 'Privacy policy');
  await expect(page.locator('html')).toHaveAttribute('lang', 'en');
  // This server has the words about counting installations, since the day after those about updates, and then Apple.
  await expect(page.getByText('Valid from 26 December 2026')).toBeVisible();
  await expect(page.getByText('COMPONENTOR_UPDATES=off')).toBeVisible();
  await expect(page.getByRole('heading', { name: 'When an installation of Componentor contacts us' })).toBeVisible();
});

test('the terms and the policy fit and have no accessibility problems, in light and dark, on a phone and a desk', async ({ page }) => {
  test.slow();
  await page.goto('/terms');
  await check(page, 'Terms of service');
  await page.goto('/privacy');
  await check(page, 'Privacy policy');
  await page.goto('/terms/no');
  await check(page, 'Vilkår for bruk');
  await page.goto('/privacy/no');
  await check(page, 'Personvernerklæring');
  await page.getByRole('link', { name: 'Versjonen før denne, fra 25. desember 2026' }).click();
  await expect(page.getByText('Den gjaldt til 26. desember 2026.')).toBeVisible();
  await check(page, 'Personvernerklæring');
  await page.getByRole('link', { name: 'English version' }).click();
  await expect(page.getByText('It applied until 26 December 2026.')).toBeVisible();
  await expect(page.getByText('COMPONENTOR_UPDATES=off')).toBeVisible();
  await expect(page.getByText('Apple')).toHaveCount(0);
  await page.getByRole('link', { name: 'the one that applies now' }).click();
  await expect(page).toHaveURL(/\/privacy$/);
});

test('the pages about data fit and have no accessibility problems, in light and dark, on a phone and a desk', async ({ page }) => {
  test.slow();
  await newAccount(page, `${'a'.repeat(50)}.${somebody()}`);
  await page.goto('/account/details');
  await check(page, 'Your details');
  await connectGitHub(page, somebody());
  await page.goto('/account/details');
  await expect(page.getByRole('radio')).toHaveCount(2);
  await check(page, 'Your details');
  await page.goto('/account/data');
  await check(page, 'Download your data');
  await page.goto('/account/delete');
  await check(page, 'Delete your account');
  await press(page, 'Delete my account in 7 days');
  await check(page, OVERVIEW);
  await page.goto('/account/delete');
  await check(page, 'Delete your account');
});

test('without a provider there are no terms, no policy and no pages about data', async ({ request }) => {
  for (const path of ['/terms', '/privacy', '/terms/no', '/privacy/no', '/account/details', '/account/data', '/account/delete']) {
    expect((await request.get(`http://localhost:${port}${path}`)).status(), path).toBe(404);
  }
});
