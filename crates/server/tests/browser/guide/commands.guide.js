// From nothing to a published page, a backup and an upgrade, with the commands of the guide in the order of its pages.
import { existsSync, readFileSync, statSync } from 'node:fs';
import { request as ask } from 'node:http';
import { join } from 'node:path';
import { expect, test as base } from '@playwright/test';
import { bring } from '../building.js';
import { photo } from '../pictures.js';
import { device, heading, press, saveCodes } from '../support.js';
import { connect } from '../tool.js';
import { computers, downloads, version } from './computers.js';
import { blocksOf, boldIn, OTHERS, PAGES, RARE } from './texts.js';

const test = base.extend({ computer: ['', { option: true }], port: [0, { option: true }] });
const LINK = /http\S+\/dashboard\/link#[0-9a-f]{64}/;
const TITLE = 'Opening hours';
const escape = (text) => text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

test('the guide works, from nothing to an upgraded site', async ({ playwright, computer: name, port }) => {
  const computer = computers[name](port);
  const from = await downloads();
  const withClaude = name === 'mac' && !process.env.GUIDE_WITHOUT_CLAUDE;
  const places = [...computer.places, ...(withClaude ? ['claude'] : [])];
  const facts = (text) => text
    .replaceAll('{version}', version())
    .replaceAll('{downloads}', `${computer.downloads}:${from.port}`)
    .replaceAll('{image}', computer.image);
  const blocks = Object.fromEntries(PAGES.map((page) => [page, blocksOf(`${page}.md`)
    .filter(({ where }) => where.some((one) => places.includes(one)))
    .map(({ text, sees, where }) => ({ text: computer.fit(facts(text)), sees: sees.map((one) => computer.fit(one)), where, times: 0 }))]));

  /** The command on this page that has these words in it. There must be one. */
  const command = (page, words, at = 0) => {
    const found = blocks[page].filter(({ text }) => text.includes(words));
    expect(found.length, `“${words}” on ${page}`).toBeGreaterThan(at);
    found[at].times += 1;
    return found[at];
  };
  /** What the guide says that people see, where … is something that is new each time. Line by line, because Docker can mix
   * up the order of what a program says and what it answers. */
  const expectToSee = async (said, { sees }) => {
    for (const line of sees.join('\n').split('\n').map((one) => one.trim()).filter(Boolean)) {
      const pattern = escape(line).split(/\s+/).join('\\s+').replaceAll('…', '\\S+');
      await expect.poll(() => said.text, { timeout: 120_000 }).toMatch(new RegExp(pattern));
    }
  };
  const run = async (block, open = computer.open) => {
    const said = await open(block.text).done;
    expect(said.code, `${block.text}\n${said.text}`).toBe(0);
    await expectToSee(said, block);
    return said.text;
  };
  /** The number of the answer. A proxy passes on the address that the visitor asked for, and where they come `from`. */
  const answers = (path, host, from) => new Promise((done) => {
    const asked = ask(`${computer.reach}${path}`, { headers: { ...(host && { host }), ...(from && { 'x-forwarded-for': from }) } }, (answer) => {
      answer.resume();
      done(answer.statusCode);
    });
    asked.on('error', () => done(0)).end();
  });
  const isUp = () => expect.poll(() => answers('/up'), { timeout: 120_000 }).toBe(200);
  /** The program in a window of its own, until Ctrl and C. */
  const start = async (block) => {
    const said = computer.open(block.text);
    await expect.poll(() => said.text || said.code, { timeout: 120_000 }).toContain('Press Ctrl+C to stop.');
    await expectToSee(said, { sees: said.text.includes('isn\'t set up yet') ? block.sees : [] });
    return {
      said,
      async stop() {
        said.type('\x03');
        await said.done;
      },
    };
  };
  const linkIn = (text) => text.match(LINK)[0];

  // The address is the one in the guide, also when another port of this computer leads to it.
  const browser = await playwright.chromium.launch({ args: [`--host-resolver-rules=MAP localhost:8000 ${new URL(computer.reach).host}`] });
  const context = await browser.newContext({ baseURL: computer.address, viewport: { width: 1280, height: 900 } });
  const page = await context.newPage();
  /** All that was on the screen, to look for the names of buttons in. */
  let screens = '';
  const look = async () => {
    screens += await page.evaluate(() => [
      document.body.innerText,
      ...[...document.querySelectorAll('[aria-label], [placeholder], [data-placeholder], [data-hint]')].flatMap((one) => [one.ariaLabel, one.getAttribute('placeholder'), one.dataset.placeholder, one.dataset.hint]),
      ...[...document.querySelectorAll('label')].map((one) => one.textContent),
    ].filter(Boolean).join('\n'));
  };
  /** At another address than the site's own, a page says what to do, with the heading that the guide names. */
  const elsewhere = async (origin, title) => {
    expect(readFileSync(new URL('../../../../../docs/guide/install.md', import.meta.url), 'utf8')).toContain(`### It says “${title}”`);
    const stranger = await playwright.chromium.launch({ args: [`--host-resolver-rules=MAP ${new URL(origin).hostname} 127.0.0.1`] });
    const other = await stranger.newPage();
    expect((await other.goto(origin)).status()).toBe(400);
    await heading(other, title);
    const link = await other.getByRole('link').evaluateAll((all) => all.map(({ href }) => href));
    await stranger.close();
    return link;
  };
  const visit = async (path) => {
    const stranger = await browser.newContext({ baseURL: computer.address });
    const visitor = await stranger.newPage();
    await visitor.goto(path);
    const words = await visitor.locator('body').innerText();
    await stranger.close();
    return words;
  };

  const usesDocker = name === 'image';
  let site;
  /** Start it again as the guide says. */
  const again = async () => {
    if (usesDocker) return;
    site = await start(command('install', '/componentor-server'));
  };

  try {
    await test.step('install', async () => {
      if (usesDocker) {
        // A server, which is reached at its own address.
        await run(command('install', 'your-site.example'));
        await isUp();
        expect(linkIn(await run({ ...command('install', ' setup'), sees: [] }))).toMatch(/^https:\/\/your-site\.example\//);
        expect(await answers('/', 'your-site.example', '203.0.113.7')).toBe(200);
        expect(await elsewhere(`http://another.example:${new URL(computer.reach).port}`, 'There is no site at this address')).toEqual([]);
        expect(await run(command('install', 'docker logs'))).toContain('APP_URL is `https://your-site.example`');
        // What came through the port was believed about who the visitor is. Otherwise the log says so.
        expect((await computer.open(command('install', 'docker logs').text).done).text).not.toContain('TRUSTED_PROXIES');
        computer.empty();
        const id = await run(command('install', 'http://localhost:8000'));
        expect(id).toMatch(/^[0-9a-f]{64}$/m);
        await isUp();
        await run(command('install', 'docker stop'));
        await isUp();
        expect(await elsewhere(computer.reach, 'This site has another address')).toEqual([`${computer.address}/`]);
        await page.goto(linkIn(await run(command('install', ' setup'))));
        return;
      }
      await run(command('install', 'curl'));
      await run(command('install', 'SHA256SUMS'));
      const other = await start(command('install', '--port'));
      expect(linkIn(other.said.text)).toContain(computer.fit(':8001/'));
      await other.stop();
      // As new again, because the port is remembered.
      expect((await computer.open('rm -r ~/Componentor').done).code).toBe(0);

      site = await start(command('install', '/componentor-server'));
      const [first] = site.said.text.match(LINK);
      const second = linkIn(await run(command('install', ' setup')));
      expect(second).not.toBe(first);
      if (name === 'mac') expect(await elsewhere(`http://127.0.0.1:${port}`, 'This site has another address')).toEqual([`${computer.address}/`]);
      // The guide says that a newer link ends the older one.
      await page.goto(first);
      await expect(page.getByText('That link doesn’t work any more')).toBeVisible();
      await page.goto('about:blank');
      await page.goto(second);
    });

    await test.step('set up the site', async () => {
      await device(page, 'chromium');
      await look();
      await press(page, 'English');
      await heading(page, 'Your site');
      await page.waitForLoadState();
      await look();
      await page.getByLabel('Name of the site').fill('Harbour Workshop');
      await page.getByLabel('Your name').fill('Ann Example');
      await page.getByLabel('Your email address').fill('ann@example.com');
      await press(page, 'Create the site with a passkey');
      await heading(page, 'Save your recovery codes');
      await look();
      await saveCodes(page);
      await expect(page).toHaveURL('/dashboard');
      await expect(page.getByText('Welcome, Ann Example')).toBeVisible();
      await look();
    });

    let editor;
    await test.step('publish a page', async () => {
      await press(page, 'New page');
      const canvas = page.frameLocator('.build-frame');
      const isStored = () => expect(page.locator('[data-save]')).toHaveText('Saved');
      const isReady = () => expect(page.locator('c-builder[data-ready]')).toBeAttached();
      const add = async (name) => {
        await page.locator('#build-add').getByRole('button', { name, exact: true }).first().click();
      };
      await isReady();
      await look();
      await page.getByRole('textbox', { name: 'Title' }).fill(TITLE);
      await press(page, 'Begin with an empty section');
      await add('Text');
      await expect(canvas.locator('[contenteditable]')).toBeFocused();
      await page.keyboard.type('We are open every day.');
      await page.keyboard.press('Escape');
      await add('Picture');
      await bring(page, photo('harbour.png'));
      await expect(canvas.locator('img')).toBeVisible();
      await page.locator('.build-panel').getByRole('textbox', { name: 'Description' }).fill('The harbour');
      await isStored();
      await look();
      // Where a button leads, which the guide names. The page itself does without one.
      await add('Button');
      await expect(page.locator('.build-panel').getByRole('combobox', { name: 'Goes to' })).toBeVisible();
      await look();
      await page.getByRole('button', { name: 'Undo', exact: true }).click();
      await expect(page.locator('.build-panel').getByRole('combobox', { name: 'Goes to' })).toHaveCount(0);
      await isStored();
      await press(page, 'Publish');
      await expect(page.getByText('It’s published.')).toBeVisible();
      await look();
      editor = page.url();
      // The address that the guide names, from the title that it names.
      expect(await visit('/opening-hours')).toContain('We are open every day.');
      await page.goto('/');
      await expect(page.getByRole('navigation').getByRole('link', { name: TITLE })).toBeVisible();

      await page.goto(editor);
      await isReady();
      await canvas.getByText('We are open every day.').dblclick();
      await page.keyboard.press(process.platform === 'darwin' ? 'Meta+ArrowRight' : 'End');
      await page.keyboard.type(' Welcome!');
      await expect(canvas.getByText('We are open every day. Welcome!')).toBeVisible();
      await isStored();
      expect(await visit('/opening-hours')).not.toContain('Welcome!');
      await press(page, 'Publish changes');
      await expect.poll(() => visit('/opening-hours')).toContain('Welcome!');
      await page.getByRole('button', { name: 'More about the page' }).click();
      await look();
      await page.getByRole('menuitem', { name: 'History' }).click();
      await heading(page, 'History');
      await look();
    });

    await test.step('sign in with a link', async () => {
      await context.clearCookies();
      await page.goto('/dashboard');
      await expect(page.getByText('Lost your passkey, or forgotten your password?')).toBeVisible();
      await look();
      await page.goto(linkIn(await run(command('first-page', ' login'))));
      await press(page, 'Sign in');
      await expect(page.getByText('Welcome, Ann Example')).toBeVisible();
      await page.goto('/dashboard/profile');
      await expect(page.getByText('Add a password').first()).toBeVisible();
      await look();
      await page.goto('/dashboard');
    });

    await test.step('look at the settings', async () => {
      await page.getByRole('link', { name: 'Settings' }).filter({ visible: true }).click();
      await heading(page, 'AI connections');
      await look();
      await page.getByRole('link', { name: 'Version', exact: true }).click();
      await heading(page, 'Version');
      // The setting that the guide names turns off the counting for the whole server.
      expect(readFileSync(new URL('../../../../../docs/guide/install.md', import.meta.url), 'utf8')).toContain('`COMPONENTOR_CONTACT=off`');
      await expect(page.getByText('This is turned off for the whole server')).toBeVisible();
    });

    if (withClaude) {
      await test.step('connect Claude Code', async () => {
        const claude = computer.claude();
        await run(command('ai-tools', 'claude mcp add'), claude.open);
        const login = claude.open(command('ai-tools', 'claude mcp login').text);
        await expect.poll(() => { try { return claude.opened(); } catch { return ''; } }).toContain('/oauth/authorize');
        await page.goto(claude.opened());
        await heading(page, 'Connect an AI tool?');
        for (const [right, isOn] of [['Read content', true], ['Write in drafts', true], ['Move to the trash', false], ['Make content types', false]]) {
          await expect(page.getByRole('switch', { name: right })).toBeChecked({ checked: isOn });
        }
        await look();
        await press(page, 'Connect');
        expect((await login.done).code, login.text).toBe(0);
        await run(command('ai-tools', 'claude mcp list'), claude.plainly);
        await site.stop();
        const without = await claude.plainly('claude mcp list').done;
        expect(without.text).toContain('Failed to connect');
        await again();
        await isUp();
      });
    }

    if (name === 'mac') {
      await test.step('see and undo what a tool did', async () => {
        // Without the cookies of the browser, as a tool is.
        const request = await playwright.request.newContext({ baseURL: computer.address });
        const call = await connect(page, request, computer.address, 'Garden Helper');
        const [, id] = editor.match(/entries\/([^/]+)/);
        const { version: seen, outline } = await call('get_content', { id });
        const { id: block } = outline.find(({ text }) => text?.includes('We are open'));
        const done = await call('edit_content', { id, version: seen, edits: [{ do: 'replace_text', block, text: 'We close at 14 on Saturdays.' }] });
        expect(done.error).toBeUndefined();
        await page.goto(editor);
        await expect(page.getByRole('button', { name: /^Keep\. / }).first()).toBeVisible();
        await look();
        await page.goto('/dashboard/settings/connections');
        await expect(page.getByText('Garden Helper').first()).toBeVisible();
        await look();
        await press(page, 'Disconnect Garden Helper');
        await request.dispose();
      });
      await test.step('every name in the guide is on the screen', () => {
        for (const one of PAGES) {
          for (const words of boldIn(`${one}.md`)) if (![...OTHERS, ...RARE].includes(words)) expect.soft(screens.includes(words), `“${words}” on ${one}`).toBe(true);
        }
      });
    }

    await test.step('back up, change everything, and get it back', async () => {
      const before = await visit('/opening-hours');
      expect(before).toContain('Welcome!');
      await run(command('backup-and-upgrade', ' backup '));
      if (usesDocker) {
        for (const file of ['site.tar', 'site-settings.env']) expect(existsSync(join(computer.folder, file)), file).toBe(true);
        expect(statSync(join(computer.folder, 'site.tar')).mode & 0o077, 'only for its owner').toBe(0);
      } else {
        await run(command('backup-and-upgrade', 'settings.env'));
        expect((await computer.open('grep -q APP_KEY= ~/site-settings.env').done).code).toBe(0);
        const twice = await computer.open(command('backup-and-upgrade', ' backup ').text).done;
        expect(twice.text).toContain('is there already');
        const early = await computer.open(command('backup-and-upgrade', ' restore ').text).done;
        expect(early.text).toContain('The site is running');
      }
      await page.goto(editor);
      await expect(page.locator('c-builder[data-ready]')).toBeAttached();
      await page.getByRole('textbox', { name: 'Title' }).fill('Closed');
      await expect(page.locator('[data-save]')).toHaveText('Saved');
      await press(page, 'Publish changes');
      await expect.poll(() => visit('/opening-hours')).toContain('Closed');

      if (!usesDocker) await site.stop();
      const block = command('backup-and-upgrade', ' restore ');
      if (usesDocker) expect(await run(block)).toContain('The site is restored');
      else {
        const said = computer.open(block.text);
        await expect.poll(() => said.text || said.code, { timeout: 120_000 }).toMatch(/It takes the place of the site that is here now[\s\S]*\?/);
        said.type('y\r');
        expect((await said.done).code, said.text).toBe(0);
        await expectToSee(said, block);
      }
      await again();
      await isUp();
      expect(await visit('/opening-hours')).toBe(before);
      // Everyone is signed out, and signs in as always.
      await page.goto('/dashboard');
      await heading(page, 'Sign in');
      await press(page, 'Sign in with a passkey');
      await expect(page.getByText('Welcome, Ann Example')).toBeVisible();
    });

    await test.step('come back on a new computer', async () => {
      const before = await visit('/opening-hours');
      // Only the program and the two files are left.
      if (usesDocker) computer.empty();
      else {
        await site.stop();
        expect((await computer.open('rm -r ~/Componentor').done).code).toBe(0);
      }
      expect(await run(command('backup-and-upgrade', 'restore:settings'))).toContain('The site is restored');
      if (usesDocker) await run(command('install', 'http://localhost:8000'));
      else await again();
      await isUp();
      expect(await visit('/opening-hours')).toBe(before);
      await page.goto('/dashboard');
      await heading(page, 'Sign in');
      await press(page, 'Sign in with a passkey');
      await expect(page.getByText('Welcome, Ann Example')).toBeVisible();
    });

    await test.step('upgrade', async () => {
      // Nothing here contacts GitHub. updates/ tests the first, with a release server of its own, and the image is here.
      command('update', usesDocker ? 'docker pull' : 'componentor-server update');
      if (usesDocker) await run(command('update', 'docker rm'));
      else {
        await site.stop();
        await run(command('install', 'curl'));
        await again();
      }
      await isUp();
      expect(await visit('/opening-hours')).toContain('Welcome!');
    });

    for (const [one, all] of Object.entries(blocks)) {
      for (const { text, times } of all) expect(times, `never run, on ${one}:\n${text}`).toBeGreaterThan(0);
    }
  } finally {
    await browser.close();
    if (site?.said.code === undefined) await site?.stop();
    computer.clean();
    from.stop();
  }
});
