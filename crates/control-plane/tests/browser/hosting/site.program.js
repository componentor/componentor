// The whole life of a real site: made with one button, opened signed in, written on, stopped, started, deleted, brought
// back and deleted for good.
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
    await page.goto('/account/names/new');
    const name = unique();
    await page.getByLabel('Site name', { exact: true }).fill(name);
    await press(page, 'Reserve');
    await heading(page, 'Your name is reserved');
    const mine = page.url();
    await page.getByLabel('What is the site called?').fill('The Bakery');
    await timed('make', async () => {
      await press(page, 'Make the site');
      await says(page, 'It’s running');
    });
    const at = await page.getByRole('status').getByRole('link').getAttribute('href');

    // Whoever gets there first finds a site that isn't theirs to take.
    const stranger = await (await browser.newContext()).newPage();
    await stranger.goto(`${at}/dashboard`);
    await heading(stranger, 'This site isn’t ready yet');
    await stranger.goto(`${at}/dashboard/sign-in/componentor`);
    await expect(stranger).toHaveURL(new RegExp(`^http://localhost:${PORT}/sign-in`));

    // One press, and its owner is in.
    await page.getByRole('link', { name: 'Open the site' }).click();
    await expect(page).toHaveURL(`${at}/dashboard`);
    const [id] = ids();
    await expect(page.getByText('Your site is ready.')).toBeVisible();
    await expect(page.getByText('Welcome, Ann Example')).toBeVisible();

    await press(page, 'New page');
    await expect(page.locator('c-editor[data-ready]')).toBeAttached();
    await page.getByRole('textbox', { name: 'Title' }).fill('Opening hours');
    await page.getByRole('textbox', { name: 'Content' }).click();
    await page.keyboard.type('Bread every morning.');
    await expect(page.locator('[data-save]')).toHaveText('Saved');
    await press(page, 'Publish');
    const slug = 'opening-hours';
    await expect.poll(async () => (await fetch(`${at}/${slug}`)).status).toBe(200);
    const isThere = async () => {
      await stranger.goto(`${at}/${slug}`);
      await expect(stranger.getByText('Bread every morning.')).toBeVisible();
    };
    await isThere();

    const change = async (what, button, text) => {
      await page.goto(mine);
      if (button === 'Delete the site') await page.getByRole('link', { name: 'Delete it' }).click();
      await timed(what, async () => {
        await press(page, button);
        await says(page, text);
      });
    };
    await change('stop', 'Stop it', 'It’s stopped.');
    await expect(stranger.goto(at)).rejects.toThrow();
    await change('start', 'Start it', 'It’s running');
    await isThere();
    await change('delete', 'Delete the site', 'It’s deleted.');
    await expect(stranger.goto(at)).rejects.toThrow();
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
    await expect(page.getByText('Welcome, Ann Example')).toBeVisible();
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
