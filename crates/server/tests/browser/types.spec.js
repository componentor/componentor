// The page where people make content types and their fields (record 0015, decisions 34 to 43): the form is built as it will look.
import { api, MOD } from './building.js';
import { check, expect, heading, join, notice, PHONE, press, test } from './support.js';

const code = () => crypto.randomUUID().slice(0, 8);
/** A field by itself, or a list with fields in it. */
const text = (label, more = {}) => ({ type: 'text', label, ...more });
const list = (label, fields, more = {}) => ({ type: 'repeater', label, fields, ...more });

/** Somebody who may make types, with a new one that has these fields. */
async function open(page, browserName, fields = [], { who = 'Tina Types', publishes = false } = {}) {
  await page.setViewportSize({ width: 1360, height: 900 });
  await join(page, browserName, 'administrator', who);
  return make(page, fields, publishes);
}
async function make(page, fields, publishes) {
  const label = `Things ${code()}`;
  await page.goto('/dashboard/types');
  await page.getByLabel('What do you call them?').fill(label);
  // With the keyboard, because the button moves down when another test makes one.
  await page.keyboard.press('Enter');
  await heading(page, label);
  // What every type has for search engines isn't from a plugin, and has names of its own where an entry is written.
  await expect(page.locator('.type-others')).toHaveCount(0);
  const name = new URL(page.url()).pathname.split('/').at(-1);
  if (fields.length) {
    await send(page, name, 'edit', { edits: JSON.stringify(fields.map((field) => ({ do: 'add_field', field }))) });
    if (publishes) await publish(page, name);
    await page.reload();
  }
  return { label, name };
}
const send = (page, name, action, fields) => page.evaluate(async ([name, action, fields]) => {
  const answer = await fetch(`/dashboard/types/${name}/${action}`, { method: 'POST', body: new URLSearchParams({ ...fields, by_script: 'yes' }) });
  return answer.json();
}, [name, action, fields]);
async function publish(page) {
  await page.reload();
  await press(page, 'Publish');
  await notice(page).toContainText('is published');
}

const kind = (page, name) => page.locator('.type-kinds').getByRole('button', { name, exact: true });
const card = (page, name) => page.locator(`.form-card[data-name="${name}"]`);
const face = (page, name) => card(page, name).locator('> .card-row > .card-open');
const grip = (page, name) => card(page, name).locator('> .card-row > .grip');
const label = (page) => page.locator('#set-label');
const act = async (page, name, what) => {
  await card(page, name).locator('> .card-row > .menu-holder > button').click();
  await card(page, name).locator('> .card-row > .menu-holder [popover]').getByRole('menuitem', { name: what, exact: true }).click();
};
/** The form in a line: `Days(Title Text) Price`. */
const form = (page) => page.evaluate(() => {
  const say = (zone) => [...zone.querySelector('[data-cards]').children].map((card) => {
    const inner = card.querySelector('[data-zone]');
    return card.dataset.name + (inner ? `(${say(inner)})` : '');
  }).join(' ');
  return say(document.querySelector('[data-zone=""]'));
});
const has = (page, expected) => expect.poll(() => form(page)).toBe(expected);
const middle = async (locator) => {
  const { x, y, width, height } = await locator.boundingBox();
  return { x: x + width / 2, y: y + height / 2 };
};
/** Drag from one place to another with the mouse, and look before letting go. */
async function drag(page, from, to, look) {
  const start = await middle(from);
  await page.mouse.move(start.x, start.y);
  await page.mouse.down();
  await page.mouse.move(start.x + 12, start.y + 8, { steps: 3 });
  const end = await to();
  await page.mouse.move(end.x, end.y, { steps: 5 });
  await look?.();
  await page.mouse.up();
}
const edge = (locator, where) => async () => {
  const { x, y, width, height } = await locator.boundingBox();
  return { x: x + width / 2, y: where === 'top' ? y + 4 : y + height - 4 };
};
const ghost = (page) => page.locator('.ghost');

