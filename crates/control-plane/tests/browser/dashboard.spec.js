// The account pages as a dashboard: the menu beside the page and on a phone, and what the first page says.
import {
  ACCOUNTS,
  appoint,
  check,
  code,
  comeIn,
  goTo,
  heading,
  me,
  menu,
  mine,
  newAccount,
  OVERVIEW,
  PHONE,
  SECURITY,
  send,
  type,
  unique,
} from './accounts.js';
import { accessibilityProblems, cutOff, expect, test } from './support.js';

test.use(ACCOUNTS);

const PLACES = [
  ['Overview', '/account', OVERVIEW],
  ['Site names', '/account/names', 'Your site names'],
  ['Organizations', '/account/organizations', 'Organizations'],
  ['Sign-in and security', '/account/security', SECURITY],
  ['Your details', '/account/details', 'Your details'],
];

for (const javaScriptEnabled of [true, false]) {
  for (const [where, viewport] of [['a desk', { width: 1440, height: 900 }], ['a narrow window', { width: 800, height: 900 }], ['a phone', PHONE]]) {
    test.describe(`on ${where}, with JavaScript ${javaScriptEnabled ? 'on' : 'off'}`, () => {
      test.use({ javaScriptEnabled, viewport });

      test('the menu leads to every place, and says which one this is', async ({ page, outside }) => {
        await newAccount(page);
        for (const [place, path, title] of PLACES) {
          await goTo(page, place, title);
          await expect(page).toHaveURL(new RegExp(`${path}$`));
          const links = (await menu(page)).getByRole('listitem').getByRole('link');
          await expect(links).toHaveText(PLACES.map(([name]) => name));
          await expect((await links.all())[PLACES.findIndex(([name]) => name === place)]).toHaveAttribute('aria-current', 'page');
          await page.goto(path);
        }
        // Behind their name: two of the places, and the way out.
        await me(page);
        await mine(page, 'Sign out').click();
        await heading(page, 'Sign in');
        expect(outside).toEqual([]);
      });
    });
  }
}

test('on a phone, the menu keeps the keyboard inside and closes with Escape', async ({ page }) => {
  await page.setViewportSize(PHONE);
  await newAccount(page);
  const opens = page.getByRole('button', { name: 'Open the menu' });
  await opens.focus();
  await page.keyboard.press('Enter');
  const drawer = page.getByRole('dialog', { name: 'Menu' });
  await expect(drawer).toBeVisible();
  expect(await accessibilityProblems(page)).toEqual([]);
  expect(await drawer.evaluate((menu) => menu.contains(document.activeElement))).toBe(true);
  await page.keyboard.press('Escape');
  await expect(drawer).toBeHidden();
  await expect(opens).toBeFocused();
});

test('the trail leads back up, also on a phone', async ({ page }) => {
  await newAccount(page);
  for (const viewport of [{ width: 1440, height: 900 }, PHONE]) {
    await page.setViewportSize(viewport);
    await page.goto('/account/two-factor/app');
    await page.getByRole('navigation', { name: 'Where you are' }).getByRole('link', { name: SECURITY }).click();
    await heading(page, SECURITY);
  }
});

test('the first page of someone new, and of someone with names and organizations', async ({ page }) => {
  test.slow();
  await newAccount(page);
  await expect(page.getByText('Hello, Ann Example')).toBeVisible();
  await check(page, OVERVIEW);
  await page.goto('/account/organizations');
  await check(page, 'Organizations');
  await page.goto('/account');
  await page.getByRole('main').getByRole('link', { name: 'Reserve a site name' }).click();
  await heading(page, 'Reserve a site name');

  // One more than there's room for, as long as names can be.
  const names = Array.from({ length: 6 }, () => unique(40));
  for (const name of names) await send(page, '/account/names', { name });
  await send(page, '/account/organizations', { name: `Bakers${'long'.repeat(20)}` });
  await page.goto('/account');
  await check(page, OVERVIEW);
  const card = page.getByRole('region', { name: 'Site names' });
  await expect(card.getByRole('listitem')).toHaveCount(5);
  await card.getByRole('link', { name: 'See all 6 site names' }).click();
  await heading(page, 'Your site names');
  await expect(page.getByRole('main').getByRole('listitem')).toHaveCount(6);
});

test('nothing is cut off in the narrowest window', async ({ page }) => {
  test.slow();
  await page.setViewportSize({ width: 320, height: 640 });
  await newAccount(page, `${'a'.repeat(50)}.${unique()}@example.com`);
  await send(page, '/account/names', { name: unique(40) });
  const paths = [
    ...PLACES.map(([, path]) => path),
    '/account/names/new',
    '/account/organizations/new',
    '/account/two-factor/app',
    '/account/passkeys/new',
    '/account/delete',
    '/account/data',
    '/account/notices',
    '/terms',
  ];
  for (const path of paths) {
    await page.goto(path);
    expect(await cutOff(page), path).toEqual([]);
    expect(await page.evaluate(() => document.documentElement.scrollWidth), path).toBeLessThanOrEqual(320);
  }
});

test('staff have a group of their own in the menu', async ({ page }) => {
  const { email, key } = await appoint(page);
  await comeIn(page, 'Google', email);
  await type(page, 'The 6 digits', code(key, 1));
  await heading(page, OVERVIEW);
  const group = (await menu(page)).getByRole('list', { name: 'Staff' });
  await expect(group.getByRole('link')).toHaveText(['Cases and people', 'Installations']);
  await goTo(page, 'Installations');
  await goTo(page, 'Cases and people', 'Componentor staff');
});

test('the person at the bottom of the menu leads to their own pages', async ({ page }) => {
  await newAccount(page);
  await me(page);
  await mine(page, 'Your details').click();
  await heading(page, 'Your details');
  await me(page);
  await mine(page, 'Sign out').click();
  await heading(page, 'Sign in');
});
