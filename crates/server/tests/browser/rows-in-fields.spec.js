// The form of an entry where fields hold others: groups, rows in rows, galleries, files, and what a field points at (record 0015,
// decisions 22 to 31). A trip has all of them, and a page has rows in the panel: see `recipes.js`.
import { api, build, MOD } from './building.js';
import { photo, put } from './pictures.js';
import { check, expect, join, PHONE, press, test } from './support.js';

const make = async (page, fields = {}, title = `Trip ${crypto.randomUUID().slice(0, 8)}`) => {
  const entry = await api(page, 'POST', '/content/trip', { title, fields });
  expect(entry.id, JSON.stringify(entry)).toBeTruthy();
  return entry;
};
const go = async (page, { id }) => {
  await page.goto(`/dashboard/entries/${id}`);
  await expect(page.locator('c-editor[data-ready]')).toBeAttached();
};
/** Somebody with a trip that is open. */
async function open(page, browserName, fields, who = 'Mia Rows') {
  await join(page, browserName, 'editor', who);
  const entry = await make(page, fields);
  await go(page, entry);
  return entry;
}
const saved = (page) => expect(page.locator('[data-save]')).toHaveText('Saved');
const holder = (page, label) => page.locator(`.holder[data-label="${label}"]`);
const rowOf = (page, name) => page.locator('.row').filter({ has: page.locator('[data-row-says]').getByText(name, { exact: true }) });
/** The line of a row, and not of the ones around it. */
const lineOf = (page, name) => page.locator('.row-top').filter({ has: page.locator('[data-row-says]').getByText(name, { exact: true }) });
const opener = (page, name) => lineOf(page, name).locator('.row-open');
const grip = (page, name) => page.getByRole('button', { name: `Move ${name}`, exact: true });
const act = async (page, name, what) => {
  const line = lineOf(page, name).first();
  await line.locator('.menu-holder > button').click();
  await line.locator('.menu-holder [popover]').getByText(what, { exact: true }).click();
};
/** The days with their stops, as the site has them. */
const days = async (page, { id }) => ((await api(page, 'GET', `/entries/${id}`)).fields.days ?? []).map(({ title, stops = [] }) => [title, ...stops.map(({ place }) => place)].join(' '));
const has = (page, entry, ...expected) => expect.poll(() => days(page, entry)).toEqual(expected);
const middle = async (locator) => {
  const { x, y, width, height } = await locator.boundingBox();
  return { x: x + width / 2, y: y + height / 2 };
};
const two = { days: [{ title: 'One', stops: [{ place: 'A' }, { place: 'B' }] }, { title: 'Two', stops: [{ place: 'C' }] }, { title: 'Three' }] };

test('rows are added, copied, moved and removed, and all of it can be taken back', async ({ page, browserName }) => {
  const entry = await open(page, browserName, two);
  await act(page, 'One', 'Add below');
  await page.keyboard.type('Between');
  await expect(grip(page, 'Between')).toBeVisible();
  await has(page, entry, 'One A B', 'Between', 'Two C', 'Three');
  await act(page, 'Two', 'Duplicate');
  await has(page, entry, 'One A B', 'Between', 'Two C', 'Two C', 'Three');
  await act(page, 'Three', 'Move up');
  await has(page, entry, 'One A B', 'Between', 'Two C', 'Three', 'Two C');
  await act(page, 'One', 'Remove');
  await has(page, entry, 'Between', 'Two C', 'Three', 'Two C');
  await page.getByRole('button', { name: 'Undo', exact: true }).last().click();
  await has(page, entry, 'One A B', 'Between', 'Two C', 'Three', 'Two C');

  // The keys go back one step at a time.
  await grip(page, 'Three').focus();
  await page.keyboard.press(`${MOD}+z`);
  await has(page, entry, 'One A B', 'Between', 'Two C', 'Two C', 'Three');
  await page.keyboard.press(`${MOD}+Shift+z`);
  await has(page, entry, 'One A B', 'Between', 'Two C', 'Three', 'Two C');
  await saved(page);
});

