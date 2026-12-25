// What must hold on every page: it fits, it can be read, and the menu and the questions work.
import { cutOff, expect, PAGES, readThrough, test, WITH_MOTION } from './support.js';

const PHONE = { width: 390, height: 844 };

/** What scroll animations hide until it comes into view, and still hide. */
const unseen = (page) => page.evaluate(() =>
  [...document.querySelectorAll('.in')].filter((element) => {
    // A closed question's answer is hidden on purpose.
    const { opacity, visibility } = getComputedStyle(element);
    return opacity < 1 || visibility === 'hidden';
  }).map((element) => `${element.className}: ${element.textContent.trim().slice(0, 40)}`));

/** Whether each part can be read when it's at the top of the window. */
async function expectEachToShow(page) {
  for (const element of await page.locator('.in').all()) {
    if (!(await element.isVisible())) continue;
    await element.evaluate((target) => target.scrollIntoView({ block: 'start', behavior: 'instant' }));
    await expect.poll(() => element.evaluate((target) => Number(getComputedStyle(target).opacity))).toBe(1);
  }
}

test.describe('with motion', () => {
  test.use(WITH_MOTION);

  for (const path of PAGES) {
    for (const width of [390, 768, 1440]) {
      test(`${path} fits a window of ${width} pixels`, async ({ page }) => {
        await page.setViewportSize({ width, height: 900 });
        await page.goto(path);
        await readThrough(page);
        const { wide, room } = await page.evaluate(() => {
          scrollTo({ left: 1000, behavior: 'instant' });
          return { wide: scrollX, room: document.documentElement.scrollWidth - innerWidth };
        });
        expect(wide, 'it scrolls sideways').toBe(0);
        expect(room, 'something sticks out').toBeLessThanOrEqual(0);
        // The page clips what is too wide, so it could also be cut off without scrolling.
        await page.emulateMedia({ reducedMotion: 'reduce' });
        expect(await cutOff(page)).toEqual([]);
      });
    }
  }

  // On a phone and on a desk, because what is clipped at the edges differs.
  for (const width of [390, 1280]) {
    test(`everything arrives once it has been scrolled to, ${width} pixels wide`, async ({ page }) => {
      await page.setViewportSize({ width, height: 800 });
      await page.goto('/');
      expect(await page.locator('.in').count()).toBeGreaterThan(20);
      await expectEachToShow(page);
    });

    test(`everything arrives in browsers that cannot tie motion to scrolling, ${width} pixels wide`, async ({ page }) => {
      // Older versions of Safari and Firefox. Today's are made to look like one.
      await page.setViewportSize({ width, height: 800 });
      await page.addInitScript(() => {
        const supports = CSS.supports.bind(CSS);
        CSS.supports = (...query) => !query[0].includes('animation-timeline') && supports(...query);
      });
      await page.route('**/site.css*', async (route) => {
        const response = await route.fetch();
        const css = await response.text();
        expect(css).toContain('animation-timeline: view()');
        await route.fulfill({ response, body: css.replaceAll('animation-timeline: view()', 'animation-timeline: none-such()') });
      });
      await page.goto('/');
      const waiting = () => page.evaluate(() => [...document.querySelectorAll('.in:not(.is-in)')]
        .filter((element) => element.getClientRects().length > 0)
        .map((element) => `${element.getAttribute('class')}: ${element.textContent.trim().slice(0, 40)}`));
      expect((await waiting()).length, 'not before they are seen').toBeGreaterThan(20);
      await readThrough(page);
      await expect.poll(waiting).toEqual([]);
      await expect.poll(() => unseen(page)).toEqual([]);
    });
  }
});

test('with reduced motion nothing moves and everything shows at once', async ({ page }) => {
  for (const path of PAGES) {
    await page.goto(path);
    expect(await unseen(page)).toEqual([]);
    const moving = await page.evaluate(() => document.getAnimations().filter(({ playState }) => playState === 'running').length);
    expect(moving).toBe(0);
  }
});

test.describe('without JavaScript', () => {
  test.use({ ...WITH_MOTION, javaScriptEnabled: false });

  // The browser runs no scripts of the page, but the test can still look at it.
  test('everything can be read, and nothing is offered that needs a script', async ({ page, outside }) => {
    for (const path of PAGES) {
      await page.goto(path);
      await expect(page.locator('html')).not.toHaveClass(/js/);
      await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
      await expectEachToShow(page);
      for (const control of ['#cookies', '[data-cookie-settings]', '[data-play]', '[data-undo]']) {
        for (const element of await page.locator(control).all()) await expect(element).toBeHidden();
      }
    }
    expect(outside).toEqual([]);
  });

  test('the questions still open', async ({ page }) => {
    await page.goto('/');
    const question = page.locator('.questions details').nth(1);
    await question.locator('summary').click();
    await expect(question.locator('p')).toBeVisible();
  });
});

test('one question is open at a time', async ({ page }) => {
  await page.goto('/');
  const questions = page.locator('.questions details');
  await expect(questions.first().locator('p')).toBeVisible();
  await questions.nth(1).locator('summary').click();
  await expect(questions.nth(1).locator('p')).toBeVisible();
  await expect(questions.first().locator('p')).toBeHidden();
  await questions.nth(1).locator('summary').press('Enter');
  await expect(questions.nth(1).locator('p')).toBeHidden();
});

test('the menu on a phone opens, closes, and leads to a section', async ({ page }) => {
  await page.setViewportSize(PHONE);
  await page.goto('/');
  const menu = page.locator('#menu');
  const button = page.locator('.bar .menu-button');
  await expect(menu).toBeHidden();

  await button.click();
  await expect(menu).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(menu).toBeHidden();

  await button.click();
  await menu.getByRole('link', { name: 'Progress' }).click();
  await expect(menu).toBeHidden();
  await expect(page).toHaveURL(/\/#progress$/);
  await expect(page.locator('#progress h2')).toBeInViewport();
});

test('the entrance plays for a new visitor, and not again on the next page', async ({ page }) => {
  await page.goto('/');
  const html = page.locator('html');
  await expect(html).toHaveClass(/\bjs\b/);
  // Browsers decide for themselves when a page change gets a transition, so the test announces one.
  const reveal = (viewTransition) => page.evaluate((value) => {
    dispatchEvent(Object.assign(new Event('pagereveal'), { viewTransition: value }));
  }, viewTransition);
  await reveal(null);
  await expect(html).not.toHaveClass(/from-here/);
  await reveal({});
  await expect(html).toHaveClass(/from-here/);
});

test.describe('with motion and a pointer', () => {
  test.use(WITH_MOTION);

  test('the light follows the pointer', async ({ page }) => {
    await page.goto('/');
    const button = page.locator('.hero .button').first();
    await button.scrollIntoViewIfNeeded();
    const box = await button.boundingBox();
    await page.mouse.move(box.x + 20, box.y + 10);
    await expect.poll(() => button.evaluate((element) => Math.round(parseFloat(element.style.getPropertyValue('--x'))))).toBe(20);
  });
});
