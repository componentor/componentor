// The whole life of a real site: made with one button, opened signed in, written on, stopped, started, deleted, brought
// back. With HOSTING_TEST_PICTURES a folder gets pictures. With HOSTING_TEST_BROWSER it's another browser than Chrome, or a
// phone such as `Pixel 7`, but not Safari: without HTTPS it refuses the site's cookie. `from-there.spec.js` has that one.
import { execFileSync } from 'node:child_process';
import { readdirSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from '@playwright/test';
import { heading, OVERVIEW, press, signIn, somebody, unique } from '../accounts.js';
import { PORT } from './hosting.config.js';

const docker = (...words) => execFileSync('docker', words, { encoding: 'utf8' }).trim();
const says = (page, text) => expect(page.getByRole('status').filter({ hasText: text })).toBeVisible();
/** Each site has a folder of its own, with its ID as the name. */
const FOLDER = join(process.env.HOSTING_FOLDER, 'backups');
const ids = () => readdirSync(FOLDER).filter((name) => /^[0-9a-f-]{36}$/.test(name));
const PHONE = { width: 390, height: 844 };
/** The page as it is on a desk and on a phone, for somebody to look at. */
const picture = async (page, name) => {
  const folder = process.env.HOSTING_TEST_PICTURES;
  if (!folder) return;
  const desk = page.viewportSize();
  await page.screenshot({ path: join(folder, `${name}.png`), fullPage: true });
  await page.setViewportSize(PHONE);
  await page.screenshot({ path: join(folder, `${name}-phone.png`), fullPage: true });
  await page.setViewportSize(desk);
};
const OVERVIEW_PAGE = '/account';
const backupsOf = (id) => readdirSync(join(FOLDER, id, 'backups'));

test('a site is made, written on, stopped, started, deleted and brought back', async ({ page, browser }) => {
  const took = {};
  const timed = async (what, how) => {
    const began = performance.now();
    await how();
    took[what] = Math.round(performance.now() - began);
  };
  try {
    const email = somebody();
    await signIn(page, 'Google', email);
    await press(page, 'Create an account');
    // Leaving before the answer could break it off.
    await heading(page, OVERVIEW);
    await picture(page, '1-new-account');
    await page.goto('/account/names/new');
    await picture(page, '2-choose-a-name');
    const name = unique();
    await page.getByLabel('Site name', { exact: true }).fill(name);
    await press(page, 'Reserve');
    await heading(page, 'Your name is reserved');
    const mine = page.url();
    await expect(page.getByText('It isn’t hosting yet.')).toHaveCount(0);
    await picture(page, '3-name');
    await page.goto(OVERVIEW_PAGE);
    await picture(page, '4-overview-with-a-name');
    await page.getByRole('link', { name: 'Make the site' }).click();
    await page.getByLabel('What is the site called?').fill('Annas bakeri');
    await page.getByLabel('Norsk bokmål').check();
    await timed('make', async () => {
      await press(page, 'Make the site');
      await says(page, 'It’s running');
    });
    const at = await page.getByRole('status').getByRole('link').getAttribute('href');
    await picture(page, '5-runs');

    // Whoever gets there first finds a site that isn't theirs to take.
    const stranger = await (await browser.newContext()).newPage();
    await stranger.goto(`${at}/dashboard`);
    await heading(stranger, 'This site isn’t ready yet');
    await stranger.goto(`${at}/dashboard/sign-in/componentor`);
    await expect(stranger).toHaveURL(new RegExp(`^http://localhost:${PORT}/sign-in`));

    // One press, and its owner is in.
    await page.goto(OVERVIEW_PAGE);
    await picture(page, '6-overview-with-a-site');
    await page.getByRole('link', { name: 'Open the site' }).click();
    await expect(page).toHaveURL(`${at}/dashboard`);
    const [id] = ids();
    await expect(page.getByText('Nettstedet ditt er klart.')).toBeVisible();
    await picture(page, '7-dashboard');
    // The way back, and what the site leaves to us.
    // It's in the menu of a desk and in that of a phone.
    await expect(page.locator('a', { hasText: 'Kontoen og nettstedene dine' }).first()).toHaveAttribute('href', `http://localhost:${PORT}/account`);
    await page.goto(`${at}/dashboard/updates`);
    await expect(page.getByText('oppdaterer nettstedet for deg')).toBeVisible();
    await picture(page, '8-updates');
    await page.goto(`${at}/dashboard/plugins`);
    await expect(page.getByText('utvidelsene som følger med Componentor')).toBeVisible();
    await expect(page.locator('input[type=file]')).toHaveCount(0);
    await picture(page, '9-plugins');
    // Ours run behind all of their walls, also here.
    for (const plugin of ['Skjemaer', 'E-post']) {
      await page.goto(`${at}/dashboard/plugins`);
      await page.getByRole('button', { name: `Installer ${plugin}` }).click();
      await press(page, 'Godkjenn og installer');
      await expect(page.getByText(`${plugin} er installert og på.`)).toBeVisible({ timeout: 60_000 });
    }
    await picture(page, '10-plugins-on');

    await page.goto(`${at}/dashboard`);
    await press(page, 'Nytt innlegg');
    await expect(page.locator('c-editor[data-ready]')).toBeAttached();
    await page.getByRole('textbox', { name: 'Tittel' }).fill('Åpningstider på lørdag');
    await page.getByRole('textbox', { name: 'Innhold' }).click();
    await page.keyboard.type('Ferske brød hver morgen.');
    await expect(page.locator('[data-save]')).toHaveText('Lagret');
    await picture(page, '11-writing');
    await press(page, 'Publiser');
    const slug = 'post/åpningstider-på-lørdag';
    await expect.poll(async () => (await fetch(`${at}/${slug}`)).status).toBe(200);
    const isThere = async () => {
      await stranger.goto(`${at}/${slug}`);
      await expect(stranger.getByText('Ferske brød hver morgen.')).toBeVisible();
    };
    await isThere();
    await picture(stranger, '12-published');

    // All of it as one file, which any Componentor takes.
    await page.goto(`${at}/dashboard/settings/copy`);
    await picture(page, '12b-download');
    const coming = page.waitForEvent('download');
    await press(page, 'Last ned nettstedet');
    const file = await (await coming).path();
    const inside = execFileSync('tar', ['-tf', file], { encoding: 'utf8' }).split('\n');
    expect(inside.some((name) => name.endsWith('.sqlite'))).toBe(true);

    const change = async (what, button, text) => {
      await page.goto(mine);
      if (button === 'Delete the site') await page.getByRole('link', { name: 'Delete it' }).click();
      await timed(what, async () => {
        await press(page, button);
        await says(page, text);
      });
    };
    // One account, one site for now. The page says so before anybody fills in a form.
    await page.goto('/account/names/new');
    await page.getByLabel('Site name', { exact: true }).fill(unique());
    await press(page, 'Reserve');
    await expect(page.getByText('You have a site already:')).toBeVisible();
    await picture(page, '13-has-one-already');
    await change('stop', 'Stop it', 'It’s stopped.');
    await expect(stranger.goto(at)).rejects.toThrow();
    await picture(page, '14-stopped');
    await change('start', 'Start it', 'It’s running');
    await isThere();
    await change('delete', 'Delete the site', 'It’s deleted.');
    await expect(stranger.goto(at)).rejects.toThrow();
    await picture(page, '15-deleted');
    expect(backupsOf(id)).toHaveLength(1);
    expect(docker('volume', 'ls', '--quiet', '--filter', `name=${id}`)).toBe('');
    await change('bring back', 'Bring it back', 'It’s running');
    expect(backupsOf(id)).toEqual([]);
    await isThere();
    // They're still its administrator, by the same way in.
    // No neighbour under the same domain can set a cookie with this name.
    const session = '__Host-componentor_site_session';
    expect((await page.context().cookies(at)).map((cookie) => cookie.name)).toContain(session);
    await page.context().clearCookies({ name: session });
    await page.goto(mine);
    await page.getByRole('link', { name: 'Open the site' }).click();
    await expect(page).toHaveURL(`${at}/dashboard`);
    await expect(page.locator('a', { hasText: 'Kontoen og nettstedene dine' }).first()).toBeAttached();
    console.log('milliseconds, with the page that says so:', JSON.stringify(took));
  } finally {
    // Whatever the test left.
    for (const id of ids()) {
      for (const one of docker('ps', '--all', '--quiet', '--filter', `name=${id}`).split('\n').filter(Boolean)) docker('rm', '--force', one);
      for (const one of docker('volume', 'ls', '--quiet', '--filter', `name=${id}`).split('\n').filter(Boolean)) docker('volume', 'rm', one);
    }
    rmSync(process.env.HOSTING_FOLDER, { recursive: true, force: true });
  }
});