test('somebody makes a type with a repeated group, publishes it and writes one', async ({ page, browserName }) => {
  const { label: called, name } = await open(page, browserName);
  await kind(page, 'Short text').click();
  await expect(label(page)).toHaveValue('Short text');
  // The name is typed right away, and the form says it at once.
  await expect(label(page)).toBeFocused();
  await page.keyboard.type('Country');
  await expect(card(page, 'Short text').locator('.card-face label')).toHaveText('Country');
  await kind(page, 'List').click();
  await expect(label(page)).toHaveValue('List');
  await page.keyboard.type('Days');
  await label(page).press('Tab');
  await has(page, 'Country Days()');
  await page.getByRole('button', { name: 'Publish', exact: true }).click();
  await expect(page.getByRole('dialog')).toContainText('Not ready to publish yet');
  await expect(page.getByRole('dialog')).toContainText('It needs a field in it.');
  await page.getByRole('dialog').getByRole('link', { name: 'Days' }).click();

  await drag(page, kind(page, 'Short text'), () => middle(card(page, 'Days').getByRole('button', { name: 'Put fields here' })), async () => {
    await expect(ghost(page)).toHaveText('Short textIn Days: First');
  });
  await expect(label(page)).toHaveValue('Short text');
  await label(page).fill('Where');
  await kind(page, 'Formatted text').click();
  await expect(label(page)).toHaveValue('Formatted text');
  await label(page).fill('What we do');
  await face(page, 'Days').click();
  await expect(label(page)).toHaveValue('Days');
  await page.getByText('More', { exact: true }).click();
  await page.getByLabel('What the button says').fill('Add a day');
  await page.getByLabel('What the button says').press('Tab');
  await expect(card(page, 'Days').locator('.card-adds')).toHaveText('Add a day');
  await has(page, 'Country Days(Where What we do)');

  await press(page, 'Publish');
  await notice(page).toContainText(`${called} is published`);
  await press(page, 'Write one');
  await expect(page.locator('c-editor[data-ready]')).toBeAttached();
  await page.getByRole('textbox', { name: 'Title' }).fill('A week by the fjord');
  await page.getByLabel('Country').fill('Norway');
  await press(page, 'Add a day');
  await page.getByLabel('Where', { exact: true }).fill('The harbour');
  await page.getByRole('textbox', { name: 'What we do' }).click();
  await page.keyboard.type('We walk up to the old town.');
  await expect(page.locator('[data-save]')).toHaveText('Saved');
  const entry = await api(page, 'GET', `/entries/${new URL(page.url()).pathname.split('/').at(-1)}`);
  expect(entry.type).toBe(name);
  expect(entry.fields.country).toBe('Norway');
  expect(entry.fields.days[0].where).toBe('The harbour');
  expect(JSON.stringify(entry.fields.days[0].what_we_do)).toContain('old town');
});

test('fields are dragged with the mouse, into lists and out of them, and the ghost says where they land', async ({ page, browserName }) => {
  await open(page, browserName, [text('One'), text('Two'), list('Days', [text('In')]), { type: 'flexible_content', label: 'Parts', layouts: [{ label: 'Words', fields: [text('Said')] }, { label: 'View', fields: [text('Seen')] }] }]);
  await page.setViewportSize({ width: 1360, height: 1500 });
  await has(page, 'One Two Days(In) Parts(Words(Said) View(Seen))');
  await drag(page, grip(page, 'Two'), edge(card(page, 'One'), 'top'), () => expect(ghost(page)).toHaveText('TwoFirst'));
  await has(page, 'Two One Days(In) Parts(Words(Said) View(Seen))');
  await drag(page, grip(page, 'One'), edge(card(page, 'In'), 'bottom'), () => expect(ghost(page)).toHaveText('OneIn Days: After In'));
  await has(page, 'Two Days(In One) Parts(Words(Said) View(Seen))');
  await expect(page.locator('[data-moved]')).toHaveText('One: 2 of 2 in Days');
  await drag(page, grip(page, 'In'), edge(card(page, 'Two'), 'bottom'), () => expect(ghost(page)).toHaveText('InAfter Two'));
  await has(page, 'Two In Days(One) Parts(Words(Said) View(Seen))');
  // A kind of row only goes among the others.
  await drag(page, grip(page, 'View'), edge(card(page, 'Words'), 'top'), () => expect(ghost(page)).toHaveText('View +1In Parts: First'));
  await has(page, 'Two In Days(One) Parts(View(Seen) Words(Said))');
  // Nothing new lands beside the form, and Escape lets go of what is held.
  await drag(page, kind(page, 'Number'), () => middle(kind(page, 'Date')), () => expect(ghost(page)).toHaveText('NumberDrag it into the form'));
  await drag(page, grip(page, 'Two'), edge(card(page, 'Days'), 'bottom'), () => page.keyboard.press('Escape'));
  await expect(ghost(page)).toHaveCount(0);
  await has(page, 'Two In Days(One) Parts(View(Seen) Words(Said))');
});

