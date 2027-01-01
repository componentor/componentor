// Questions that open, lengths of one's own, and where a tablet and a phone begin: as visitors have them, and as somebody chooses
// them in the panel. What is written and what the API gives is tested in Rust.
import { END, MOD, api, build, element, publish, visitor } from './building.js';
import { photo, put } from './pictures.js';
import { check, expect, join, PHONE, test } from './support.js';

const text = (words, style) => element('paragraph', { text: words }, undefined, style);
const part = (words, ...inside) => element('accordion-item', { text: words }, inside);
const section = (inside, base) => element('section', { width: 'wide' }, inside, base && { base });
const accordion = (props) => element('accordion', props, [part('Do you bake on Sundays?', text('Yes, from eight.')), part('Can I order a cake?', text('Two days before.')), part('Is there rye?', text('Always.'))]);
const make = async (page, root) => {
  const { id } = await api(page, 'POST', '/content/page', { title: 'Questions', slug: `exact-${crypto.randomUUID()}`, content: { root } });
  return publish(page, id);
};

test('questions open with the mouse, the keyboard and the search, one at a time, and without scripts', async ({ page, browser, browserName }, info) => {
  await join(page, browserName, 'administrator', 'Kari Baker');
  const address = await make(page, [section([element('heading', { level: 2, text: 'Questions' }), accordion({ open: 'first', together: 'one' })])]);
  for (const more of [{}, { javaScriptEnabled: false }, { viewport: PHONE, reducedMotion: 'reduce', colorScheme: 'dark' }]) {
    const { page: site, context, problems } = await visitor(browser, info, more);
    await site.goto(address);
    const [first, second] = [site.getByText('Yes, from eight.'), site.getByText('Two days before.')];
    await expect(first).toBeVisible();
    await expect(second).toBeHidden();
    await site.getByRole('heading', { level: 3, name: 'Can I order a cake?' }).click();
    await expect(second).toBeVisible();
    await expect(first).toBeHidden();
    await site.locator('summary', { hasText: 'Is there rye?' }).focus();
    await site.keyboard.press('Space');
    await expect(site.getByText('Always.')).toBeVisible();
    await expect(second).toBeHidden();
    // Every place to press is large enough for a finger.
    for (const one of await site.locator('summary').all()) expect((await one.boundingBox()).height).toBeGreaterThanOrEqual(44);
    if (more.javaScriptEnabled !== false) await check(site, 'questions', { widths: [(more.viewport ?? { width: 1200 }).width] });
    expect(problems).toEqual([]);
    await context.close();
  }
});

test('somebody writes a question right on the page, and nothing closes under them', async ({ page, browserName }) => {
  const it = await build(page, browserName, { root: [section([accordion({ together: 'one' })])] });
  await expect(it.canvas.getByText('Always.')).toBeVisible();
  const words = it.canvas.getByText('Is there rye?');
  await words.dblclick();
  await page.keyboard.press(END);
  await page.keyboard.type(' And oats?');
  await expect.poll(async () => (await it.stored())[0].at(-1).slice(2)[2].slice(0, 2)).toEqual(['accordion-item', 'Is there rye? And oats?']);
  await expect(it.canvas.getByText('Always.')).toBeVisible();
  // What is in a part is moved in and out like anything else.
  await it.drag(it.tile('Text'), it.canvas.getByText('Two days before.'), { y: 0.9 });
  await it.write('Or three.');
  await expect.poll(async () => (await it.stored())[0].at(-1).slice(2)[1].slice(2)).toEqual([['paragraph', 'Two days before.'], ['paragraph', 'Or three.']]);
});