test('the arrows move a row, and on into the next list like it', async ({ page, browserName }) => {
  const entry = await open(page, browserName, two);
  await opener(page, 'One').click();
  await opener(page, 'Two').click();
  // Each button says where it adds, and an open row says only its name.
  await expect(page.getByRole('button', { name: 'Add to Stops', exact: true })).toHaveCount(2);
  await expect(lineOf(page, 'One').locator('[data-row-more]')).toHaveText('');
  await grip(page, 'A').focus();
  await page.keyboard.press('ArrowDown');
  await expect(grip(page, 'A')).toBeFocused();
  await has(page, entry, 'One B A', 'Two C', 'Three');
  await page.keyboard.press('ArrowDown');
  await expect(grip(page, 'A')).toBeFocused();
  await has(page, entry, 'One B', 'Two A C', 'Three');
});

test('a row is dragged with a ghost into another list, and Escape leaves it', async ({ page, browserName }) => {
  await page.setViewportSize({ width: 1280, height: 1900 });
  const entry = await open(page, browserName, two);
  await opener(page, 'One').click();
  await opener(page, 'Two').click();
  await grip(page, 'C').evaluate((one) => one.scrollIntoView({ block: 'center' }));
  const drag = async () => {
    const from = await middle(grip(page, 'B'));
    await page.mouse.move(from.x, from.y);
    await page.mouse.down();
    await page.mouse.move(from.x + 10, from.y + 10, { steps: 3 });
    const to = await middle(grip(page, 'C'));
    await page.mouse.move(to.x + 20, to.y + 15, { steps: 6 });
    await expect(page.locator('.ghost b')).toHaveText('B');
    await expect(page.locator('.ghost small')).toHaveText('Two: After C');
    const ghost = await page.locator('.ghost').boundingBox();
    expect(Math.abs(ghost.x - (to.x + 20))).toBeLessThan(40);
    await expect(page.locator('.drop-line')).toBeVisible();
  };
  await drag();
  await page.keyboard.press('Escape');
  await expect(page.locator('.ghost, .drop-line')).toHaveCount(0);
  await page.mouse.up();
  await has(page, entry, 'One A B', 'Two C', 'Three');
  await drag();
  await page.mouse.up();
  await has(page, entry, 'One A', 'Two C B', 'Three');
  await expect(grip(page, 'B')).toBeFocused();
});

test('a finger moves a row by its grip', async ({ page, browserName }) => {
  await page.setViewportSize(PHONE);
  const entry = await open(page, browserName, two);
  await grip(page, 'Two').evaluate((one) => one.scrollIntoView({ block: 'center' }));
  await expect(grip(page, 'Three')).toHaveCSS('touch-action', 'none');
  const [from, to] = [await middle(grip(page, 'Three')), await middle(grip(page, 'One'))];
  const touch = (type, { x, y }) => grip(page, 'Three').evaluate((one, [type, clientX, clientY]) => one.dispatchEvent(new PointerEvent(type, {
    pointerId: 7, pointerType: 'touch', isPrimary: true, button: type === 'pointermove' ? -1 : 0, buttons: type === 'pointerup' ? 0 : 1, clientX, clientY, bubbles: true, cancelable: true,
  })), [type, x, y]);
  const end = { x: to.x, y: to.y - 15 };
  await touch('pointerdown', from);
  await touch('pointermove', { x: from.x, y: from.y - 20 });
  await touch('pointermove', end);
  await expect(page.locator('.ghost small')).toHaveText('At the top');
  await touch('pointerup', end);
  await has(page, entry, 'Three', 'One A B', 'Two C');
});

