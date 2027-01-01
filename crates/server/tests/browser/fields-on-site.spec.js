// From the fields of a content type to what visitors see of them (record 0015, decisions 50 to 56): a design made with the fields,
// a page that lists the entries, and each field put on a page by hand, with the mouse, a finger, the keys and a press.
import { api, element, letters, on } from './building.js';
import { photo, put } from './pictures.js';
import { check, expect, join, PHONE, press, test } from './support.js';

const FIELDS = [
  { name: 'price', label: 'Price', type: 'number' },
  { name: 'full', label: 'Fully booked', type: 'true_false' },
  { name: 'story', label: 'Story', type: 'rich_text' },
  { name: 'days', label: 'Days', type: 'repeater', fields: [
    { name: 'where', label: 'Where', type: 'text' },
    { name: 'stops', label: 'Stops', type: 'repeater', fields: [{ name: 'stop', label: 'Stop', type: 'text' }] },
  ] },
  { name: 'views', label: 'Views', type: 'gallery' },
  { name: 'paint', label: 'Paint', type: 'color' },
];

/** A type of its own, with one that is published. */
async function open(page, browserName, { role = 'administrator', fields = {}, more = [] } = {}) {
  await page.setViewportSize({ width: 1440, height: 1000 });
  await join(page, browserName, role, 'Tina Types');
  await letters(page);
  const label = `Tours ${crypto.randomUUID().slice(0, 8)}`;
  const edits = [...FIELDS.map((field) => ({ do: 'add_field', field })), ...more];
  const { name, version } = await api(page, 'POST', '/content-types', { label, edits });
  await api(page, 'POST', `/content-types/${name}/publish`, { version });
  const view = await put(page, photo(`${name}.png`));
  const filled = {
    price: 1200, full: true, paint: '#2a7f62', story: '<paragraph>By <b>boat</b> all the way.</paragraph>', views: [view.id],
    days: [{ where: 'Voss', stops: [{ stop: 'The falls' }, { stop: 'The bridge' }] }, { where: 'Bergen', stops: [] }], ...fields,
  };
  const made = await api(page, 'POST', `/content/${name}`, { title: 'By the fjord', fields: filled });
  expect(made.id, JSON.stringify(made)).toBeTruthy();
  const { slug } = await api(page, 'POST', `/entries/${made.id}/publish`, { version: made.version });
  return { name, label, address: `/${name}/${slug}`, id: made.id };
}
const built = async (page) => {
  await expect(page.locator('c-builder[data-ready]')).toBeAttached();
  return on(page, page.url().match(/entries\/([^/]+)/)[1]);
};
const publish = async (page) => {
  await press(page, 'Publish');
  await expect(page.locator('[data-do="publish"]')).toBeDisabled();
};
/** A page with one section, and in it a list of the entries of a type with nothing in it. */
async function empty(page, name, inside = []) {
  const list = element('entries', { type: name }, inside);
  const made = await api(page, 'POST', '/content/page', { title: `Page ${name}`, content: { root: [element('section', {}, [list])] } });
  await page.goto(`/dashboard/entries/${made.id}/build`);
  return built(page);
}
const ghost = (page) => page.locator('.build-ghost');
const top = (page) => page.locator('#build-add .build-group');

