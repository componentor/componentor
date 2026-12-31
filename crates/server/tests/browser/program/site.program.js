// One site from its first start to its upgrade, in order, with the file that people download.
import { mkdtempSync, rmSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { expect, test as base } from '@playwright/test';
import { photo } from '../pictures.js';
import { on } from '../building.js';
import { device, heading, press, saveCodes } from '../support.js';
import { ways } from './ways.js';

const test = base.extend({ way: ['', { option: true }], port: [0, { option: true }] });
const LINK = /http\S+\/dashboard\/link#[0-9a-f]{64}/;
const text = (page) => page.getByRole('textbox', { name: 'Content' });

/** As an older version left it: without what the newest migration made, and with no word of it. */
function older(file) {
  const database = new DatabaseSync(file);
  const { changes } = database.prepare("delete from migration_steps where name like '%add_may_upload_to_connections'").run();
  expect(changes).toBe(1);
  database.exec('alter table connections drop column may_upload; pragma wal_checkpoint(truncate); pragma journal_mode = delete;');
  database.close();
}

/** The database as a file on this computer, changed, and put back. */
function change(site, how) {
  if (site.data) {
    how(join(site.data, 'app/database.sqlite'));
    return;
  }
  const folder = mkdtempSync(join(tmpdir(), 'componentor-database-'));
  const helper = `${site.volume}-files`;
  const docker = (...words) => execFileSync('docker', words, { encoding: 'utf8' });
  const inside = site.outside.startsWith('/app') ? '/site/app/database.sqlite' : '/site/storage/app/database.sqlite';
  docker('run', '--detach', '--name', helper, '--volume', `${site.volume}:/site`, 'debian:trixie-slim', 'sleep', '600');
  try {
    const owner = docker('exec', helper, 'stat', '-c', '%u:%g', inside).trim();
    docker('cp', `${helper}:${inside}`, join(folder, 'database.sqlite'));
    how(join(folder, 'database.sqlite'));
    docker('exec', helper, 'sh', '-c', `rm -f ${inside} ${inside}-wal ${inside}-shm`);
    docker('cp', join(folder, 'database.sqlite'), `${helper}:${inside}`);
    docker('exec', helper, 'chown', owner, inside);
  } finally {
    docker('rm', '-f', helper);
    rmSync(folder, { recursive: true, force: true });
  }
}

test('from an empty folder to a post with a picture, then backup, restore and upgrade', async ({ browser, way, port }) => {
  const site = ways[way](port);
  const isImage = way.startsWith('image');
  const at = `http://localhost:${port}`;
  const context = await browser.newContext({ baseURL: at });
  const page = await context.newPage();
  const started = async (options) => {
    const said = site.start(options);
    await expect.poll(async () => {
      expect(said.code, said.text).toBeUndefined();
      return fetch(`${at}/up`).then(({ status }) => status, () => 0);
    }, { timeout: 120_000 }).toBe(200);
    // A container's words come through another program, so they can be later than the first answer. This is the last of them.
    await expect.poll(() => said.text).toContain('Server running at');
    return said;
  };
  /** What a stranger gets, with every picture on it. */
  const visit = async (address) => {
    const stranger = await browser.newContext({ baseURL: at });
    const visitor = await stranger.newPage();
    await visitor.goto(address);
    const words = await visitor.locator('body').innerText();
    const widths = await visitor.locator('main img').evaluateAll((all) => Promise.all(all.map(async (one) => {
      one.loading = 'eager';
      await one.decode();
      return one.naturalWidth;
    })));
    await stranger.close();
    return { words, widths };
  };

  try {
    await test.step('it starts with nothing set up, and says how to go on', async () => {
      if (site.data) {
        const early = site.command('login');
        expect(early).toEqual({ ok: false, text: expect.stringContaining('There\'s no site in') });
        expect(site.command('--help')).toEqual({ ok: true, text: expect.stringMatching(/^Componentor \d/) });
      }
      const said = await started();
      await expect.poll(() => said.text).toContain('This site isn\'t set up yet');
      // This goes to a log, so there is no link in it.
      expect(said.text).not.toMatch(LINK);
      expect(said.text).not.toContain('NOTHING ON THIS SITE WILL LAST');
    });

    await test.step('it is set up in a browser', async () => {
      await device(page, 'chromium');
      const { text: said } = site.command('setup');
      expect(said).toMatch(LINK);
      const [link] = said.match(LINK);
      expect(link.startsWith(at), link).toBe(true);
      await page.goto(link);
      await page.getByRole('button', { name: 'English' }).click();
      await heading(page, 'Your site');
      await expect(page.getByText('Nothing on this site will last')).toHaveCount(0);
      // The passkey needs the script. Without it, the page would say so and ask again.
      await page.waitForLoadState();
      await page.getByLabel('Name of the site').fill('Harbour Workshop');
      await page.getByLabel('Your name').fill('Ann Example');
      await page.getByLabel('Your email address').fill('ann@example.com');
      await page.keyboard.press('Enter');
      await saveCodes(page);
    });

    let address;
    await test.step('a post with a picture is published', async () => {
      await page.goto('/dashboard');
      await press(page, 'New post');
      await expect(page.locator('c-editor[data-ready]')).toBeAttached();
      await page.getByRole('textbox', { name: 'Title' }).fill('Opening hours');
      await text(page).click();
      await page.keyboard.type('We are open every day.');
      await page.getByRole('button', { name: 'Picture', exact: true }).click();
      await text(page).getByLabel('Choose a file').setInputFiles(photo('harbour.png'));
      const placed = text(page).locator('figure[data-state="placed"]');
      await expect(placed.locator('img')).toBeVisible();
      await placed.locator('img').click();
      await placed.getByRole('button', { name: 'Description', exact: true }).click();
      await placed.getByRole('textbox', { name: 'Description' }).fill('The harbour');
      await expect(page.locator('[data-save]')).toHaveText('Saved');
      await press(page, 'Publish');
      const entry = page.url().split('/').at(-1);
      const about = await expect.poll(async () => {
        const answer = await page.evaluate(async (id) => (await fetch(`/api/v1/entries/${id}`)).json(), entry);
        address = answer.slug && `/post/${answer.slug}`;
        return answer.status;
      }).toBe('publish').then(() => address);
      expect(about).toBeTruthy();
      const { words, widths } = await visit(address);
      expect(words).toContain('We are open every day.');
      expect(widths).toHaveLength(1);
      expect(widths[0]).toBeGreaterThan(0);
    });

    await test.step('a page is built from what the file has, and is published', async () => {
      const writing = page.url();
      await page.goto('/dashboard/content/page');
      await press(page, 'New page');
      await expect(page.getByRole('heading', { name: 'How should the page begin?' })).toBeVisible();
      const it = on(page, page.url().split('/').at(-2));
      await it.drag(it.tile('Heading'), page.locator('.build-stage'), { y: 0.4 });
      await it.write('Bread that takes its time');
      await it.saved();
      await page.locator('.build-title').click();
      await page.keyboard.type('About us');
      await page.keyboard.press('Enter');
      await it.saved();
      await press(page, 'Publish');
      await expect.poll(async () => (await visit('/about-us')).words).toContain('Bread that takes its time');
      await page.goto(writing);
      await expect(page.locator('c-editor[data-ready]')).toBeAttached();
    });

    await test.step('a plugin that is in the file is installed, and runs', async () => {
      const put = site.command('plugins:install', 'forms', '--yes');
      expect(put.ok, put.text).toBe(true);
      expect(site.command('plugins')).toEqual({ ok: true, text: expect.stringMatching(/^forms \S+: on$/m) });
      const writing = page.url();
      // The command has started it. The server that runs does so too, when it next looks, which is every other second.
      await expect(async () => {
        await page.goto('/dashboard/plugins/forms/pages/answers');
        await expect(page.getByRole('main')).toContainText('Nobody has answered yet.', { timeout: 1000 });
      }).toPass({ timeout: 60_000 });
      await page.goto(writing);
      await expect(page.locator('c-editor[data-ready]')).toBeAttached();
    });

    await test.step('it is backed up while it runs, and comes back after everything was changed', async () => {
      const made = site.command('backup', site.outside);
      expect(made.ok, made.text).toBe(true);
      await text(page).getByText('We are open every day.').click();
      await page.keyboard.type(' Not any more.');
      await expect(page.locator('[data-save]')).toHaveText('Saved');
      await press(page, 'Publish changes');
      await expect.poll(async () => (await visit(address)).words).toContain('Not any more.');
      expect(site.command('restore', site.outside, '--force')).toEqual({ ok: false, text: expect.stringContaining('The site is running') });

      await site.stop();
      const back = site.offline('restore', site.outside, '--force');
      expect(back.ok, back.text).toBe(true);
      await started();
      const { words, widths } = await visit(address);
      expect(words).toContain('We are open every day.');
      expect(words).not.toContain('Not any more.');
      expect(widths[0]).toBeGreaterThan(0);
      // Everybody was signed out.
      await page.goto('/dashboard');
      await heading(page, 'Sign in');
    });

    if (isImage) {
      await test.step('a lost server comes back from the two files that somebody kept', async () => {
        const kept = mkdtempSync(join(tmpdir(), 'componentor-kept-'));
        try {
          const [tar, settings] = [join(kept, 'site.tar'), join(kept, 'site-settings.env')];
          site.fetch(site.outside, tar);
          site.fetch('/app/storage/settings.env', settings);
          await site.stop();
          site.lose();
          const put = site.send(settings, 'restore:settings', '-');
          expect(put.ok, put.text).toBe(true);
          const back = site.send(tar, 'restore', '-');
          expect(back.ok, back.text).toBe(true);
          // With the same key, so people's recovery codes still work.
          expect(back.text).not.toContain('another APP_KEY');
          await started();
          expect((await visit(address)).words).toContain('We are open every day.');

          // And into a volume that has a site.
          await site.stop();
          expect(site.send(tar, 'restore', '-')).toEqual({ ok: false, text: expect.stringContaining('--force') });
          const again = site.send(tar, 'restore', '-', '--force');
          expect(again.ok, again.text).toBe(true);
          await started();
          expect((await visit(address)).widths[0]).toBeGreaterThan(0);
        } finally {
          rmSync(kept, { recursive: true, force: true });
        }
      });
    }

    await test.step('a site from an older version is copied and upgraded by starting it', async () => {
      await site.stop();
      change(site, older);
      const said = await started();
      expect(said.text).toContain('The database as it was is in');
      expect(said.text).toContain('The database is up to date.');
      expect((await visit(address)).words).toContain('We are open every day.');
      await page.goto(site.command('login').text.match(LINK)[0]);
      await press(page, 'Sign in');
      // Leaving before the answer could break it off.
      await expect(page.getByText('Welcome, Ann Example')).toBeVisible();
      await page.goto('/dashboard/settings/version');
      await heading(page, 'Version');
      await site.stop();
      // And once more, with nothing to do.
      const again = await started();
      expect(again.text).not.toContain('The database as it was is in');
    });

    if (isImage) {
      await test.step('without a volume, it says everywhere that nothing will last', async () => {
        const said = await started({ lasting: false });
        await expect.poll(() => said.text).toContain('NOTHING ON THIS SITE WILL LAST');
        await page.goto(site.command('setup').text.match(LINK)[0]);
        await page.getByRole('button', { name: 'English' }).click();
        await expect(page.getByText('Nothing on this site will last')).toBeVisible();
      });
    }
  } finally {
    await context.close();
    await site.stop();
    site.clean();
  }
});
