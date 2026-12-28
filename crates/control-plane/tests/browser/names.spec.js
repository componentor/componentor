// Someone reserves a name for a future site, releases it and takes it back.
import {
  ACCOUNTS,
  check,
  goTo,
  heading,
  newAccount,
  OVERVIEW,
  PHONE,
  press,
  send,
  signOut,
  status,
  unique,
} from './accounts.js';
import { expect, test } from './support.js';

const port = Number(process.env.BROWSER_TEST_PORT ?? 18400);

test.use(ACCOUNTS);

const follow = (page, name) => page.getByRole('link', { name, exact: true }).click();
const field = (page) => page.getByLabel('Site name', { exact: true });
const answer = (page) => expect(page.locator('#answer'));

const NOT_HOSTING_YET =
  'This reserves a name. It isn’t hosting yet. Your site can’t be opened until hosting is ready. Hosting will be a paid service. You pay nothing now, we don’t ask for a card, and you’re not committing to buy anything.';

for (const javaScriptEnabled of [true, false]) {
  test.describe(javaScriptEnabled ? 'with JavaScript' : 'without JavaScript', () => {
    test.use({ javaScriptEnabled, viewport: PHONE });

    test('someone reserves a name, releases it and takes it back', async ({ page, outside }) => {
      const name = unique();
      await newAccount(page);
      await follow(page, 'Reserve a site name');
      await heading(page, 'Reserve a site name');
      await expect(page.getByText(NOT_HOSTING_YET)).toBeVisible();

      // What can't be a name stays in the field, with a reason and one that can.
      await field(page).fill(`${name} é`);
      await press(page, 'Reserve');
      await answer(page).toContainText('the letters a to z, digits and hyphens');
      await expect(field(page)).toHaveValue(`${name} é`);
      await press(page, `Reserve ${name}-e`);
      await heading(page, 'Your name is reserved');
      await expect(page.getByText(NOT_HOSTING_YET)).toBeVisible();
      await expect(page.getByText('there’s no date for that')).toBeVisible();

      await follow(page, 'Reserve another name');
      await field(page).fill(name);
      await field(page).press('Enter');
      await heading(page, 'Your name is reserved');
      await goTo(page, 'Site names', 'Your site names');
      await expect(page.getByRole('main').getByRole('link', { name })).toHaveCount(4);

      await follow(page, `Release ${name}`);
      await heading(page, 'Release a site name');
      await press(page, 'Release the name');
      await heading(page, 'This name is released');
      await status(page).toHaveText('The name is released.');
      await goTo(page, 'Site names', 'Your site names');
      await press(page, `Take back ${name}`);
      await heading(page, 'Your name is reserved');
      expect(outside).toEqual([]);
    });
  });
}

test('the page says while someone types whether a name is free', async ({ page }) => {
  const [name, other] = [unique(), unique()];
  await newAccount(page);
  await send(page, '/account/names', { name });
  await page.goto('/account');
  await signOut(page);
  await newAccount(page);
  await page.goto('/account/names/new');
  await field(page).pressSequentially(other);
  await answer(page).toHaveText(`${other} is free.`);
  await field(page).fill('');
  await answer(page).toBeEmpty();
  await field(page).fill(name);
  await answer(page).toContainText(`${name} is taken.`);
  await field(page).fill('adm1n');
  await answer(page).toContainText('Nobody can have that name.');
  await field(page).fill('<img src=x onerror=alert(1)>');
  await answer(page).toContainText('the letters a to z');
  await expect(page.locator('#answer img')).toHaveCount(0);
  // An idea is a button like the one that the page itself has.
  await field(page).fill(name);
  await press(page, `Reserve my-${name}`);
  await heading(page, 'Your name is reserved');
});