test('a finger lifts a row by holding it, and scrolls the page when it moves at once', async ({ page, browserName }) => {
  test.skip(browserName !== 'chromium', 'Only the driver of Chromium has a finger that moves.');
  await page.setViewportSize(PHONE);
  const entry = await open(page, browserName, two);
  await opener(page, 'Three').evaluate((one) => one.scrollIntoView({ block: 'center' }));
  const session = await page.context().newCDPSession(page);
  const touch = (type, at) => session.send('Input.dispatchTouchEvent', { type, touchPoints: at ? [at] : [] });
  // It's held first, and the page stays.
  const top = await page.evaluate(() => scrollY);
  const [from, to] = [await middle(opener(page, 'Three')), await middle(opener(page, 'One'))];
  await touch('touchStart', from);
  await expect(page.locator('.ghost b')).toHaveText('Three');
  for (const part of [0.3, 0.7, 1]) await touch('touchMove', { x: from.x, y: from.y + (to.y - 15 - from.y) * part });
  await expect(page.locator('.ghost small')).toHaveText('At the top');
  expect(await page.evaluate(() => scrollY)).toBe(top);
  await touch('touchEnd');
  await has(page, entry, 'Three', 'One A B', 'Two C');
  // Letting go of it isn't opening it.
  await expect(opener(page, 'Three')).toHaveAttribute('aria-expanded', 'false');
  // It moves at once.
  const { x, y } = await middle(opener(page, 'Two'));
  await touch('touchStart', { x, y });
  for (const by of [15, 60, 120]) await touch('touchMove', { x, y: y - by });
  await expect(page.locator('.ghost')).toHaveCount(0);
  await touch('touchEnd');
  await expect.poll(() => page.evaluate(() => scrollY)).toBeGreaterThan(top + 50);
  await has(page, entry, 'Three', 'One A B', 'Two C');
});

test('what a field points at is moved, and a link finds an entry by its title', async ({ page, browserName }) => {
  const names = ['North', 'South'].map((name) => `${name} ${crypto.randomUUID().slice(0, 8)}`);
  await join(page, browserName, 'editor', 'Mia Rows');
  const [north, south] = [await make(page, {}, names[0]), await make(page, {}, names[1])];
  // Only what has an address can be linked to.
  await api(page, 'POST', `/entries/${north.id}/publish`, { version: north.version });
  const tips = [{ tip: 'Boots', links: [{}] }];
  const entry = await make(page, { like: [north.id, south.id], days: [{ title: 'One', stops: [{ place: 'A', things: [{ name: 'Pier', tips }] }] }] });
  await go(page, entry);
  const now = async () => (await api(page, 'GET', `/entries/${entry.id}`)).fields;
  await grip(page, names[1]).focus();
  await page.keyboard.press('ArrowUp');
  await expect.poll(async () => (await now()).like).toEqual([south.id, north.id]);

  for (const name of ['One', 'A', 'Pier', 'Boots']) await opener(page, name).click();
  await holder(page, 'Links').locator('.row-open').click();
  const address = page.getByLabel('Link: Address');
  await address.fill(names[0]);
  await expect(page.getByRole('option', { name: names[0] })).toBeVisible();
  // The words to find it with aren't saved as an address, and aren't wrong.
  await expect(address).not.toHaveAttribute('aria-invalid', 'true');
  await page.getByRole('option', { name: names[0] }).click();
  await page.getByLabel('Link: Text to show').fill('Go north');
  await page.getByLabel('Link: Text to show').press('Tab');
  await expect.poll(async () => (await now()).days[0].stops[0].things[0].tips[0].links[0].link).toEqual({ url: await address.inputValue(), text: 'Go north' });
  expect(await address.inputValue()).toContain('north');
});

