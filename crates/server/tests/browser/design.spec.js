// The parts of the dashboard, on the page that shows them all and in the two examples.
import AxeBuilder from '@axe-core/playwright';
import { test as base, expect } from '@playwright/test';

const PAGES = [
  '/dev/design', '/dev/design/pages', '/dev/design/edit',
  ...['', '/library', '/uploading', '/empty', '/trash', '/post', '/picture/boots', '/picture/mug'].map((path) => `/dev/design/media${path}`),
];
const PHONE = { width: 390, height: 844 };

/** A test also fails when a page logs an error, such as something the security policy refused. */
const test = base.extend({
  problems: [async ({ context }, use) => {
    const problems = [];
    context.on('console', (message) => message.type() === 'error' && problems.push(message.text()));
    context.on('weberror', (error) => problems.push(String(error.error())));
    await use(problems);
    expect(problems, 'errors in the console').toEqual([]);
  }, { auto: true }],
});

/** Text that ends outside the window. What scrolls or is cut with dots on purpose is left out. */
const cutOff = (page) => page.evaluate(() => {
  const found = [];
  const texts = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  while (texts.nextNode()) {
    const { parentElement } = texts.currentNode;
    if (!parentElement.checkVisibility() || parentElement.closest('.tabs, .hide, .crumbs, .cell-title, .row-more, .card-list, .tile, .used, .who')) continue;
    const range = document.createRange();
    range.selectNodeContents(texts.currentNode);
    const outside = ({ width, left, right }) => width > 1 && (left < -1 || right > innerWidth + 1);
    if ([...range.getClientRects()].some(outside)) found.push(texts.currentNode.data.trim());
  }
  return found;
});

for (const path of PAGES) {
  for (const width of [320, 390, 768, 1280, 1920]) {
    for (const language of ['en', 'nb']) {
      test(`${path} in ${language} fits a window of ${width} pixels`, async ({ page }) => {
        await page.setViewportSize({ width, height: 900 });
        await page.goto(`${path}?language=${language}`);
        await expect(page.locator('html')).toHaveAttribute('lang', language);
        const { wide, room } = await page.evaluate(() => {
          scrollTo({ left: 1000, behavior: 'instant' });
          return { wide: scrollX, room: document.documentElement.scrollWidth - innerWidth };
        });
        expect(wide, 'it scrolls sideways').toBe(0);
        expect(room, 'something sticks out').toBeLessThanOrEqual(0);
        expect(await cutOff(page)).toEqual([]);
      });
    }
  }

  for (const theme of ['light', 'dark']) {
    for (const width of [390, 768, 1280]) {
      test(`${path} in ${theme}, ${width} pixels wide, has no accessibility problems`, async ({ page }) => {
        await page.setViewportSize({ width, height: 900 });
        await page.goto(`${path}?theme=${theme}`);
        // The start of the pictures has no menu to wait for.
        if (path !== '/dev/design/media') await expect(page.locator('c-menu [role="menuitem"]').first()).toBeAttached();
        const { violations } = await new AxeBuilder({ page }).analyze();
        expect(violations.map(({ id, nodes }) => `${id}: ${nodes.map(({ target }) => target).join(', ')}`)).toEqual([]);
      });
    }
  }

  test(`everything to press on ${path} is big enough for a finger`, async ({ page }) => {
    await page.setViewportSize(PHONE);
    await page.goto(path);
    const small = await page.evaluate(() => [...document.querySelectorAll('a, button, input, select, textarea')]
      .filter((element) => element.checkVisibility({ visibilityProperty: true }) && !element.closest('[inert], [data-show]'))
      .map((element) => {
        // A press on a label counts as a press on what it names, and the title of a row fills its cell.
        const { width, height } = (element.closest('label, .cell-title') ?? element).getBoundingClientRect();
        return { width, height, element: element.outerHTML.slice(0, 120) };
      })
      // A link in a line of text is as tall as the line.
      .filter(({ height, width, element }) => (height < 43.5 || width < 24) && !element.includes('class="link"')));
    expect(small).toEqual([]);
  });
}