test('buttons and keys do all of it, and every step can be taken back', async ({ page, browserName }) => {
  await open(page, browserName, [text('One'), list('Days', [text('In')]), text('Two')]);
  await act(page, 'One', 'Add below');
  await page.getByRole('dialog').getByRole('button', { name: 'Yes or no' }).click();
  await expect(label(page)).toHaveValue('Yes or no');
  await has(page, 'One Yes or no Days(In) Two');
  await act(page, 'Two', 'Duplicate');
  await has(page, 'One Yes or no Days(In) Two Two');
  await act(page, 'Yes or no', 'Take away');
  await has(page, 'One Days(In) Two Two');
  await page.locator('c-toasts').getByRole('button', { name: 'Undo' }).click();
  await has(page, 'One Yes or no Days(In) Two Two');
  await page.getByRole('button', { name: 'Undo', exact: true }).first().click();
  await has(page, 'One Yes or no Days(In) Two');

  await grip(page, 'Two').focus();
  await page.keyboard.press('ArrowRight');
  await has(page, 'One Yes or no Days(In Two)');
  await expect(grip(page, 'Two')).toBeFocused();
  await page.keyboard.press('ArrowUp');
  await has(page, 'One Yes or no Days(Two In)');
  await expect(page.locator('[data-moved]')).toHaveText('Two: 1 of 2 in Days');
  await page.keyboard.press('ArrowLeft');
  await has(page, 'One Yes or no Days(In) Two');
  for (const expected of ['One Yes or no Days(Two In)', 'One Yes or no Days(In Two)']) {
    await page.keyboard.press(`${MOD}+z`);
    await has(page, expected);
    // The field is drawn again in another list, and whoever uses the keys is still at it.
    await expect(grip(page, 'Two')).toBeFocused();
  }
  await page.keyboard.press(`${MOD}+Shift+z`);
  await has(page, 'One Yes or no Days(Two In)');
  // The steps are there after the page is loaded again.
  await page.reload();
  await page.getByRole('button', { name: 'Undo', exact: true }).first().click();
  await has(page, 'One Yes or no Days(In Two)');

  // Choosing with the keyboard goes to the settings, and Escape goes back.
  await face(page, 'One').focus();
  await page.keyboard.press('Enter');
  await expect(label(page)).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(face(page, 'One')).toBeFocused();
  await expect(label(page)).toHaveCount(0);
});

test('only kinds that somebody can fill in are offered, and a field that is another one keeps it', async ({ page, browserName }) => {
  await open(page, browserName, [text('One'), { type: 'file', label: 'Papers' }]);
  await expect(kind(page, 'Picture')).toBeVisible();
  // The library only takes pictures.
  await expect(kind(page, 'File')).toHaveCount(0);
  await act(page, 'One', 'Add below');
  await expect(page.getByRole('dialog').getByRole('button', { name: 'Picture', exact: true })).toBeVisible();
  await expect(page.getByRole('dialog').getByRole('button', { name: 'File', exact: true })).toHaveCount(0);
  await page.keyboard.press('Escape');
  const names = page.locator('[data-settings] select').first().locator('option');
  await face(page, 'One').click();
  await expect(names.filter({ hasText: /^Picture$/ })).toHaveCount(1);
  await expect(names.filter({ hasText: /^File$/ })).toHaveCount(0);
  await face(page, 'Papers').click();
  await expect(label(page)).toHaveValue('Papers');
  await expect(names.filter({ hasText: /^File$/ })).toHaveCount(1);
});

