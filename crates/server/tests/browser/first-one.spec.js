// Two people on a new site make the first menu at the same time: what one of them types stays when the other is quicker.
import { designPort } from './servers.js';
import { expect, heading, join, test } from './support.js';

test.use({ baseURL: async ({}, use, info) => use(`http://localhost:${designPort(info)}`) });

test('what is typed for the first menu stays when somebody else makes it', async ({ page, browser, browserName, baseURL }, info) => {
  await join(page, browserName, 'administrator', 'Kari Baker', designPort(info));
  const other = await browser.newContext({ baseURL });
  const theirs = await other.newPage();
  await join(theirs, browserName, 'administrator', 'Olga Other', designPort(info));
  for (const one of [page, theirs]) await one.goto('/dashboard/menus');
  await expect(page.locator('.empty form')).toBeVisible();
  const field = page.getByLabel('Name', { exact: true });
  await field.fill('Boat trips');
  await theirs.getByLabel('Name', { exact: true }).fill('Bakers');
  await theirs.keyboard.press('Enter');
  await heading(theirs, 'Bakers');
  await expect(page.getByRole('main').getByRole('link', { name: 'Bakers' })).toBeVisible();
  await expect(field).toHaveValue('Boat trips');
  await expect(field).toBeFocused();
  await page.keyboard.press('Enter');
  await heading(page, 'Boat trips');
  await other.close();
});