test('a size, a line and a weight can be exactly as somebody writes them, on each width', async ({ page, browserName }) => {
  const it = await build(page, browserName, { root: [section([element('heading', { level: 2, text: 'Rye' })])] });
  const heading = it.canvas.getByRole('heading', { name: 'Rye' });
  await heading.click();
  await it.panel.getByRole('tab', { name: 'Style' }).click();
  const own = async (label, typed) => {
    await it.panel.getByLabel(label, { exact: true }).selectOption({ label: 'Your own' });
    const field = it.panel.locator(`[data-field="${label}"]`).getByLabel('Your own');
    await expect(field).toBeFocused();
    await field.fill(typed);
    await field.press('Enter');
  };
  await own('Size', '61px');
  await own('Line height', '1.1em');
  await own('Weight', '550');
  await it.saved();
  const styleOf = async () => (await api(page, 'GET', `/entries/${it.id}`)).content.root[0].slots.default[0].style;
  expect(await styleOf()).toEqual({ base: { fontSize: '61px', lineHeight: '1.1em', fontWeight: 550 } });
  expect(await heading.evaluate((one) => { const { fontSize, lineHeight, fontWeight } = getComputedStyle(one); return [fontSize, Number.parseFloat(lineHeight).toFixed(1), fontWeight]; })).toEqual(['61px', '67.1', '550']);
  // A step is still one press away, and what can't be is told and not stored.
  await it.panel.getByLabel('Line height', { exact: true }).selectOption('1.5');
  await it.panel.getByRole('radio', { name: 'Phone', exact: true }).check({ force: true });
  await own('Size', '9 parsecs');
  await expect(it.panel.locator('[aria-invalid="true"]')).toHaveValue('9 parsecs');
  await own('Size', '9vw');
  await it.saved();
  expect(await styleOf()).toEqual({ base: { fontSize: '61px', lineHeight: 1.5, fontWeight: 550 }, phone: { fontSize: '9vw' } });
  await page.keyboard.press(`${MOD}+e`);
  await expect(it.code).toHaveValue(/style\.phone="fontSize: 9vw"/);
});

test('the page here changes where the design says that a tablet and a phone begin', async ({ page, browserName }) => {
  const it = await build(page, browserName, { root: [section([element('paragraph', { text: 'Rye' }, undefined, { base: { fontSize: '30px' }, tablet: { fontSize: '20px' }, phone: { fontSize: '10px' } })])] });
  const size = () => it.canvas.getByText('Rye').evaluate((one) => [innerWidth, getComputedStyle(one).fontSize]);
  const look = async (name) => {
    await page.locator(`.build-widths [value="${name}"], [name="width"][value="${name}"]`).first().check({ force: true });
    await expect.poll(async () => (await size())[1]).toBe({ base: '30px', tablet: '20px', phone: '10px' }[name]);
    return (await size())[0];
  };
  expect(await look('tablet')).toBe(820);
  await page.getByRole('tab', { name: 'Design' }).click();
  await page.getByText('Screens', { exact: true }).click();
  const field = (name) => page.locator(`[data-token="screen.${name}"] input`);
  const set = async (name, value) => { await field(name).fill(value); await field(name).press('Enter'); };
  // A phone is never as wide as a tablet.
  await set('phone', '1024');
  await expect(field('phone')).toHaveAttribute('aria-invalid', 'true');
  await set('phone', '900');
  expect(await look('tablet')).toBeGreaterThanOrEqual(900);
  expect(await look('phone')).toBe(390);
  await set('phone', '350');
  expect(await look('phone')).toBe(349);
  await set('tablet', '1300');
  expect(await look('base')).toBeGreaterThanOrEqual(1300);
});

test('a card stands over the edge of the section above, also when that has a picture behind', async ({ page, browser, browserName }, info) => {
  await join(page, browserName, 'administrator', 'Kari Baker');
  const bread = await put(page, photo('bread.png', { width: 1600, height: 800 }));
  const card = (words, margins) => element('container', {}, [text(words)], { base: { background: '#ffffff', paddingBlock: '30px', ...margins } });
  const address = await make(page, [
    section([text('Bread'), card('From above', { marginBlockEnd: '-180px', maxWidth: '300px' })], { backPicture: bread.id, paddingBlockStart: '500px', paddingBlockEnd: '100px' }),
    section([card('From below', { marginBlockStart: '-300px', maxWidth: '200px', alignSelf: 'end' })], { background: '#0a0118', paddingBlockEnd: '400px' }),
  ]);
  const { page: site, context } = await visitor(browser, info);
  await site.goto(address);
  for (const words of ['From above', 'From below']) {
    const isOnTop = await site.locator('.c-container', { hasText: words }).evaluate((one) => {
      one.scrollIntoView({ block: 'center' });
      const { left, top, width, height } = one.getBoundingClientRect();
      return [[left + 4, top + 4], [left + Math.min(width, 190) - 4, top + height - 4]].map(([x, y]) => one.contains(document.elementFromPoint(x, y)));
    });
    expect(isOnTop, words).toEqual([true, true]);
  }
  await context.close();
});