test('what a field points at is found by its name', async ({ page, browserName }) => {
  const entry = await open(page, browserName);
  const name = `Coast ${crypto.randomUUID().slice(0, 8)}`;
  const other = await make(page, {}, name);
  const field = holder(page, 'Trips like this');
  await field.getByRole('combobox').fill(name);
  await expect(field.getByRole('option', { name })).toBeVisible();
  // What is found is below the field, and the magnifying glass stays in the middle of it.
  const middle = async (locator) => { const { y, height } = await locator.boundingBox(); return y + height / 2; };
  expect(Math.abs(await middle(field.locator('.input-icon > svg')) - await middle(field.getByRole('combobox')))).toBeLessThan(2);
  await field.getByRole('option', { name }).click();
  await expect(rowOf(page, name)).toBeVisible();
  await expect.poll(async () => (await api(page, 'GET', `/entries/${entry.id}`)).fields.like).toEqual([other.id]);
  const guide = holder(page, 'Guide');
  await guide.getByRole('combobox').fill('Mia Rows');
  await guide.getByRole('option', { name: 'Mia Rows' }).first().click();
  // There's only room for one.
  await expect(guide.getByRole('combobox')).toBeHidden();
  await saved(page);
  await page.reload();
  await expect(rowOf(page, name)).toBeVisible();
  await expect(guide.locator('.row [data-row-says]')).toHaveText('Mia Rows');
});

test('several pictures are chosen at once, and files are dropped on a gallery', async ({ page, browserName }) => {
  const entry = await open(page, browserName);
  const pictures = [];
  for (const note of [1, 2]) pictures.push(await put(page, photo(`${crypto.randomUUID().slice(0, 8)}.png`, { note })));
  await holder(page, 'Pictures').getByRole('button', { name: /^Add pictures/ }).click();
  const dialog = page.locator('dialog:modal');
  for (const { id } of pictures) await dialog.locator('.tile').filter({ has: page.locator(`input[value="${id}"]`) }).click();
  await dialog.locator('[data-use]').click();
  const gallery = async () => ((await api(page, 'GET', `/entries/${entry.id}`)).fields.pictures ?? []).map(({ picture }) => picture);
  await expect.poll(gallery).toEqual(pictures.map(({ id }) => id));

  const file = photo(`${crypto.randomUUID().slice(0, 8)}.png`, { note: 3 });
  await holder(page, 'Pictures').evaluate((element, [name, bytes]) => {
    const dataTransfer = new DataTransfer();
    dataTransfer.items.add(new File([Uint8Array.from(atob(bytes), (letter) => letter.charCodeAt(0))], name, { type: 'image/png' }));
    for (const type of ['dragover', 'drop']) element.dispatchEvent(new DragEvent(type, { bubbles: true, cancelable: true, dataTransfer }));
  }, [file.name, file.buffer.toString('base64')]);
  await expect.poll(async () => (await gallery()).length).toBe(3);
  await saved(page);
});

test('one writes in a row while another moves it or takes it away, and nothing is lost', async ({ page, browser, browserName }) => {
  const entry = await open(page, browserName, { days: [{ title: 'One', about: 'Old' }, { title: 'Two' }] });
  const context = await browser.newContext({ extraHTTPHeaders: { 'x-forwarded-for': `10.7.${Math.floor(Math.random() * 250)}.${1 + Math.floor(Math.random() * 250)}` }, baseURL: new URL(page.url()).origin });
  const other = await context.newPage();
  await join(other, browserName, 'editor', 'Ola Other');
  await go(other, entry);
  await opener(page, 'One').click();
  await opener(other, 'One').click();
  const about = page.getByLabel('About the day');
  await about.press('End');
  await about.pressSequentially(' and mine');
  await grip(other, 'One').focus();
  await other.keyboard.press('ArrowDown');
  await holder(other, 'Days').getByLabel('Title', { exact: true }).fill('First');
  const stored = async () => (await api(page, 'GET', `/entries/${entry.id}`)).fields.days.map(({ title, about: words }) => [title, words]);
  await expect.poll(stored).toEqual([['Two', undefined], ['First', 'Old and mine']]);
  // Both see it, and whoever writes is where they were.
  await expect(opener(page, 'First')).toBeVisible();
  await expect(about).toBeFocused();
  await expect(other.getByLabel('About the day')).toHaveValue('Old and mine');

  // The other one takes the row away before they have seen the next words.
  await page.route('**/edits', async (route) => {
    await act(other, 'First', 'Remove');
    await expect.poll(async () => (await stored()).length).toBe(1);
    await route.continue();
  }, { times: 1 });
  await about.press('End');
  await about.pressSequentially('!');
  await expect.poll(stored).toEqual([['Two', undefined], ['First', 'Old and mine!']]);
  await context.close();
});