test('a design and a page are made for a type, and visitors see every field', async ({ page, browserName }) => {
  const { name, label, address } = await open(page, browserName);
  await page.goto(`/dashboard/types/${name}`);
  await expect(page.locator('.type-site')).toContainText('Make a design, and they see your fields too');
  await check(page, 'type-on-site');
  await press(page, 'Make a design with the fields');
  const { canvas } = await built(page);
  // It's around the one that there is.
  await expect(canvas.getByRole('heading', { name: 'By the fjord' })).toBeVisible();
  await expect(canvas.getByText('Price: 1200')).toBeVisible();
  await check(page, 'design-of-a-type');
  await page.setViewportSize({ width: 1440, height: 1000 });
  expect(await (await page.request.get(address)).text()).not.toContain('Price: 1200');
  await publish(page);

  await page.goto(address);
  const main = page.getByRole('main');
  await expect(main.getByText('Price: 1200')).toBeVisible();
  await expect(main.getByText('Fully booked', { exact: true })).toBeVisible();
  await expect(main.locator('strong')).toHaveText('boat');
  await expect(main.getByRole('heading', { level: 3 })).toHaveText(['Voss', 'Bergen']);
  await expect(main.locator('li li')).toHaveText(['The falls', 'The bridge']);
  await expect(main.locator('.c-rows img')).toHaveCount(1);
  // The code of a color says nothing to them.
  await expect(main).not.toContainText('#2a7f62');
  await check(page, 'a-type-for-visitors');

  // The type knows its design now, and it isn't made twice.
  await page.setViewportSize({ width: 1440, height: 1000 });
  await page.goto(`/dashboard/types/${name}`);
  await expect(page.getByRole('button', { name: 'Make a design with the fields' })).toHaveCount(0);
  await expect(page.getByRole('link', { name: `Change the design “${label}”` })).toBeVisible();
  await press(page, 'Make a page that lists them');
  const list = await built(page);
  await expect(list.canvas.getByText('Price: 1200')).toBeVisible();
  await publish(page);
  const { slug } = await api(page, 'GET', `/entries/${list.id}`);
  // The name of the type is the address of the entries, so the page has one of its own and not a number.
  expect(slug).toBe(`all-${name.replace('_', '-')}`);
  await page.goto(`/${slug}`);
  await page.getByRole('main').getByRole('link', { name: 'By the fjord' }).click();
  await expect(page).toHaveURL(new RegExp(`${address}$`));

  // There is a page now, so the type leads to it, and nobody makes another.
  await page.goto(`/dashboard/types/${name}`);
  await expect(page.getByRole('button', { name: 'Make a page that lists them' })).toHaveCount(0);
  await page.getByRole('link', { name: 'Open the page that lists them' }).click();
  expect((await built(page)).id).toBe(list.id);
});

test('fields are dragged, pressed and brought with the keys, and a list takes what is in its rows', async ({ page, browserName }) => {
  const { name, label } = await open(page, browserName);
  const { canvas, tile, panel, drag, saved, stored } = await empty(page, name, [element('heading', { text: 'Tour', level: 3 })]);
  const heading = canvas.locator('h3').first();
  await heading.click();
  // Only what there is at this place.
  await expect(top(page).filter({ hasText: `Fields of ${label}` })).toHaveCount(1);
  await drag(tile('Price'), heading, { y: 0.95, drop: false });
  await expect(ghost(page)).toBeVisible();
  await expect.poll(() => ghost(page).evaluate((one) => (one.shadowRoot ?? one.querySelector('*')?.shadowRoot)?.textContent ?? '')).toContain('Price: 1200');
  // Close to the edge of the list it's still in there, because nothing around it has a price.
  await page.mouse.up();
  await expect(canvas.getByText('Price: 1200').first()).toBeVisible();
  await tile('Days').focus();
  await page.keyboard.press('Enter');
  const rows = canvas.locator('.c-rows').first();
  await expect(rows).toContainText('Voss');
  await saved();
  expect(JSON.stringify(await stored())).toContain('{row.where}');

  // In a row, there's what a row has.
  await rows.locator('h3').first().click();
  await expect(top(page).filter({ hasText: 'The row' }).locator('.build-tile')).toHaveText(['Where', 'Stops']);
  await tile('Where').click();
  await expect(rows.getByText('Where: Voss').first()).toBeVisible();
  await expect(panel.getByLabel('Fill in by itself', { exact: true })).toHaveValue('row.where');

  // The list says which one it is, and can be another.
  await panel.getByRole('button', { name: 'List from a field' }).click();
  const field = panel.getByLabel('Which list', { exact: true });
  await expect(field.locator('option')).toContainText(['Days', 'Views']);
  await expect(field).toHaveValue('field.days');
  await panel.getByText('Numbers', { exact: true }).click();
  await expect(canvas.locator('.c-rows > ol').first()).toBeVisible();
});