test('an old answer never replaces a newer one', async ({ page }) => {
  const [slow, fast] = [unique(), unique()];
  await newAccount(page);
  let arrives;
  const held = new Promise((done) => { arrives = done; });
  let asked;
  const isAsked = new Promise((done) => { asked = done; });
  let answered;
  const isAnswered = new Promise((done) => { answered = done; });
  await page.route('**/account/names/check', async (route) => {
    if (!route.request().postData().includes(slow)) return route.continue();
    asked();
    await held;
    // The browser may have given up on it.
    await route.fulfill({ contentType: 'text/html', body: `<p>${slow} is free.</p>` }).catch(() => {});
    answered();
  });
  // A browser that gives up on an answer never shows it. Here it doesn't, so the page itself has to know.
  await page.addInitScript(() => {
    const { fetch } = window;
    window.fetch = (url, { signal, ...rest }) => {
      const reply = fetch(url, rest);
      reply.finally(() => { window.replies = (window.replies ?? 0) + 1; }).catch(() => {});
      return reply;
    };
  });
  await page.goto('/account/names/new');
  await field(page).fill(slow);
  await isAsked;
  await field(page).fill(fast);
  await answer(page).toHaveText(`${fast} is free.`);
  arrives();
  await isAnswered;
  await page.waitForFunction(() => window.replies === 2);
  // The page has read it by the time it has drawn twice.
  await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
  await answer(page).toHaveText(`${fast} is free.`);
});

test('someone can still reserve a name when the check doesn’t answer', async ({ page }) => {
  const name = unique();
  await newAccount(page);
  await page.goto('/account/names/new');
  // Signed out in another window: the sign-in page must not end up inside this one.
  const cookies = await page.context().cookies();
  await page.context().clearCookies();
  await field(page).fill(name);
  await answer(page).toHaveText('We can’t say right now whether it’s free. Press “Reserve” to find out.');
  await page.context().addCookies(cookies);
  await press(page, 'Reserve');
  await heading(page, 'Your name is reserved');
});

test('everything works with a keyboard', async ({ page, browserName }) => {
  const name = unique();
  await newAccount(page);
  await send(page, '/account/names', { name });
  await page.goto('/account/names/new');
  // Safari goes to links only with this key.
  const next = browserName === 'webkit' ? 'Alt+Tab' : 'Tab';
  await field(page).focus();
  await page.keyboard.type(`${name} é`);
  await expect(page.getByRole('button', { name: `Reserve ${name}-e`, exact: true })).toBeVisible();
  await page.keyboard.press(next);
  await expect(page.getByRole('button', { name: 'Reserve', exact: true })).toBeFocused();
  await page.keyboard.press(next);
  await expect(page.getByRole('button', { name: `Reserve ${name}-e`, exact: true })).toBeFocused();
  await page.keyboard.press('Enter');
  await heading(page, 'Your name is reserved');
  const release = page.getByRole('link', { name: 'Release this name' });
  await page.getByRole('link', { name: 'Reserve another name' }).focus();
  await page.keyboard.press(next);
  await expect(release).toBeFocused();
  await page.keyboard.press('Enter');
  await heading(page, 'Release a site name');
  await page.getByRole('button', { name: 'Release the name' }).focus();
  await page.keyboard.press('Enter');
  await heading(page, 'This name is released');
});

test('the pages about names fit and have no accessibility problems, in light and dark, on a phone and a desk', async ({ page }) => {
  test.slow();
  // As long as a name can be, without a place to break it.
  const long = unique(40);
  await newAccount(page);
  await page.goto('/account/names');
  await check(page, 'Your site names');
  await page.goto('/account/names/new');
  await check(page, 'Reserve a site name');
  await field(page).fill(long);
  await press(page, 'Reserve');
  await check(page, 'Your name is reserved');
  await page.goto('/account');
  await check(page, OVERVIEW);
  await goTo(page, 'Site names', 'Your site names');
  await check(page, 'Your site names');
  await follow(page, `Release ${long}`);
  await check(page, 'Release a site name');
  await press(page, 'Release the name');
  await check(page, 'This name is released');
  await page.goto('/account/names');
  await check(page, 'Your site names');
  await page.goto('/account/names/new');
  await field(page).fill(long);
  await answer(page).toContainText('can still take it back');
  await check(page, 'Reserve a site name');
  await field(page).fill(`${long.slice(0, 33)} é`);
  await answer(page).toContainText('These are free:');
  await check(page, 'Reserve a site name');
});

test('without a provider there are no pages about names', async ({ request }) => {
  for (const path of ['/account/names', '/account/names/new', '/names.js']) {
    expect((await request.get(`http://localhost:${port}${path}`)).status(), path).toBe(404);
  }
});