test('a color is chosen or written, and both say the same', async ({ page, browserName }) => {
  const { name } = await open(page, browserName, [{ type: 'color', label: 'Paint' }], { publishes: true });
  const pick = (picker, color) => picker.evaluate((input, color) => {
    input.value = color;
    for (const type of ['input', 'change']) input.dispatchEvent(new Event(type, { bubbles: true }));
  }, color);
  await face(page, 'Paint').click();
  const start = page.locator('#set-default');
  await page.locator('[data-settings] summary', { hasText: 'More' }).click();
  await pick(page.locator('[data-settings]').getByLabel(/: choose a color$/), '#2a7f62');
  await expect(start).toHaveValue('#2a7f62');
  await expect.poll(async () => JSON.stringify(await api(page, 'GET', `/content-types/${name}`))).toContain('#2a7f62');
  await publish(page);
  await press(page, 'Write one');
  await expect(page.locator('c-editor[data-ready]')).toBeAttached();
  const code = page.getByLabel('Paint', { exact: true });
  const picker = page.getByLabel('Paint: choose a color');
  await code.fill('#c03');
  await expect(picker).toHaveValue('#cc0033');
  await code.fill('red');
  await expect(page.getByText('Press the square to choose a color')).toBeVisible();
  await expect(picker).toHaveClass(/is-none/);
  await pick(picker, '#112233');
  await expect(code).toHaveValue('#112233');
  await expect(picker).not.toHaveClass(/is-none/);
  await expect(page.locator('[data-save]')).toHaveText('Saved');
  const entry = await api(page, 'GET', `/entries/${new URL(page.url()).pathname.split('/').at(-1)}`);
  expect(entry.fields.paint).toBe('#112233');
});

test('choices are typed one after another, pasted, sorted and taken away', async ({ page, browserName }) => {
  const { name } = await open(page, browserName, [{ type: 'select', label: 'How hard', choices: [] }]);
  await face(page, 'How hard').click();
  const choices = page.locator('.choice-row input');
  const all = () => choices.evaluateAll((inputs) => inputs.map(({ value }) => value));
  const stored = async () => page.evaluate(() => JSON.parse(document.querySelector('[data-row]').dataset.row).choices?.map(({ value, label }) => `${value}=${label}`));
  await choices.first().fill('Easy');
  await choices.first().press('Enter');
  await expect(choices).toHaveCount(2);
  await expect(choices.nth(1)).toBeFocused();
  await page.keyboard.type('Hard');
  await page.keyboard.press('Enter');
  await expect(choices.nth(2)).toBeFocused();
  await page.keyboard.type('Hardest');
  await label(page).click();
  await expect.poll(stored).toEqual(['easy=Easy', 'hard=Hard', 'hardest=Hardest']);
  // Nobody else changed anything meanwhile, so nobody is told so.
  await expect(page.locator('.toast')).toHaveCount(0);
  await choices.nth(1).evaluate((input) => {
    const data = new DataTransfer();
    data.setData('text/plain', 'So so\nWet\n');
    input.focus();
    const event = new ClipboardEvent('paste', { bubbles: true, cancelable: true });
    Object.defineProperty(event, 'clipboardData', { value: data });
    input.dispatchEvent(event);
  });
  await expect.poll(stored).toEqual(['easy=Easy', 'hard=Hard', 'so_so=So so', 'wet=Wet', 'hardest=Hardest']);
  await drag(page, page.locator('.choice-row').last().locator('.grip'), edge(page.locator('.choice-row').first(), 'top'));
  await expect.poll(stored).toEqual(['hardest=Hardest', 'easy=Easy', 'hard=Hard', 'so_so=So so', 'wet=Wet']);
  await page.getByRole('button', { name: 'Take away Wet' }).click();
  await expect.poll(all).toEqual(['Hardest', 'Easy', 'Hard', 'So so']);
  await expect.poll(stored).toEqual(['hardest=Hardest', 'easy=Easy', 'hard=Hard', 'so_so=So so']);
  await expect(card(page, 'How hard').locator('option')).toHaveText(['Choose', 'Hardest', 'Easy', 'Hard', 'So so']);
  expect(name).toBeTruthy();
});

