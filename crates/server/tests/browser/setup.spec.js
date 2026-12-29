// The first setup, on a site of its own for each browser. Its tests follow each other, on one site.
import { api, element, go } from './building.js';
import { check, device, expect, heading, notice, press, saveCodes, signOut, test } from './support.js';
import { command, linkIn, portOf } from './setting-up.js';

/** The tabs of the settings don't touch what is under them. */
async function gapUnderTabs(page) {
  const [tabs, below] = await Promise.all([page.locator('.page > .tabs'), page.getByRole('heading', { level: 1 })].map((part) => part.boundingBox()));
  expect(below.y - tabs.y - tabs.height).toBeGreaterThanOrEqual(20);
}

test.skip(Boolean(process.env.BROWSER_TEST_URL), 'it needs a new site');
test.describe.configure({ mode: 'serial' });
test.use({ baseURL: async ({}, use, testInfo) => use(`http://localhost:${portOf(testInfo)}`) });

test('a stranger who gets to a new site first can’t set it up', async ({ page }) => {
  await page.goto('/dashboard');
  await heading(page, 'This site isn’t ready yet');
  await page.goto('/dashboard/setup/site');
  await heading(page, 'This site isn’t ready yet');
  const logo = page.getByRole('img', { name: 'Componentor' });
  await expect(logo).toBeVisible();
  await check(page, 'setup-closed');
  await page.goto(`/dashboard/link#${'0'.repeat(64)}`);
  await notice(page).toContainText('That link doesn’t work any more');
  await expect(logo).toBeVisible();
  await check(page, 'link');
});

test('a password is the other choice, and nothing that was typed is lost', async ({ page, browser, browserName, baseURL }, testInfo) => {
  test.slow();
  const link = linkIn(command(portOf(testInfo), 'setup'));
  await device(page, browserName);
  await page.goto(link);
  await press(page, 'English');
  await heading(page, 'Your site');
  const [name, password] = [page.getByLabel('Your name'), page.getByLabel('Choose a password')];
  await name.fill('Ann Example');
  await expect(password).toBeHidden();
  await press(page, 'Use a password instead');
  await expect(password).toBeFocused();
  await expect(name).toHaveValue('Ann Example');
  await expect(page.getByRole('button', { name: 'Create the site', exact: true })).toBeVisible();
  await password.fill('quiet boats');
  await page.getByRole('checkbox', { name: 'Show the password' }).check();
  await expect(password).toHaveAttribute('type', 'text');
  await check(page, 'setup-site-password');
  await press(page, 'Use a passkey instead');
  await expect(password).toBeHidden();
  await expect(name).toHaveValue('Ann Example');
  await press(page, 'Use a password instead');
  await expect(password).toHaveValue('quiet boats');
  await page.getByLabel('Name of the site').fill('Harbour Workshop');
  await page.getByLabel('Your email address').fill('ann@example.com');
  await page.keyboard.press('Enter');
  // The browser sent the form, with the password and no passkey.
  await expect(page.getByRole('alert')).toHaveText('That’s too short. Use at least 12 characters.');
  await expect(password).toHaveValue('');
  await expect(name).toHaveValue('Ann Example');
  await check(page, 'setup-site-password-error');

  // A device without a lock of its own is asked for a password first, and can still use a phone or a key.
  await page.addInitScript(() => {
    window.PublicKeyCredential = class { static isUserVerifyingPlatformAuthenticatorAvailable = async () => false; };
  });
  await page.goto('/dashboard/setup/site');
  await expect(password).toBeVisible();
  await press(page, 'Use a passkey instead');
  await expect(page.getByRole('button', { name: 'Create the site with a passkey' })).toBeFocused();

  // When the device makes none, the other choice stands out.
  await page.addInitScript(() => {
    window.PublicKeyCredential = class { static isUserVerifyingPlatformAuthenticatorAvailable = async () => true; };
    const create = async () => { throw new DOMException('No', 'NotAllowedError'); };
    Object.defineProperty(navigator, 'credentials', { value: { create }, configurable: true });
  });
  await page.goto('/dashboard/setup/site');
  await page.getByLabel('Name of the site').fill('Harbour Workshop');
  await name.fill('Ann Example');
  await page.getByLabel('Your email address').fill('ann@example.com');
  await press(page, 'Create the site with a passkey');
  await expect(page.getByRole('alert')).toHaveText('Nothing was chosen, or it took too long. Please try again.');
  await check(page, 'setup-site-no-passkey');
  await press(page, 'Use a password instead');
  await expect(page.getByRole('alert')).toBeHidden();
  await expect(name).toHaveValue('Ann Example');

  // Without scripts too.
  const plain = await browser.newContext({ baseURL, javaScriptEnabled: false, storageState: await page.context().storageState() });
  const still = await plain.newPage();
  await still.goto('/dashboard/setup/site');
  await expect(still.getByLabel('Choose a password')).toBeVisible();
  await expect(still.getByRole('button', { name: /passkey/ })).toHaveCount(0);
  await plain.close();
});

