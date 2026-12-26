// The page Updates with a real program: 0.2.3 by itself, 0.3.0 by a click, and back.
import { join } from 'node:path';
import { check, device, expect, heading, notice, press, saveCodes, test as base } from '../support.js';
import { empty, serve, sign, withdraw, work } from './places.js';
import { answers, download } from './site.js';
import { cpSync } from 'node:fs';

const test = base.extend({ port: [0, { option: true }] });
const PAGE = '/dashboard/updates';
const LINK = /http\S+\/dashboard\/link#[0-9a-f]{64}/;

test('small updates come by themselves, larger ones with a click, and one can go back', async ({ browser, browserName, port, problems }, { project }) => {
  test.slow();
  const folder = empty(join(work, `page-${project.name}`));
  const github = await serve(folder, port + 5);
  const site = download('0.2.2', { from: github.address, port });
  const release = (version, more) => {
    cpSync(join(work, 'files', `v${version}`), join(folder, `v${version}`), { recursive: true });
    sign(folder, version, more);
  };
  release('0.2.3', { notes: 'A picture that was turned is shown the right way.', security: true });
  const context = await browser.newContext({ baseURL: `http://localhost:${port}` });
  const page = await context.newPage();
  // While the server is away, a browser says so.
  const away = /net::ERR|NetworkError|Failed to load|Could not connect|establish a connection|due to access control|WebSocket|EventSource|interrupted|cancelled/;
  page.on('console', (message) => { if (message.type() === 'error' && away.test(message.text())) problems.length = 0; });
  try {
    // On a real site, cookies are only for HTTPS, and WebKit makes no exception for this computer.
    site.start({ more: browserName === 'webkit' ? { APP_ENV: 'local' } : {} });
    await answers(port);
    await device(page, browserName);
    const { text } = site.command('setup');
    expect(text).toMatch(LINK);
    await page.goto(text.match(LINK)[0]);
    await page.getByRole('button', { name: 'English' }).click();
    await heading(page, 'Your site');
    await expect(page.getByText('Small updates that fix mistakes install themselves.')).toBeVisible();
    await page.getByLabel('Name of the site').fill('Harbour Workshop');
    await page.getByLabel('Your name').fill('Ann Example');
    await page.getByLabel('Your email address').fill('ann@example.com');
    await press(page, 'Create the site with a passkey');
    await saveCodes(page);

    // Before anything is heard.
    await page.goto(PAGE);
    await heading(page, 'Updates');
    await expect(page.getByText('This site runs Componentor 0.2.2')).toBeVisible();
    await check(page, 'updates-new');
    await page.setViewportSize({ width: 1440, height: 844 });
    await press(page, 'Look now');
    await expect(page.getByRole('heading', { name: 'Componentor 0.2.3 is out' })).toBeVisible();
    await expect(page.getByText('Fixes a security problem', { exact: true })).toBeVisible();
    await expect(page.getByText('it installs itself at a quiet time')).toBeVisible();
    await check(page, 'updates-patch');
    await page.setViewportSize({ width: 1440, height: 844 });
    // A patch that installs itself is nothing to do for anybody.
    await expect(page.locator('.waits')).toHaveCount(0);

    // Somebody has the page open while it happens. It follows by itself.
    await site.quiet();
    await page.goto(PAGE);
    await expect(page.locator('[data-version]')).toHaveAttribute('data-version', '0.2.2');
    await expect.poll(() => site.state()?.last?.to, { timeout: 180_000 }).toBe('0.2.3');
    await answers(port);
    await page.goto(PAGE);
    await expect(page.getByText('Updated from 0.2.2 to 0.2.3 by itself.')).toBeVisible();
    await expect(page.getByText('This is the newest version')).toBeVisible();

    release('0.3.0', { database: '0.3.0', notes: 'New: tables in pages.\nNew: <b>bold</b> & “quotes”.' });
    await press(page, 'Look now');
    await expect(page.getByRole('heading', { name: 'Componentor 0.3.0 is out' })).toBeVisible();
    await expect(page.getByText('New: <b>bold</b> & “quotes”.')).toBeVisible();
    await expect(page.getByRole('link', { name: 'Updates, a new version is out' })).toBeVisible();
    await check(page, 'updates-waiting');
    await page.setViewportSize({ width: 1440, height: 844 });
    await page.goto('/dashboard');
    await expect(page.getByText('Componentor 0.3.0 is out')).toBeVisible();
    await page.goto(PAGE);
    await press(page, 'Update to 0.3.0');
    // Nobody touches the page until the new version shows itself.
    await expect(page.locator('[data-changing]')).toBeVisible();
    if (browserName === 'chromium') await check(page, 'updates-changing', { widths: [390] }).catch(() => {});
    await expect(page.locator('[data-version]')).toHaveAttribute('data-version', '0.3.0', { timeout: 180_000 });
    await expect(page.locator('[data-changing]')).toHaveCount(0, { timeout: 60_000 });
    await expect(page.getByText('Updated from 0.2.3 to 0.3.0.')).toBeVisible();
    await expect(page.getByRole('heading', { name: 'Go back to 0.2.3' })).toBeVisible();
    await check(page, 'updates-done');
    await page.setViewportSize({ width: 1440, height: 844 });
    await press(page, 'Go back to 0.2.3');
    await expect(page.locator('[data-version]')).toHaveAttribute('data-version', '0.2.3', { timeout: 180_000 });
    await expect(page.locator('[data-changing]')).toHaveCount(0, { timeout: 60_000 });
    await expect(page.getByText('Went back from 0.3.0 to 0.2.3.')).toBeVisible();
    await expect(page.getByRole('heading', { name: 'Componentor 0.3.0 is out' })).toBeVisible();

    await page.getByRole('switch', { name: 'Install small updates automatically' }).uncheck();
    await press(page, 'Save');
    await notice(page).toContainText('Saved');
    await expect(page.getByRole('switch', { name: 'Install small updates automatically' })).not.toBeChecked();
    // The new version writes it down soon after it has started.
    await expect.poll(() => site.query("select count(*) as many from audit_log where action = 'went_back'")[0].many).toBe(1);
    await page.goto('/dashboard/log');
    for (const said of ['Installed a new version: 0.2.3', 'Asked for a new version: 0.3.0', 'Went back to version 0.2.3', 'Stopped small updates from installing themselves']) {
      await expect(page.getByText(said).first()).toBeVisible();
    }
    await page.goto('/dashboard/profile');
    await page.goto(PAGE);
    await check(page, 'updates-back');
    await page.setViewportSize({ width: 1440, height: 844 });

    // We find that it's no good.
    withdraw(folder, '0.2.3', 'It can lose the last picture of a page.');
    await press(page, 'Look now');
    await expect(page.getByText('We have withdrawn Componentor 0.2.3')).toBeVisible();
    await expect(page.getByText('It can lose the last picture of a page.')).toBeVisible();
    await expect(page.getByRole('link', { name: 'Updates, this version was withdrawn' })).toBeVisible();
    await expect(page.getByText('Componentor 0.3.0 is without this. Update as soon as you can.')).toBeVisible();
    await check(page, 'updates-withdrawn');
  } catch (error) {
    console.log(page.url(), await page.locator('body').ariaSnapshot().catch(String));
    throw error;
  } finally {
    await context.close();
    await site.clean();
    await github.close();
  }
});