test('a press in the panel counts, also when the page reads what the site has in the middle of it', async ({ page, browserName }) => {
  const { name } = await open(page, browserName);
  const { canvas, tile, panel } = await empty(page, name, [element('heading', { text: 'Tour', level: 3 })]);
  await canvas.locator('h3').first().click();
  await tile('Days').focus();
  await page.keyboard.press('Enter');
  await expect(panel.getByLabel('Which list', { exact: true })).toHaveValue('field.days');
  // The page says when it has read what the design is.
  await page.evaluate(() => {
    const { fetch } = window;
    window.isRead = new Promise((done) => {
      window.fetch = async (...asked) => {
        const answer = await fetch(...asked);
        if (!String(asked[0]).endsWith('/design')) return answer;
        const json = answer.json.bind(answer);
        answer.json = () => json().finally(() => setTimeout(done));
        return answer;
      };
    });
  });
  const asked = new Promise((done) => { page.route('**/api/v1/design', done, { times: 1 }); });
  // Something can have been missed, such as when a new type gives everybody more to do. Then all of it is read once more.
  await page.evaluate(() => document.dispatchEvent(new CustomEvent('live', { detail: { name: 'end', why: 'rights' }, cancelable: true })));
  const route = await asked;
  await panel.getByText('Numbers', { exact: true }).hover();
  await page.mouse.down();
  await route.continue();
  await page.evaluate(() => window.isRead);
  await page.mouse.up();
  await expect(canvas.locator('.c-rows > ol').first()).toBeVisible();
});

test('on a phone, a field is put in from the window below', async ({ page, browserName }) => {
  const { name } = await open(page, browserName);
  const { canvas, tile, saved, stored } = await empty(page, name, [element('heading', { text: 'Tour', level: 3 })]);
  await page.setViewportSize(PHONE);
  await canvas.locator('h3').first().click();
  await page.getByRole('button', { name: 'Add', exact: true }).first().click();
  await tile('Fully booked, only for a yes').click();
  await expect(canvas.getByText('Fully booked', { exact: true })).toBeVisible();
  await saved();
  expect(JSON.stringify(await stored())).toContain('{field.full.label}');
});

test('what is only shown inside others has no address, and is still in a list', async ({ page, browserName }) => {
  const { name, address, id: tour } = await open(page, browserName, { more: [{ do: 'set_type', only_inside: true }] });
  // Whoever writes one isn't asked for an address, or for what search engines are told.
  await page.goto(`/dashboard/entries/${tour}`);
  await expect(page.locator('c-editor[data-ready]')).toBeAttached();
  await expect(page.getByLabel('Price')).toBeVisible();
  await expect(page.locator('#slug')).toHaveCount(0);
  await expect(page.locator('.for-search')).toHaveCount(0);
  await page.getByLabel('Price').fill('1300');
  await expect(page.locator('[data-save]')).toHaveText('Saved');
  await page.goto(`/dashboard/types/${name}`);
  await expect(page.getByRole('switch', { name: 'Only shown inside other pages' })).toBeChecked();
  await expect(page.locator('.type-site')).toContainText('They have no pages of their own');
  expect((await page.request.get(address)).status()).toBe(404);
  await press(page, 'Make a page that lists them');
  const { id } = await built(page);
  await publish(page);
  const { slug } = await api(page, 'GET', `/entries/${id}`);
  await page.goto(`/${slug}`);
  await expect(page.getByRole('main').getByText('By the fjord')).toBeVisible();
  await expect(page.getByRole('main').getByRole('link')).toHaveCount(0);
});