test('the history says what happened in rows', async ({ page, browserName }) => {
  const entry = await open(page, browserName, { days: [{ title: 'One', stops: [{ place: 'A' }] }] });
  await opener(page, 'One').click();
  await opener(page, 'A').click();
  await page.getByLabel('Place', { exact: true }).fill('Here');
  await has(page, entry, 'One Here');
  await saved(page);
  await page.goto(`/dashboard/entries/${entry.id}/history`);
  await page.locator('.changes a').first().click();
  await expect(page.locator('.parts').first()).toContainText('Days, Stops, Place');
  await expect(page.locator('.parts').first()).toContainText('Here');
});

test('rows are in the panel where a page is built', async ({ page, browserName }) => {
  const it = await build(page, browserName);
  await press(page, 'Add to Facts');
  await page.keyboard.type('We open at six');
  await expect.poll(async () => (await api(page, 'GET', `/entries/${it.id}`)).fields.facts?.map(({ fact }) => fact)).toEqual(['We open at six']);
});

test('everybody can use it, on a phone too', async ({ page, browserName }) => {
  await open(page, browserName, { ...two, parts: [{ layout: 'price', what: 'Lunch', price: 90 }] });
  await opener(page, 'One').click();
  await opener(page, 'A').click();
  await check(page, 'rows');
});

const notesOf = async (page, { id }) => ((await api(page, 'GET', `/entries/${id}`)).fields.days ?? []).map(({ notes }) => notes?._text.map(({ type, props, slots }) => [type.slice(5), props.text ?? slots.default.map((one) => one.props.text).join('+'), ...(props.marks ?? []).map((mark) => mark.type)].join(' ')));

test('a text with formatting is written in a row, with links, lists and a way back', async ({ page, browserName }) => {
  const entry = await open(page, browserName, two);
  await opener(page, 'One').click();
  const text = page.getByRole('textbox', { name: 'Notes', exact: true });
  await text.click();
  await page.keyboard.type('Bring a ');
  const tools = page.locator('[data-field="field notes"] .tools');
  await tools.getByRole('button', { name: 'Bold' }).click();
  await page.keyboard.type('warm');
  await tools.getByRole('button', { name: 'Bold' }).click();
  await page.keyboard.type(' coat');
  await expect.poll(() => notesOf(page, entry)).toEqual([['paragraph Bring a warm coat bold'], undefined, undefined]);
  await page.keyboard.press('Enter');
  await tools.getByRole('button', { name: 'List', exact: true }).click();
  await page.keyboard.type('Bread');
  await page.keyboard.press('Enter');
  await page.keyboard.type('Water');
  await expect.poll(() => notesOf(page, entry)).toEqual([['paragraph Bring a warm coat bold', 'list Bread+Water'], undefined, undefined]);
  // The way back is that of the text, and not of the rows.
  await page.keyboard.press(`${MOD}+z`);
  await expect(text).not.toContainText('Water');
  await expect(rowOf(page, 'One')).toHaveCount(1);
  await page.keyboard.press(`${MOD}+Shift+z`);
  await expect(text).toContainText('Water');
  await page.keyboard.press(`${MOD}+a`);
  await page.keyboard.press(`${MOD}+k`);
  const dialog = page.locator('[data-rich-link]');
  await dialog.getByLabel('Address').fill('https://example.com');
  await dialog.getByRole('button', { name: 'Done' }).click();
  await expect(text.getByRole('link')).toHaveCount(3 + 2);
  await saved(page);
  await page.reload();
  await opener(page, 'One').click();
  await expect(text.locator('li')).toHaveText(['Bread', 'Water']);
});

