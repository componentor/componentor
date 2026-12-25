import { accessibilityProblems, expect, inEveryLook, PAGES, test } from './support.js';

for (const path of PAGES) {
  test(`${path} has no accessibility problems, in light and dark, on a phone and a desk`, async ({ page }) => {
    test.slow();
    await page.goto(path);
    // The questions share a name, so only one can be open. Without it, axe reads them all.
    await page.evaluate(() => {
      for (const question of document.querySelectorAll('details')) {
        question.removeAttribute('name');
        question.open = true;
      }
    });
    await inEveryLook(page, async (look) => expect(await accessibilityProblems(page), look).toEqual([]), { height: 900 });
  });
}