test('taking a field away that is written in says what goes, and it comes back with all of it', async ({ page, browserName }) => {
  const { name } = await open(page, browserName, [text('Phone'), text('City')], { publishes: true });
  const entry = await api(page, 'POST', `/content/${name}`, { title: 'One', fields: { phone: '555 0100', city: 'Bergen' } });
  await act(page, 'Phone', 'Take away');
  await expect(page.locator('.toast')).toContainText('what is written in it is kept');
  await has(page, 'City');
  await press(page, 'Publish');
  const dialog = page.getByRole('dialog');
  await expect(dialog).toContainText('Something goes from what is already written');
  await expect(dialog.locator('li')).toHaveText('PhoneWritten in 1 of them');
  await dialog.getByRole('button', { name: 'Publish' }).click();
  await notice(page).toContainText('is published');
  expect((await api(page, 'GET', `/entries/${entry.id}`)).fields.phone).toBeUndefined();
  await page.getByRole('button', { name: /Bring back.*Phone/ }).click();
  await has(page, 'City Phone');
  await press(page, 'Publish');
  await notice(page).toContainText('is published');
  expect((await api(page, 'GET', `/entries/${entry.id}`)).fields.phone).toBe('555 0100');
  // Its name in code stays, whatever people call it.
  await face(page, 'Phone').click();
  await label(page).fill('Telephone');
  await page.getByText('More', { exact: true }).click();
  await expect(page.getByLabel('Name in code')).toHaveValue('phone');
  await expect(page.getByLabel('Name in code')).toHaveAttribute('readonly', '');
});

test('two who work on the same form see what the other does, and nothing is written over silently', async ({ page, browser, browserName }) => {
  const { name } = await open(page, browserName, [text('One'), text('Two')]);
  const other = await browser.newContext({ viewport: { width: 1360, height: 900 } });
  const theirs = await other.newPage();
  await join(theirs, browserName, 'administrator', 'Olga Other');
  await theirs.goto(`/dashboard/types/${name}`);
  await act(page, 'One', 'Duplicate');
  await has(theirs, 'One One Two');
  for (const one of [page, theirs]) {
    await face(one, 'Two').click();
    await expect(label(one)).toHaveValue('Two');
  }
  // They begin to write, and somebody else is quicker.
  await label(page).fill('Mine');
  await label(theirs).fill('Theirs');
  await label(theirs).press('Tab');
  await has(page, 'One One Theirs');
  await expect(label(page)).toHaveValue('Mine');
  await label(page).press('Tab');
  await expect(page.locator('.toast')).toContainText('Somebody else had just written “Theirs” there');
  await has(theirs, 'One One Mine');
  await expect(label(theirs)).toHaveValue('Mine');
  await act(page, 'Mine', 'Take away');
  await expect(theirs.locator('[data-settings]')).toContainText('This field is gone');
  await expect(theirs.locator('[data-moved]')).toHaveText('Somebody took this field away.');
  await other.close();
});

test('on a phone, fields are added in a window and changed below the form', async ({ page, browserName }) => {
  await open(page, browserName, [text('One'), list('Days', [text('In')])]);
  await page.setViewportSize(PHONE);
  // The way back says its whole name or only has its arrow, and never half a word.
  const back = page.locator('.topbar .crumbs a:visible');
  await expect(back).toBeVisible();
  expect(await back.evaluate((link) => { const [outer, name] = [link, link.lastElementChild].map((one) => one.getBoundingClientRect()); return name.top >= outer.bottom - 1 || name.right <= outer.right + 1; })).toBe(true);
  await expect(page.locator('.type-kinds')).toBeHidden();
  await page.getByRole('button', { name: 'Add a field', exact: true }).last().click();
  await page.getByRole('dialog').getByRole('button', { name: 'Number' }).click();
  await has(page, 'One Days(In) Number');
  const settings = page.locator('[data-settings]');
  await expect(settings).toHaveCSS('position', 'fixed');
  await label(page).fill('Price');
  await label(page).press('Enter');
  await has(page, 'One Days(In) Price');
  await expect(card(page, 'Price')).toBeInViewport();
  const [above, below] = [await card(page, 'Price').boundingBox(), await settings.boundingBox()];
  expect(above.y + above.height).toBeLessThanOrEqual(below.y);
  // Whatever is chosen is seen above its settings, also when the page is loaded with it and when the window gets narrow.
  const isAbove = () => expect.poll(async () => {
    const [name, sheet] = [await face(page, 'Days').boundingBox(), await settings.boundingBox()];
    return name.y >= 50 && name.y + 40 <= sheet.y;
  }).toBe(true);
  await face(page, 'Days').press('Enter');
  await expect(label(page)).toHaveValue('Days');
  await isAbove();
  await page.evaluate(() => scrollTo(0, 0));
  // WebKit can run a page's scripts before its styles are there, and without them the form is many times longer.
  await page.route('**/*.css*', async (route) => { await new Promise((later) => setTimeout(later, 500)); await route.continue(); });
  await page.reload();
  await isAbove();
  await page.unroute('**/*.css*');
  await page.setViewportSize({ width: 1360, height: 900 });
  // A browser only says that the window got narrow when it has drawn it wide in between.
  await page.evaluate(() => new Promise((drawn) => {
    const wide = () => (innerWidth === 1360 ? requestAnimationFrame(drawn) : requestAnimationFrame(wide));
    wide();
  }));
  await page.evaluate(() => scrollTo(0, 0));
  await page.setViewportSize(PHONE);
  await isAbove();
  await page.getByRole('link', { name: 'Close' }).click();
  await expect(settings).toHaveCSS('position', 'static');
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(PHONE.width);
  for (const button of await page.locator('.type-form').getByRole('button').all()) {
    const { width, height } = await button.boundingBox();
    if (!(await button.evaluate((one) => one.matches('.card-plus')))) expect(Math.min(width, height), await button.getAttribute('aria-label')).toBeGreaterThanOrEqual(43.9);
  }
});