test('every color of text and every border of a field has enough contrast', async ({ page }) => {
  await page.goto('/dev/design');
  for (const theme of ['light', 'dark']) {
    await page.locator(`[name="theme"][value="${theme}"]`).check();
    const weak = await page.evaluate(() => {
      const probe = document.body.appendChild(document.createElement('i'));
      const canvas = document.createElement('canvas').getContext('2d', { willReadFrequently: true });
      const light = (name) => {
        probe.style.color = `var(--${name})`;
        canvas.fillStyle = getComputedStyle(probe).color;
        canvas.fillRect(0, 0, 1, 1);
        const [r, g, b] = [...canvas.getImageData(0, 0, 1, 1).data].map((value) => value / 255)
          .map((value) => (value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4));
        return 0.2126 * r + 0.7152 * g + 0.0722 * b;
      };
      const surfaces = ['page', 'raised', 'panel'];
      const pairs = [
        [4.5, ['text', 'soft'], [...surfaces, 'block', 'you-tint', 'ai-tint', 'danger-tint']],
        [4.5, ['faint'], [...surfaces, 'you-tint', 'ai-tint']],
        [4.5, ['you-text'], [...surfaces, 'you-tint']],
        [4.5, ['ai-text'], [...surfaces, 'ai-tint']],
        [4.5, ['danger-text'], [...surfaces, 'danger-tint']],
        [4.5, ['solid-text'], ['solid', 'solid-hover']],
        [3, ['field', 'you', 'ai', 'danger'], surfaces],
      ];
      const weak = [];
      for (const [least, fronts, backs] of pairs) for (const front of fronts) for (const back of backs) {
        const [low, high] = [light(front), light(back)].sort((a, b) => a - b);
        const contrast = (high + 0.05) / (low + 0.05);
        if (contrast < least) weak.push(`${front} on ${back}: ${contrast.toFixed(2)}`);
      }
      probe.remove();
      return weak;
    });
    expect(weak, theme).toEqual([]);
  }
});

test('the colors follow the system until you choose', async ({ page }) => {
  const back = () => page.evaluate(() => getComputedStyle(document.body).backgroundColor);
  await page.emulateMedia({ colorScheme: 'dark' });
  await page.goto('/dev/design');
  const dark = await back();
  await page.emulateMedia({ colorScheme: 'light' });
  const light = await back();
  expect(light).not.toBe(dark);
  await page.getByRole('radio', { name: 'Dark' }).check();
  expect(await back()).toBe(dark);
  await expect(page).toHaveURL(/theme=dark/);
  await page.reload();
  expect(await back()).toBe(dark);
  await page.getByRole('radio', { name: 'Norsk' }).check();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Designspråk');
  // The heading can be there before the styles are.
  await expect(page.locator('body')).toHaveCSS('background-color', dark);
});

test('a menu works with the keyboard', async ({ page }) => {
  await page.goto('/dev/design');
  const button = page.getByRole('button', { name: 'Actions' });
  const menu = page.getByRole('menu', { name: 'Actions' });
  const item = (name) => menu.getByRole('menuitem', { name });
  await button.focus();
  await page.keyboard.press('Enter');
  await expect(item('Edit')).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(item('Duplicate')).toBeFocused();
  // Past the one that isn't available.
  await page.keyboard.press('ArrowDown');
  await expect(item('Delete page')).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(item('Edit')).toBeFocused();
  await page.keyboard.press('End');
  await expect(item('Delete page')).toBeFocused();
  await page.keyboard.press('d');
  await expect(item('Duplicate')).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(menu).toBeHidden();
  await expect(button).toBeFocused();
  // It opens under its button, or over it where there's no room below.
  await page.keyboard.press('Enter');
  await expect(item('Edit')).toBeFocused();
  const [from, to] = [await button.boundingBox(), await menu.boundingBox()];
  const [below, above] = [to.y - from.y - from.height, from.y - to.y - to.height];
  expect(Math.min(Math.abs(below), Math.abs(above))).toBeLessThan(12);
  expect(Math.min(Math.abs(to.x - from.x), Math.abs(to.x + to.width - from.x - from.width))).toBeLessThan(12);
  await page.keyboard.press('Enter');
  await expect(menu).toBeHidden();
});

