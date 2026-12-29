// Signing in with Apple, whose stand-in comes back like Apple does: with a form of its own, from another site.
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
  signOut,
  somebody,
  status,
} from './accounts.js';
import { expect, inEveryLook, test } from './support.js';

const port = Number(process.env.BROWSER_TEST_PORT ?? 18400);

test.use(ACCOUNTS);

for (const javaScriptEnabled of [true, false]) {
  test.describe(javaScriptEnabled ? 'with JavaScript' : 'without JavaScript', () => {
    test.use({ javaScriptEnabled });

    /** Say who you are at Apple. Its form sends itself with a script, and has a button without. */
    const toApple = async (page, button, email, options) => {
      await press(page, button);
      await approve(page, 'Apple', email, options);
      if (!javaScriptEnabled) await press(page, 'Go back');
    };

    test('someone new hides their address, comes back, and deletes the account', async ({ page, outside }) => {
      const email = somebody();
      await page.goto('/sign-in');
      await toApple(page, 'Continue with Apple', email, { hide: true });
      await heading(page, 'Are you new here?');
      await expect(page.getByText('@privaterelay.appleid.com')).toBeVisible();
      await press(page, 'Create an account');
      await heading(page, OVERVIEW);
      await signOut(page);

      await page.goto('/sign-in');
      await toApple(page, 'Continue with Apple', email, { hide: true });
      await heading(page, OVERVIEW);
      // Nothing is sent again, and nobody is lost.
      await page.reload();
      await heading(page, OVERVIEW);

      await page.goto('/account/delete');
      await toApple(page, 'Continue with Apple', email, { hide: true });
      await heading(page, OVERVIEW);
      await status(page).toContainText('Apple no longer shares anything with us.');
      expect(outside).toEqual([]);
    });

    test('someone connects Apple, and takes the permission back when they disconnect it', async ({ page }) => {
      const email = await newAccount(page);
      await goTo(page, SECURITY);
      await toApple(page, 'Continue with Apple', email);
      await heading(page, SECURITY);
      await status(page).toContainText('Apple is connected');
      anOldAccount(email);

      await press(page, `Disconnect Apple ${email}`);
      await heading(page, 'Disconnect Apple');
      await press(page, 'Continue with Apple');
      await press(page, 'Cancel');
      if (!javaScriptEnabled) await press(page, 'Go back');
      await heading(page, SECURITY);
      await status(page).toContainText('You cancelled at Apple');

      await press(page, `Disconnect Apple ${email}`);
      await toApple(page, 'Continue with Apple', email);
      await heading(page, SECURITY);
      await status(page).toContainText('Apple is disconnected');
      await status(page).toContainText('Apple no longer shares anything with us.');
    });
  });
}

test('the pages about Apple fit and have no accessibility problems, in light and dark, on a phone and a desk', async ({ page }) => {
  test.slow();
  const email = await newAccount(page);
  await goTo(page, SECURITY);
  await press(page, 'Continue with Apple');
  await approve(page, 'Apple', email);
  await heading(page, SECURITY);
  await check(page, SECURITY);
  await press(page, `Disconnect Apple ${email}`);
  await check(page, 'Disconnect Apple');
  await page.goto('/account/delete');
  await check(page, 'Delete your account');
});

/** What Apple's rules for its button say: all black or all white, no smaller than the others, and room around the words. */
test('the button is as Apple wants it', async ({ page }) => {
  await page.goto('/sign-in');
  await inEveryLook(page, async (where) => {
    const [apple, other] = await Promise.all(['Apple', 'Google'].map((name) =>
      page.getByRole('button', { name: `Continue with ${name}`, exact: true }).evaluate((button) => {
        const range = document.createRange();
        range.selectNodeContents(button);
        const words = range.getBoundingClientRect();
        const { width, height, left, right } = button.getBoundingClientRect();
        const style = getComputedStyle(button);
        const logo = button.querySelector('svg');
        return {
          width, height, room: Math.min(words.left - left, right - words.right) / width, size: parseFloat(style.fontSize) / height,
          colors: [style.color, style.backgroundColor, logo && getComputedStyle(logo).fill],
        };
      })));
    const [black, white] = ['rgb(0, 0, 0)', 'rgb(255, 255, 255)'];
    expect(apple.colors, where).toEqual(where.includes('light') ? [white, black, white] : [black, white, black]);
    expect(apple.width, where).toBeGreaterThanOrEqual(Math.max(140, other.width));
    expect(apple.height, where).toBeGreaterThanOrEqual(Math.max(30, other.height));
    expect(apple.room, where).toBeGreaterThanOrEqual(0.08);
    expect(apple.size, where).toBeCloseTo(0.43, 1);
  });
});

test('without its settings there is nothing about Apple', async ({ request }) => {
  // The site with hosting has Apple's keys, but its texts don't name Apple yet.
  const hosting = `http://localhost:${port + 3}`;
  expect(await (await request.get(`${hosting}/sign-in`)).text()).not.toContain('Apple');
  expect((await request.get(`${hosting}/auth/apple/return`)).status()).toBe(404);
});