test('a finger drags a field by its grip, and scrolls with the rest', async ({ page, browserName }) => {
  await open(page, browserName, [text('One'), text('Two'), text('Three')]);
  await page.setViewportSize(PHONE);
  await expect(grip(page, 'Three')).toHaveCSS('touch-action', 'none');
  await grip(page, 'Three').scrollIntoViewIfNeeded();
  const touch = (type, { x, y }) => grip(page, 'Three').evaluate((one, [type, clientX, clientY]) => one.dispatchEvent(new PointerEvent(type, {
    pointerId: 7, pointerType: 'touch', isPrimary: true, button: type === 'pointermove' ? -1 : 0, buttons: type === 'pointerup' ? 0 : 1, clientX, clientY, bubbles: true, cancelable: true,
  })), [type, x, y]);
  const from = await middle(grip(page, 'Three'));
  await touch('pointerdown', from);
  await touch('pointermove', { x: from.x, y: from.y - 20 });
  const end = await edge(card(page, 'One'), 'bottom')();
  await touch('pointermove', end);
  await expect(ghost(page)).toHaveText('ThreeAfter One');
  await touch('pointerup', end);
  await has(page, 'One Three Two');
});

test('only those who may change the site make types, and the pages are easy to use for everybody', async ({ page, browserName }) => {
  const who = `Tina ${code()}`;
  const { name, label: called } = await open(page, browserName, [text('One', { help: 'A few words', required: true }), list('Days', [{ type: 'rich_text', label: 'Text' }]), { type: 'image', label: 'Photo' }, { type: 'select', label: 'Kind', choices: ['A', 'B'].map((label) => ({ label })) }], { who });
  await check(page, 'type');
  await face(page, 'Kind').click();
  await expect(label(page)).toHaveValue('Kind');
  await page.getByText('More', { exact: true }).click();
  await check(page, 'type-field');
  await page.getByRole('link', { name: 'Close' }).click();
  await page.goto(`/dashboard/types/${name}/history`);
  await expect(page.getByRole('listitem').filter({ hasText: 'Changed the draft: added One, Days, Photo, Kind' })).toBeVisible();
  await check(page, 'type-history');
  await send(page, name, 'edit', { edits: JSON.stringify([{ do: 'move_field', field: 'photo', at: { before: 'one' } }]) });
  await send(page, name, 'edit', { edits: JSON.stringify([{ do: 'set_type', only_inside: true }]) });
  await page.reload();
  await expect(page.getByRole('listitem').filter({ hasText: 'Changed the draft: moved Photo' })).toBeVisible();
  await expect(page.getByRole('listitem').filter({ hasText: 'Changed the draft: ' }).first()).toContainText('pages of their own');
  await page.goto('/dashboard/types');
  await expect(page.getByRole('listitem').filter({ hasText: called })).toContainText('Draft');
  await check(page, 'types');
  // Other tests write in the log at the same time.
  await page.goto('/dashboard/log');
  await page.getByLabel('Who').selectOption(who);
  await expect(page.getByRole('link', { name: called }).first()).toHaveAttribute('href', `/dashboard/types/${name}`);
});

test('an editor finds no page for content types', async ({ page, browserName }) => {
  await join(page, browserName, 'editor', 'Eddie Editor');
  await expect(page.getByRole('link', { name: 'Content types' })).toHaveCount(0);
  await page.goto('/dashboard/types');
  await heading(page, 'You can’t do this');
});