test('two people write in the same text of a row', async ({ page, browserName, browser }) => {
  const notes = { _text: ['The bread is warm', 'Come early'].map((text) => ({ type: 'core/paragraph', props: { text } })) };
  const entry = await open(page, browserName, { days: [{ title: 'One', notes }] });
  await opener(page, 'One').click();
  const text = page.getByRole('textbox', { name: 'Notes', exact: true });
  await expect(text).toContainText('Come early');
  const stored = (await api(page, 'GET', `/entries/${entry.id}`)).fields.days[0];
  const other = await (await browser.newContext()).newPage();
  await join(other, browserName, 'editor', 'Ole Notes');
  await go(other, entry);
  await opener(other, 'One').click();
  await text.locator('p').first().click();
  await page.keyboard.press('End');
  await page.keyboard.type(' today');
  const theirs = other.getByRole('textbox', { name: 'Notes', exact: true });
  await theirs.locator('p').last().click();
  await other.keyboard.press('End');
  await other.keyboard.type(' or late');
  for (const one of [text, theirs]) await expect(one.locator('p')).toHaveText(['The bread is warm today', 'Come early or late']);
  expect((await api(page, 'GET', `/entries/${entry.id}`)).fields.days[0]._id).toBe(stored._id);
  await expect(page.locator('[data-notice="overwritten"]')).toHaveCount(0);
  await other.context().close();
});

// Each of somebody's saves has the whole field in it, also what others wrote in the other paragraphs.
test('what somebody else is writing in another paragraph of the same text is never there twice', async ({ page, browserName, browser }) => {
  const notes = { _text: ['The bread is warm', 'Come early'].map((text) => ({ type: 'core/paragraph', props: { text } })) };
  const entry = await open(page, browserName, { days: [{ title: 'One', notes }] });
  await opener(page, 'One').click();
  const text = page.getByRole('textbox', { name: 'Notes', exact: true });
  const other = await (await browser.newContext()).newPage();
  await join(other, browserName, 'editor', 'Ole Notes');
  await go(other, entry);
  await opener(other, 'One').click();
  const theirs = other.getByRole('textbox', { name: 'Notes', exact: true });
  // Each save of the other one goes out when it's let go, as on a slow line.
  await other.evaluate(() => {
    const send = window.fetch;
    window.waiting = [];
    window.sent = 0;
    window.fetch = async (address, more) => {
      if (/\/edits$/.test(String(address))) {
        window.sent += 1;
        if (window.sent < 3) await new Promise((go) => { window.waiting.push(go); });
      }
      return send(address, more);
    };
  });
  const sent = (many) => expect.poll(() => other.evaluate(() => window.sent)).toBe(many);
  const letGo = () => other.evaluate(() => window.waiting.shift()());
  const stored = async () => (await api(page, 'GET', `/entries/${entry.id}`)).fields.days[0].notes._text.map(({ props }) => props.text);
  await theirs.locator('p').last().click();
  await other.keyboard.press('End');
  await other.keyboard.type(' or');
  await sent(1);
  await other.keyboard.type(' late');
  await text.locator('p').first().click();
  await page.keyboard.press('End');
  await page.keyboard.type(' toda');
  await expect.poll(async () => (await stored())[0]).toBe('The bread is warm toda');
  await letGo();
  await expect(theirs.locator('p').first()).toHaveText('The bread is warm toda');
  await sent(2);
  await page.keyboard.type('y');
  await expect.poll(async () => (await stored())[0]).toBe('The bread is warm today');
  await letGo();
  await expect(text.locator('p').last()).toContainText('late');
  await expect.poll(stored).toEqual(['The bread is warm today', 'Come early or late']);
  for (const one of [text, theirs]) await expect(one.locator('p')).toHaveText(['The bread is warm today', 'Come early or late']);
  for (const one of [page, other]) await expect(one.locator('[data-notice="overwritten"]')).toHaveCount(0);
  await other.context().close();
});

