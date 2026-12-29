// The guide for the first test version. It's closed on the live site, and open on the server with the stand-ins.
// That its commands work is tested in crates/server/tests/browser/guide.
import { ACCOUNTS } from './accounts.js';
import { accessibilityProblems, cutOff, expect, inEveryLook, readThrough, test, TOPICS, WITH_MOTION } from './support.js';

// The download page opens together with it, and the front page then says other things.
const FRONT = '/';
const DOWNLOAD = '/download';
const GUIDE = ['/guide/install', '/guide/first-page', '/guide/menus', '/guide/ai-tools', '/guide/backup-and-upgrade', '/guide/update'];
const PHONE = { width: 390, height: 844 };

test('it is closed on the site as it is today', async ({ page }) => {
  await page.goto(DOWNLOAD);
  await expect(page.getByRole('heading', { level: 1 })).toContainText('Nothing to download');
  await page.goto(FRONT);
  await expect(page.getByRole('heading', { name: 'Not ready yet.' })).toBeVisible();
  await expect(page.getByText('In the test version')).toHaveCount(0);
  for (const path of ['/guide', ...GUIDE]) expect((await page.goto(path)).status(), path).toBe(404);
});

test.describe('when it is open', () => {
  test.use(ACCOUNTS);

  for (const path of [FRONT, DOWNLOAD, ...TOPICS, ...GUIDE]) {
    test(`${path} has no accessibility problems, in light and dark, on a phone and a desk`, async ({ page }, testInfo) => {
      test.slow();
      await page.goto(path);
      // The questions share a name, so only one can be open. Without it, axe reads them all.
      await page.evaluate(() => {
        for (const question of document.querySelectorAll('details')) {
          question.removeAttribute('name');
          question.open = true;
        }
      });
      await inEveryLook(page, async (look) => {
        expect(await accessibilityProblems(page), look).toEqual([]);
        // With SHOTS, a folder, it also saves what each looks like. In Chromium: in WebKit, a picture logs errors.
        const name = `${path.split('/').at(-1) || 'front'}-${look.replace(/\W+/g, '-')}`;
        if (process.env.SHOTS && testInfo.project.name === 'chromium') await page.screenshot({ path: `${process.env.SHOTS}/${name}.png`, fullPage: true });
      }, { height: 900 });
    });

    for (const width of [320, 360, 390, 768, 1024, 1280, 1440]) {
      test(`${path} fits a window of ${width} pixels, with motion`, async ({ browser, baseURL, extraHTTPHeaders }) => {
        // It reads through the whole page at a person's pace, which takes long on a busy machine.
        test.slow();
        const context = await browser.newContext({ baseURL, extraHTTPHeaders, ...WITH_MOTION.contextOptions, viewport: { width, height: 900 } });
        const page = await context.newPage();
        await page.goto(path);
        await page.evaluate(() => {
          for (const question of document.querySelectorAll('details')) {
            question.removeAttribute('name');
            question.open = true;
          }
        });
        await readThrough(page);
        expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBeLessThanOrEqual(0);
        await page.emulateMedia({ reducedMotion: 'reduce' });
        // In the drawing on the front page, this line runs out of its window on the narrowest phones, as it always has.
        const drawn = 'Changed the hours and added a notice';
        expect((await cutOff(page)).filter((text) => path !== FRONT || text !== drawn)).toEqual([]);
        // Nothing of a command is hidden behind its edge.
        const hidden = await page.locator('pre').evaluateAll((all) => all.filter((one) => one.scrollWidth > one.clientWidth + 1).map((one) => one.textContent));
        expect(hidden).toEqual([]);
        await context.close();
      });
    }
  }

  test('every link on the pages leads somewhere', async ({ page, baseURL }) => {
    const links = new Set();
    for (const path of [DOWNLOAD, ...TOPICS, ...GUIDE]) {
      await page.goto(path);
      for (const link of await page.locator('main a').evaluateAll((all) => all.map(({ href }) => href))) links.add(link);
    }
    expect(links.size).toBeGreaterThan(20);
    for (const link of links) {
      const url = new URL(link);
      // Other sites aren't asked: nothing leaves the computer.
      if (url.origin !== baseURL) {
        expect(url.protocol, link).toBe('https:');
        continue;
      }
      // Or the browser only scrolls, and there is no answer.
      await page.goto('about:blank');
      expect((await page.goto(link)).status(), link).toBeLessThan(400);
      if (url.hash) await expect(page.locator(`[id="${url.hash.slice(1)}"]`), link).toBeInViewport();
    }
  });

  test('the way from the front page to the first command', async ({ page }) => {
    await page.goto('/');
    await page.getByRole('main').getByRole('link', { name: 'Download the test version' }).click();
    await expect(page).toHaveURL(DOWNLOAD);
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Download the test version');
    for (const name of ['Tested', 'Not tested yet']) await expect(page.getByRole('heading', { name, exact: true })).toBeVisible();
    // Nothing is drawn inside the words of the heading.
    await expect(page.locator('h1 svg')).toHaveCount(0);
    await page.getByRole('link', { name: 'Install on a Mac' }).click();
    await expect(page).toHaveURL('/guide/install#on-a-mac');
    await expect(page.locator('#on-a-mac')).toBeInViewport();
  });

  test('they can be read in order, from the first to the last', async ({ page }) => {
    await page.goto('/guide');
    for (const path of GUIDE) {
      await expect(page).toHaveURL(path);
      await expect(page.getByRole('navigation', { name: 'Guide' }).locator('[aria-current=page]')).toHaveAttribute('href', path);
      const next = page.getByRole('link', { name: /^Next: / });
      if (path === GUIDE.at(-1)) await expect(next).toHaveCount(0);
      else await next.click();
    }
  });

  /** What the page asked the browser to copy. Only Chromium lets a test read what was really copied. */
  const clipboard = (works) => {
    window.written = [];
    const writeText = async (text) => {
      if (!works) throw new DOMException('No', 'NotAllowedError');
      window.written.push(text);
    };
    Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true });
  };

  test('each button copies its command with the keyboard, and says so', async ({ page }) => {
    await page.addInitScript(clipboard, true);
    for (const path of GUIDE) {
      await page.goto(path);
      const buttons = page.locator('.command button');
      const count = await buttons.count();
      for (let at = 0; at < count; at += 1) {
        const button = buttons.nth(at);
        await button.focus();
        await page.keyboard.press(at % 2 ? 'Space' : 'Enter');
        await expect(button).toHaveText('Copied');
        await expect(page.getByRole('status')).toHaveText('Copied');
        await expect(button).toBeFocused();
        // Only the last one says so.
        await expect(buttons.filter({ hasText: 'Copied' })).toHaveCount(1);
        const lines = await page.locator('.command').nth(at).locator('code > span').allTextContents();
        expect(await page.evaluate(() => window.written.at(-1))).toBe(lines.join('\n'));
      }
    }
  });

  test('what is copied is really there', async ({ page, context, browserName }) => {
    test.skip(browserName !== 'chromium', 'only Chromium lets a test read it');
    await context.grantPermissions(['clipboard-read', 'clipboard-write']);
    await page.goto('/guide/install');
    await page.getByRole('button', { name: 'Copy' }).first().press('Enter');
    await expect(page.getByRole('status')).toHaveText('Copied');
    expect(await page.evaluate(() => navigator.clipboard.readText())).toBe([
      'cd ~',
      'curl -fLO https://downloads.example/files/componentor-0.3.0-mac.tar.gz',
      'tar -xzf componentor-0.3.0-mac.tar.gz',
    ].join('\n'));
  });

  test('a browser that refuses to copy gets the command selected', async ({ page }) => {
    await page.addInitScript(clipboard, false);
    await page.goto('/guide/install');
    await page.getByRole('button', { name: 'Copy' }).nth(1).press('Enter');
    await expect(page.getByRole('status')).toHaveText('Selected. Copy it with the keyboard');
    expect((await page.evaluate(() => String(getSelection()))).trim()).toBe('~/componentor-0.3.0/componentor-server');
  });

  test('the buttons are large enough for a finger on a phone', async ({ page }) => {
    await page.setViewportSize(PHONE);
    await page.goto('/guide/install');
    const small = await page.locator('.command button, .guide-side a').evaluateAll((all) => all
      .filter((one) => one.checkVisibility()).map((one) => one.getBoundingClientRect().height).filter((height) => height < 43.5));
    expect(small).toEqual([]);
  });

  test('without scripts everything is there, and one click selects a whole command', async ({ browser, baseURL, extraHTTPHeaders }) => {
    const context = await browser.newContext({ baseURL, extraHTTPHeaders, javaScriptEnabled: false });
    const page = await context.newPage();
    for (const path of GUIDE) {
      await page.goto(path);
      await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
      for (const button of await page.locator('.command button').all()) await expect(button).toBeHidden();
      for (const command of await page.locator('.command code').all()) await expect(command).toBeVisible();
    }
    await page.goto('/guide/install');
    const command = page.locator('.command code').first();
    await command.click();
    const selected = (await page.evaluate(() => String(getSelection()))).trim().split(/\n+/);
    expect(selected).toEqual(await command.locator('span').allTextContents());
    await context.close();
  });
});