test('a menu on a phone comes up from the bottom, and closes with a press outside', async ({ page }) => {
  await page.setViewportSize(PHONE);
  await page.goto('/dev/design/pages');
  await page.getByRole('button', { name: 'More for Privacy' }).click();
  const menu = page.getByRole('menu', { name: 'More for Privacy' });
  const { x, y, width, height } = await menu.boundingBox();
  expect([x, width, Math.round(y + height)]).toEqual([0, PHONE.width, PHONE.height]);
  await page.mouse.click(200, 60);
  await expect(menu).toBeHidden();
});

test('a dialog keeps the keyboard inside, and gives it back', async ({ page }) => {
  await page.goto('/dev/design');
  const open = page.getByRole('button', { name: 'Dialog with a form' });
  await open.focus();
  await page.keyboard.press('Enter');
  const dialog = page.getByRole('dialog', { name: 'Connect an AI tool' });
  await expect(dialog.getByLabel('Name')).toBeFocused();
  for (let press = 0; press < 8; press += 1) {
    await page.keyboard.press('Tab');
    // The browser's own buttons may come in between, but never the page behind.
    expect(await page.evaluate(() => document.activeElement === document.body || Boolean(document.activeElement.closest('dialog')))).toBe(true);
  }
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
  await expect(open).toBeFocused();
  // What can't be undone starts at the safe answer.
  await page.getByRole('button', { name: 'Dialog that asks' }).click();
  await expect(page.getByRole('alertdialog').getByRole('button', { name: 'Cancel' })).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('alertdialog')).toBeHidden();
});

test('tabs work with the keyboard', async ({ page }) => {
  await page.goto('/dev/design');
  const tabs = page.locator('#demo-tabs');
  const tab = (name) => tabs.getByRole('tab', { name });
  await tab('Page').focus();
  await page.keyboard.press('ArrowRight');
  await expect(tab('History')).toBeFocused();
  await expect(tab('History')).toHaveAttribute('aria-selected', 'true');
  await expect(tabs.getByRole('tabpanel')).toHaveText('Everything that has been done to the page, with a way back.');
  await page.keyboard.press('End');
  await expect(tab('Search engines')).toBeFocused();
  await page.keyboard.press('ArrowRight');
  await expect(tab('Page')).toBeFocused();
  await expect(tabs.getByRole('tabpanel')).toHaveCount(1);
});

test('rows can be selected one by one, as a range and all at once', async ({ page }) => {
  await page.goto('/dev/design/pages');
  const row = (name) => page.getByRole('checkbox', { name: `Select ${name}` });
  const all = page.getByRole('checkbox', { name: 'Select all' });
  const search = page.getByRole('searchbox');
  await expect(search).toBeVisible();
  await row('Visit us').check();
  await expect(page.getByText('1 selected')).toBeVisible();
  await expect(search).toBeHidden();
  await expect(all).toHaveJSProperty('indeterminate', true);
  await row('Welcome to the workshop').click({ modifiers: ['Shift'] });
  await expect(page.getByText('4 selected')).toBeVisible();
  await all.click();
  await expect(page.getByText('8 selected')).toBeVisible();
  await page.getByRole('button', { name: 'Select none' }).click();
  await expect(search).toBeVisible();
  await expect(all).not.toBeChecked();
});

test('a toast with a button waits, and one without leaves', async ({ page }) => {
  await page.clock.install();
  await page.goto('/dev/design');
  const toast = page.getByRole('status').locator('.toast');
  await page.getByRole('button', { name: 'Show one with Undo' }).click();
  await page.clock.runFor(60_000);
  await expect(toast).toContainText('is in the trash');
  await toast.getByRole('button', { name: 'Undo' }).click();
  await expect(toast).toHaveText('“Prices last year” is back');
  await page.mouse.move(0, 0);
  await page.clock.runFor(6_000);
  await expect(toast).toHaveCount(0);
});

test('undoing a change by AI shows in the page and in the history', async ({ page }) => {
  await page.goto('/dev/design/edit');
  const change = page.locator('.edit').first();
  const entry = page.locator('.entry').first();
  await change.getByRole('button', { name: 'Undo' }).click();
  await expect(change).toContainText('Undone by you');
  await entry.getByRole('button', { name: 'Do it again' }).click();
  await expect(change).toContainText('Claude, 5 minutes ago');
  await change.getByRole('button', { name: 'Keep' }).click();
  await expect(page.getByText('1 change by AI')).toBeVisible();
  await expect(page.getByText('Saturday 10:00–14:00')).toBeVisible();
  await expect(entry).toBeVisible();
});

