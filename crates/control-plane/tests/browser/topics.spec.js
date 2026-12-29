// The pages that are about one thing each. That they fit and can be read by everyone is tested with all the others,
// in accessibility.spec.js and, for the site with a version to download, in guide.spec.js.
import { ACCOUNTS } from './accounts.js';
import { cutOff, expect, readThrough, test, TOPICS } from './support.js';

const PHONE = { width: 390, height: 844 };

for (const path of TOPICS) {
  test(`${path} fits the narrowest phones, and leads to the other pages`, async ({ page }) => {
    await page.setViewportSize({ width: 320, height: 640 });
    await page.goto(path);
    await readThrough(page);
    expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBeLessThanOrEqual(0);
    expect(await cutOff(page)).toEqual([]);
    const others = page.getByRole('navigation', { name: 'More about Componentor' }).getByRole('link');
    const links = await others.evaluateAll((all) => all.map((link) => link.getAttribute('href')));
    expect(links).toEqual([...TOPICS.filter((other) => other !== path), '/#progress']);
  });
}

test('the front page leads to the pages that say more', async ({ page }) => {
  const links = [
    ['More about AI tools on your site', '/ai'], ['More about plugins', '/plugins'],
    ['More about security', '/security'], ['More about size, speed and where it runs', '/fast'],
  ];
  for (const [name, path] of links) {
    await page.goto('/');
    await page.getByRole('main').getByRole('link', { name, exact: true }).press('Enter');
    await expect(page).toHaveURL(path);
    await expect(page.getByRole('heading', { level: 1 })).toBeInViewport();
  }
});

test('the menu on a phone has all of them, and says which one is open', async ({ page }) => {
  await page.setViewportSize(PHONE);
  await page.goto('/why');
  await page.getByRole('button', { name: 'Menu', exact: true }).click();
  const menu = page.getByRole('dialog', { name: 'Menu' });
  const links = await menu.getByRole('link').evaluateAll((all) => all.map((link) => link.getAttribute('href')));
  for (const path of TOPICS) expect(links).toContain(path);
  await expect(menu.locator('[aria-current=page]')).toHaveText('Why Componentor');
  await menu.getByRole('link', { name: 'Website builder' }).click();
  await expect(page).toHaveURL('/website-builder');
});

/** Turn a right on with the keyboard, and see that the answer to the tool changes. */
async function letItPublish(page) {
  await page.goto('/ai');
  const right = page.locator('.rights label').filter({ hasText: 'Put the notice out' });
  const publish = right.getByRole('switch');
  await expect(publish).not.toBeChecked();
  await expect(right.getByText('Refused')).toBeVisible();
  await publish.focus();
  await page.keyboard.press('Space');
  await expect(publish).toBeChecked();
  await expect(right.getByText('Does it')).toBeVisible();
  await expect(right.getByText('Refused')).toBeHidden();
}

test('the switches on the page about AI tools answer the keyboard', async ({ page }) => letItPublish(page));

test.describe('without scripts', () => {
  test.use({ javaScriptEnabled: false });

  test('everything is there, and the switches still work', async ({ page }) => {
    for (const path of TOPICS) {
      await page.goto(path);
      for (const heading of await page.getByRole('main').locator('h1, h2').all()) await expect(heading).toBeVisible();
      await expect(page.locator('details p').first()).toBeVisible();
    }
    await letItPublish(page);
  });
});

test.describe('with accounts', () => {
  test.use(ACCOUNTS);

  test('the bar at the top stays on one line, and looks the same on every page', async ({ page }) => {
    for (const path of ['/', ...TOPICS]) {
      await page.goto(path);
      const bar = page.locator('.header .bar');
      for (const width of [320, 390, 768, 991, 992, 1024, 1152, 1280, 1440]) {
        await page.setViewportSize({ width, height: 800 });
        const { height, links, color } = await bar.evaluate((one) => ({
          height: one.getBoundingClientRect().height,
          links: [...one.querySelectorAll('.actions, .nav a')].map((link) => link.getBoundingClientRect().height),
          color: getComputedStyle(one).backgroundColor,
        }));
        expect(height, `${path} at ${width}`).toBe(72);
        expect(Math.max(...links), `${path} at ${width}`).toBeLessThan(48);
        expect(color, path).toBe('rgba(0, 0, 0, 0)');
      }
    }
  });
});