test('the first administrator sets the site up with a passkey, and signs in again', async ({ page, browserName }, testInfo) => {
  test.slow();
  const port = portOf(testInfo);
  await device(page, browserName);
  await page.goto(linkIn(command(port, 'setup')));
  await heading(page, 'Welcome');
  // The code is gone from the address, so the history doesn't keep it.
  expect(page.url()).not.toContain('#');
  await check(page, 'setup-language');
  await page.getByRole('button', { name: 'Norsk bokmål' }).click();
  await heading(page, 'Nettstedet ditt');
  await check(page, 'setup-site-nb');
  await page.getByRole('link', { name: 'Velg et annet språk' }).click();
  await page.getByRole('button', { name: 'English' }).click();
  await heading(page, 'Your site');
  await check(page, 'setup-site');
  // What is sent, exactly, is behind the link below it.
  const counted = page.getByRole('switch', { name: 'Share basic usage data' });
  await expect(counted).toBeChecked();
  await expect(counted).toHaveAccessibleDescription('Helps us improve Componentor. Never your content, or anything about your users.');

  // With the keyboard only, from the first field.
  await page.getByLabel('Name of the site').focus();
  await page.keyboard.type('   ');
  await page.keyboard.press('Tab');
  await page.keyboard.type('Ann Example');
  await page.keyboard.press('Tab');
  await page.keyboard.type('ann@example.com');
  await page.keyboard.press('Enter');
  await expect(page.getByRole('alert')).toHaveText('Write a name of at most 100 letters for the site.');
  await page.getByLabel('Name of the site').fill('Harbour Workshop');
  await page.keyboard.press('Enter');

  await heading(page, 'Save your recovery codes');
  await notice(page).toContainText('Your site is ready');
  // From here on, the site has a name of its own.
  await expect(page.getByRole('img', { name: 'Componentor' })).toHaveCount(0);
  await expect(page.getByText('Harbour Workshop')).toBeVisible();
  await check(page, 'codes');
  await saveCodes(page);
  await page.goto('/dashboard');
  await expect(page.getByText('Welcome, Ann Example')).toBeVisible();
  await page.setViewportSize({ width: 1440, height: 844 });
  await signOut(page, 'Ann Example');
  await check(page, 'sign-in');
  await press(page, 'Sign in with a passkey');
  await expect(page.getByText('Welcome, Ann Example')).toBeVisible();
});

test('afterwards the setup is closed for good, and a link from the server signs in', async ({ page }, testInfo) => {
  test.slow();
  const port = portOf(testInfo);
  await page.goto('/dashboard/setup');
  await heading(page, 'Sign in');
  expect(() => command(port, 'setup')).toThrow();
  const link = linkIn(command(port, 'login', 'ann@example.com'));
  await page.goto(link);
  await heading(page, 'Sign in as Ann Example');
  await check(page, 'sign-in-link');
  await press(page, 'Sign in');
  await expect(page.getByText('Welcome, Ann Example')).toBeVisible();
  // It works once.
  await page.goto('/dashboard/link');
  await page.goto(link);
  await notice(page).toContainText('That link doesn’t work any more');
});

// Here, because the other tests share one site and this changes all of it.
test('an administrator decides whether AI tools may publish', async ({ page }, testInfo) => {
  test.slow();
  await page.goto(linkIn(command(portOf(testInfo), 'login', 'ann@example.com')));
  await press(page, 'Sign in');
  await expect(page.getByText('Welcome, Ann Example')).toBeVisible();
  await page.goto('/dashboard');
  await page.getByRole('link', { name: 'Settings' }).filter({ visible: true }).click();
  await heading(page, 'AI connections');
  await gapUnderTabs(page);
  const allow = page.getByRole('switch', { name: 'AI tools may publish' });
  await expect(allow).not.toBeChecked();
  await allow.check();
  const save = page.getByRole('region', { name: 'Publishing by AI tools' }).getByRole('button', { name: 'Save' });
  await save.click();
  await notice(page).toContainText('AI tools can publish now');
  await expect(allow).toBeChecked();
  await check(page, 'connections-publishing');
  await allow.uncheck();
  await save.click();
  await notice(page).toContainText('No AI tool can publish now.');
  await expect(allow).not.toBeChecked();
});

