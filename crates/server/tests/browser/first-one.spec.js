// Two people on a new site make the first of something at the same time: what one of them types stays when the other is quicker.
import { designPort } from './servers.js';
import { expect, heading, join, test } from './support.js';

test.use({ baseURL: async ({}, use, info) => use(`http://localhost:${designPort(info)}`) });

for (const [path, label] of [['types', 'What do you call them?'], ['menus', 'Name']]) {
  test(`what is typed for the first one stays when somebody else makes it: ${path}`, async ({ page, browser, browserName, baseURL }, info) => {
    await join(page, browserName, 'administrator', 'Tina Types', designPort(info));
    const other = await browser.newContext({ baseURL });
    const theirs = await other.newPage();
    await join(theirs, browserName, 'administrator', 'Olga Other', designPort(info));
    for (const one of [page, theirs]) await one.goto(`/dashboard/${path}`);
    await expect(page.locator('.empty form')).toBeVisible();
    const field = page.getByLabel(label, { exact: true });
    await field.fill('Boat trips');
    await theirs.getByLabel(label, { exact: true }).fill('Bakers');
    await theirs.keyboard.press('Enter');
    await heading(theirs, 'Bakers');
    await expect(page.getByRole('main').getByRole('link', { name: 'Bakers' })).toBeVisible();
    await expect(field).toHaveValue('Boat trips');
    await expect(field).toBeFocused();
    await page.keyboard.press('Enter');
    await heading(page, 'Boat trips');
    await other.close();
  });
}
