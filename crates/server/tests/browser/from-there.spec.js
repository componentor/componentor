// A new site that belongs to an account at componentor.com (record 0011): signing in from there sets it up. The tests play
// componentor.com, on a port of their own. They follow each other, on one site for each browser.
import { createHash, randomBytes, randomUUID } from 'node:crypto';
import { createServer } from 'node:http';
import { check, expect, heading, notice, PHONE, test } from './support.js';
import { PORT, SITE_THERE } from './servers.js';

const indexOf = (testInfo) => testInfo.config.projects.findIndex(({ name }) => name === testInfo.project.name);

test.skip(Boolean(process.env.BROWSER_TEST_URL), 'it needs a new site');
test.describe.configure({ mode: 'serial' });
test.use({
  viewport: PHONE,
  baseURL: async ({}, use, testInfo) => use(`http://localhost:${PORT + 4 + indexOf(testInfo)}`),
});

const account = randomUUID();
/** Who is signed in over there, and whether they proved it a moment ago. */
let person;
let isFresh;
let there;

test.beforeAll(async ({}, testInfo) => {
  const site = `http://localhost:${PORT + 4 + indexOf(testInfo)}`;
  const codes = new Map();
  there = createServer(async (request, response) => {
    const url = new URL(request.url, 'http://there');
    if (url.pathname === `/account/sites/${SITE_THERE}/sign-in`) {
      const code = randomBytes(32).toString('hex').slice(0, 43);
      codes.set(code, url.searchParams.get('challenge'));
      isFresh ||= url.searchParams.has('fresh');
      const back = `${site}/dashboard/sign-in/componentor/back?code=${code}&state=${url.searchParams.get('state')}`;
      return response.writeHead(303, { location: back }).end();
    }
    let body = '';
    for await (const piece of request) body += piece;
    const { code, secret } = JSON.parse(body);
    const isRight = codes.get(code) === createHash('sha256').update(secret).digest('hex');
    codes.delete(code);
    if (!isRight) return response.writeHead(404).end();
    const answer = {
      person, name: 'Ann Example', email: 'ann@example.com', title: 'Harbour Workshop', language: 'nb',
      proved_at: isFresh ? Math.floor(Date.now() / 1000) : null,
    };
    return response.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify(answer));
  });
  await new Promise((ready) => { there.listen(PORT + 7 + indexOf(testInfo), '127.0.0.1', ready); });
});
test.afterAll(() => there.close());
test.beforeEach(() => {
  person = account;
  isFresh = false;
});

const go = (page) => page.getByRole('link', { name: 'Continue with componentor.com' }).click();

test('whoever made the site there sets it up by signing in, and proves it’s them the same way', async ({ page }) => {
  test.slow();
  await page.goto('/dashboard');
  await heading(page, 'This site isn’t ready yet');
  await check(page, 'setup-closed-there');
  await go(page);
  await notice(page).toContainText('Nettstedet ditt er klart.');
  await expect(page).toHaveTitle(/Harbour Workshop/);
  // It's in the menu of a desk and in that of a phone.
  await expect(page.locator('a', { hasText: 'Kontoen og nettstedene dine' }).first()).toHaveAttribute('href', /\/account$/);

  await page.goto('/dashboard/profile/passkeys/new');
  await heading(page, 'Er det fortsatt deg?');
  await check(page, 'confirm-there');
  await page.getByRole('link', { name: 'Bekreft med componentor.com' }).click();
  await heading(page, 'Legg til passnøkkel');
});

test('the same account gets in again, and another one doesn’t', async ({ page }) => {
  await page.goto('/dashboard/users');
  await heading(page, 'Sign in');
  await check(page, 'sign-in-there');
  person = randomUUID();
  await go(page);
  await heading(page, 'Sign in');
  await notice(page).toContainText('That account can’t sign in to this site.');
  await check(page, 'sign-in-stranger');
  person = account;
  await page.goto('/dashboard/users');
  await go(page);
  await heading(page, 'Brukere');
});