// Here too, for the same reason. Only Chromium has the tools of a page, behind a flag.
test('where AI tools may publish, the page asks the person first', async ({ playwright, browserName }, testInfo) => {
  test.skip(browserName !== 'chromium', 'no other browser has them yet');
  test.slow();
  const browser = await playwright.chromium.launch({ args: ['--enable-features=WebMCP'] });
  const page = await browser.newPage({ baseURL: `http://localhost:${portOf(testInfo)}`, reducedMotion: 'reduce' });
  await page.goto(linkIn(command(portOf(testInfo), 'login', 'ann@example.com')));
  await press(page, 'Sign in');
  await expect(page.getByText('Welcome, Ann Example')).toBeVisible();
  const allow = async (isAllowed) => {
    await page.goto('/dashboard/settings/connections');
    await page.getByRole('switch', { name: 'AI tools may publish' }).setChecked(isAllowed);
    await page.getByRole('region', { name: 'Publishing by AI tools' }).getByRole('button', { name: 'Save' }).click();
    await notice(page).toContainText(isAllowed ? 'AI tools can publish now' : 'No AI tool can publish now.');
  };
  await allow(true);
  const { id, version } = await api(page, 'POST', '/content/page', { title: 'Our bakery', content: { root: [element('section', undefined, [element('paragraph', { text: 'Bread' })])] } });
  await go(page, id);
  await expect.poll(() => page.evaluate(async () => (await document.modelContext.getTools()).map(({ name }) => name))).toContain('publish_content');
  const publish = () => page.evaluate(async (input) => {
    const tool = (await document.modelContext.getTools()).find(({ name }) => name === 'publish_content');
    return JSON.parse(await document.modelContext.executeTool(tool, input));
  }, { id, version });
  const status = async () => (await api(page, 'GET', `/entries/${id}`)).status;
  const dialog = page.getByRole('alertdialog', { name: 'Publish “Our bakery”?' });
  const first = publish();
  await expect(dialog).toContainText('Everyone can see it then.');
  await dialog.getByRole('button', { name: 'No' }).click();
  expect((await first).error.message).toContain('said no');
  expect(await status()).toBe('draft');
  const second = publish();
  await dialog.getByRole('button', { name: 'Publish' }).click();
  expect((await second).failed).toBeUndefined();
  expect(await status()).toBe('publish');
  await allow(false);
  await browser.close();
});

test('an administrator sees the version, and decides whether the site is counted', async ({ page }, testInfo) => {
  test.slow();
  await page.goto(linkIn(command(portOf(testInfo), 'login', 'ann@example.com')));
  await press(page, 'Sign in');
  await expect(page.getByText('Welcome, Ann Example')).toBeVisible();
  await page.goto('/dashboard/settings');
  await page.getByRole('navigation', { name: 'Settings' }).getByRole('link', { name: 'Version' }).click();
  await heading(page, 'Version');
  await gapUnderTabs(page);
  const counted = page.getByRole('switch', { name: 'Share basic usage data' });
  await expect(counted).toBeChecked();
  await check(page, 'version');
  await counted.uncheck();
  await press(page, 'Save');
  await notice(page).toContainText('The site shares nothing now.');
  await expect(counted).not.toBeChecked();
  await counted.check();
  await press(page, 'Save');
  await notice(page).toContainText('The site shares basic usage data now.');
  await page.getByRole('link', { name: 'See what you can copy' }).click();
  await heading(page, 'For a report');
  const report = page.getByRole('textbox', { name: 'Version and events' });
  await expect(report).toHaveValue(/^Componentor \d+\.\d+\.\d+\nDatabase: SQLite\n/i);
  await expect(report).toHaveValue(/person 1 {2}site_set_up/);
  await expect(report).not.toHaveValue(/Ann|example\.com|Harbour/);
  await check(page, 'report');
});