test('the menu of a phone opens from its button and closes again', async ({ page }) => {
  await page.setViewportSize(PHONE);
  await page.goto('/dev/design/pages');
  await expect(page.getByRole('navigation', { name: 'Main menu' })).toHaveCount(0);
  await page.getByRole('button', { name: 'Open the menu' }).click();
  const menu = page.getByRole('dialog', { name: 'Main menu' });
  await expect(menu.getByRole('link', { name: 'Pages' })).toHaveAttribute('aria-current', 'page');
  await page.mouse.click(380, 400);
  await expect(menu).toBeHidden();
  await page.getByRole('button', { name: 'Open the menu' }).click();
  await menu.getByRole('button', { name: 'Close' }).click();
  await expect(menu).toBeHidden();
});

test('the icons in the narrow menu have names, also for the eye', async ({ page }) => {
  await page.setViewportSize({ width: 768, height: 900 });
  await page.goto('/dev/design/pages');
  const link = page.getByRole('link', { name: 'Settings' });
  await expect(link.locator('span')).toHaveCSS('opacity', '0');
  await link.hover();
  await expect(link.locator('span')).toHaveCSS('opacity', '1');
});

test.describe('without scripts', () => {
  test.use({ javaScriptEnabled: false });

  test('menus, dialogs, tabs, colors and languages work', async ({ page }) => {
    await page.goto('/dev/design');
    // Menus and dialogs are the browser's own.
    await page.getByRole('button', { name: 'Actions' }).click();
    await expect(page.locator('#demo-menu')).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(page.locator('#demo-menu')).toBeHidden();
    await page.getByRole('button', { name: 'Dialog with a form' }).click();
    await expect(page.getByRole('dialog')).toBeVisible();
    await page.getByRole('dialog').getByRole('button', { name: 'Cancel' }).click();
    await expect(page.getByRole('dialog')).toBeHidden();
    // Tabs are links to texts that are all there.
    for (const id of ['page-settings', 'history', 'seo']) await expect(page.locator(`#tab-${id}`)).toBeVisible();
    // Selecting a row shows what can be done with it.
    await page.getByRole('checkbox', { name: 'Select Winter opening hours' }).check();
    await expect(page.locator('#table').locator('xpath=ancestor::section').getByRole('button', { name: 'Move to trash' })).toBeVisible();
    await page.getByRole('radio', { name: 'Norsk' }).check();
    await page.getByRole('radio', { name: 'Dark' }).check();
    await page.getByRole('button', { name: 'Use' }).click();
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Designspråk');
  });

  test('the menu of a phone opens', async ({ page }) => {
    await page.setViewportSize(PHONE);
    await page.goto('/dev/design/edit');
    await page.getByRole('button', { name: 'Open the menu' }).click();
    await expect(page.getByRole('dialog').getByRole('link', { name: 'Pages' })).toBeVisible();
  });
});

/** What moves on the page, by name. */
const moving = (page) => page.evaluate(() => document.getAnimations()
  .filter((animation) => animation.playState === 'running' && animation.effect.getComputedTiming().activeDuration > 0)
  .map((animation) => animation.animationName ?? animation.transitionProperty));

test('nothing moves for people who asked for less motion', async ({ page }) => {
  await page.goto('/dev/design');
  await page.getByRole('button', { name: 'Dialog with a form' }).click();
  await expect(page.getByRole('dialog')).toBeVisible();
  expect(await moving(page)).toEqual([]);
});

test.describe('with motion', () => {
  test.use({ contextOptions: { reducedMotion: 'no-preference' } });

  test('what is loading breathes, and a dialog still opens and closes', async ({ page }) => {
    await page.goto('/dev/design');
    expect(await moving(page)).toContain('breathe');
    await page.getByRole('button', { name: 'Dialog with a form' }).click();
    const dialog = page.getByRole('dialog', { name: 'Connect an AI tool' });
    await expect(dialog).toHaveCSS('opacity', '1');
    await page.keyboard.press('Escape');
    await expect(dialog).toBeHidden();
  });
});