// As D3 and D4 of saving-review.spec.js, in a text with formatting that is a field, by itself and in a row.
test('the last letter of a word arrives while the cursor of somebody else stands after the others: both words stay whole', async ({ page, browserName, browser }) => {
  const notes = { _text: [{ type: 'core/paragraph', props: { text: 'Bring' } }] };
  const entry = await open(page, browserName, { days: [{ title: 'One', notes }] });
  await opener(page, 'One').click();
  const text = page.getByRole('textbox', { name: 'Notes', exact: true });
  const stored = async () => JSON.stringify((await api(page, 'GET', `/entries/${entry.id}`)).fields.days[0].notes);
  await text.locator('p').click();
  await page.keyboard.press('End');
  await page.keyboard.type(' ann2');
  await expect.poll(stored).toContain('ann2"');
  await saved(page);
  await page.evaluate(() => {
    const send = window.fetch;
    const held = new Promise((go) => { window.release = go; });
    window.fetch = async (address, more) => {
      if (/\/edits$/.test(String(address))) await held;
      return send(address, more);
    };
  });
  await page.keyboard.type('q');
  const other = await (await browser.newContext()).newPage();
  await join(other, browserName, 'editor', 'Ole Notes');
  await go(other, entry);
  await opener(other, 'One').click();
  const theirs = other.getByRole('textbox', { name: 'Notes', exact: true });
  await theirs.locator('p').click();
  await other.keyboard.press('End');
  await expect(theirs.locator('p')).toHaveText('Bring ann2');
  await page.evaluate(() => window.release());
  await expect(theirs.locator('p')).toHaveText('Bring ann2q');
  await other.keyboard.type(' ole3q');
  await expect.poll(stored).toContain('Bring ann2q ole3q"');
  for (const one of [text, theirs]) await expect(one.locator('p')).toHaveText('Bring ann2q ole3q');
  await other.context().close();
});

for (const isMoved of [false, true]) test(`somebody else goes on with the word before a cursor in the middle of a field${isMoved ? ', in a row that is moved too' : ''}: what is typed there comes after their word`, async ({ page, browserName }) => {
  const notes = { _text: [{ type: 'core/paragraph', props: { text: 'First one' } }] };
  const entry = await open(page, browserName, { days: [{ title: 'One', notes }, { title: 'Two' }] });
  await opener(page, 'One').click();
  const text = page.getByRole('textbox', { name: 'Notes', exact: true });
  await text.locator('p').click();
  await page.keyboard.press('End');
  for (let back = 0; back < 4; back += 1) await page.keyboard.press('ArrowLeft');
  const { version, fields } = await api(page, 'GET', `/entries/${entry.id}`);
  const [one, two] = fields.days;
  const theirs = { _text: one.notes._text.map((block) => ({ ...block, props: { ...block.props, text: 'Firstly one' } })) };
  const answer = await api(page, 'POST', `/entries/${entry.id}/edits`, { version, edits: [{ do: 'set_field', field: `days.#${one._id}.notes`, value: theirs }, ...(isMoved ? [{ do: 'move_row', row: `days.#${one._id}`, at: { after: `days.#${two._id}` } }] : [])] });
  expect(answer.entry, JSON.stringify(answer)).toBeTruthy();
  await expect(text.locator('p')).toHaveText('Firstly one');
  await page.keyboard.type(' ole');
  await expect.poll(async () => JSON.stringify((await api(page, 'GET', `/entries/${entry.id}`)).fields.days)).toContain('"Firstly ole one"');
});
