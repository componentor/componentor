// The first setup, on a site of its own for each browser. Its tests follow each other, on one site.
import { execFileSync } from 'node:child_process';
import { resolve } from 'node:path';
import { check, device, expect, heading, notice, press, saveCodes, signOut, test } from './support.js';
import { CRATE, PORT, serverEnv } from './servers.js';

const portOf = (testInfo) => PORT + 1 + testInfo.config.projects.findIndex(({ name }) => name === testInfo.project.name);

/** The program that the server runs. Not through Cargo, which waits for every other build on the computer. */
const PROGRAM = resolve(CRATE, process.env.CARGO_TARGET_DIR ?? '../../target', 'debug/componentor-server');

/** Run a command on the server, as whoever runs the site would. */
const command = (port, ...words) => execFileSync(
  PROGRAM,
  words,
  { cwd: CRATE, env: { ...process.env, ...serverEnv(port) }, encoding: 'utf8' },
);
const linkIn = (printed) => printed.match(/http\S+\/dashboard\/link#[0-9a-f]{64}/)[0];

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
  // Whoever leaves it on has seen exactly what is sent.
  const counted = page.getByRole('switch', { name: 'Let us count this site' });
  await expect(counted).toBeChecked();
  await expect(counted).toHaveAccessibleDescription(/a random number made only for this, and the version, \d+\.\d+\.\d+\./);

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

test('an administrator sees the version, and decides whether the site is counted', async ({ page }, testInfo) => {
  test.slow();
  await page.goto(linkIn(command(portOf(testInfo), 'login', 'ann@example.com')));
  await press(page, 'Sign in');
  await expect(page.getByText('Welcome, Ann Example')).toBeVisible();
  await page.goto('/dashboard/settings');
  await page.getByRole('navigation', { name: 'Settings' }).getByRole('link', { name: 'Version' }).click();
  await heading(page, 'Version');
  const counted = page.getByRole('switch', { name: 'Let us count this site' });
  await expect(counted).toBeChecked();
  await check(page, 'version');
  await counted.uncheck();
  await press(page, 'Save');
  await notice(page).toContainText('The site sends nothing now.');
  await expect(counted).not.toBeChecked();
  await counted.check();
  await press(page, 'Save');
  await notice(page).toContainText('The site is counted from now on.');
  await page.getByRole('link', { name: 'See what you can copy' }).click();
  await heading(page, 'For a report');
  const report = page.getByRole('textbox', { name: 'Version and events' });
  await expect(report).toHaveValue(/^Componentor \d+\.\d+\.\d+\nDatabase: SQLite\n/i);
  await expect(report).toHaveValue(/person 1 {2}site_set_up/);
  await expect(report).not.toHaveValue(/Ann|example\.com|Harbour/);
  await check(page, 'report');
});
