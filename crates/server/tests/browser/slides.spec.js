// Slides that turn: by themselves, by a finger, the mouse, the keyboard and the buttons, and that nobody loses anything without
// scripts or with less motion. The numbers and the HTML are tested in Rust.
import { END, api, build, element, publish, visitor } from './building.js';
import { check, expect, join, PHONE, test } from './support.js';

const NAMES = ['One', 'Two', 'Three', 'Four'];
const slide = (words) => element('container', {}, [element('paragraph', { text: words }), element('button', { text: `More about ${words}`, link: `#${words}` })], { base: { minHeight: '200px' } });
const carousel = (props, names = NAMES, style) => element('carousel', { label: 'What we bake', ...props }, names.map(slide), style);

const make = async (page, root) => {
  const { id } = await api(page, 'POST', '/content/page', { title: 'Our bakery', slug: `slides-${crypto.randomUUID()}`, content: { root } });
  return publish(page, id);
};
/** What can be seen in the row, from its start. */
const seen = (site) => site.locator('.track').evaluate((track) => {
  const row = track.getBoundingClientRect();
  const isBackwards = getComputedStyle(track).direction === 'rtl';
  return [...track.children].map((one) => [one.getBoundingClientRect(), one])
    .filter(([{ left, right }]) => left > row.left - 2 && right < row.right + 2)
    .sort(([one], [other]) => (one.left - other.left) * (isBackwards ? -1 : 1))
    .map(([, one]) => one.querySelector('p').textContent);
});
/** Each turn, as the page has had it. */
const inOrder = (site, words) => expect.poll(() => seen(site)).toEqual(words);
/** Which one is next, from the moment when a turn begins: the slides themselves are on their way for a while. */
const goal = (site) => site.locator('.dots [aria-current="true"]').getAttribute('aria-label');
const button = (site, name) => site.getByRole('button', { name, exact: true });

/** A finger, as the browser tells of one. */
const finger = (site) => site.locator('.track').evaluate((track) => {
  window.finger = (type, x, y, at) => (type === 'pointerdown' ? track : window).dispatchEvent(Object.defineProperty(new PointerEvent(type, { bubbles: true, isPrimary: true, pointerId: 7, pointerType: 'touch', clientX: x, clientY: y, button: 0 }), 'timeStamp', { value: at }));
});
const touches = (site, type, x, at) => site.evaluate(([type, x, at]) => { window.finger(type, x, 100, at); }, [type, x, at]);
const placeOf = (site, words) => site.locator('.track > :not([inert])', { hasText: words }).first().evaluate((one) => one.getBoundingClientRect().left);

test('as many as fit, on each width, and it goes round', async ({ page, browser, browserName }, info) => {
  await join(page, browserName, 'administrator', 'Kari Baker');
  const address = await make(page, [carousel({})]);
  const { page: site, context, problems } = await visitor(browser, info);
  await site.goto(address);
  await inOrder(site, ['One', 'Two', 'Three']);
  await button(site, 'Back').click();
  await inOrder(site, ['Four', 'One', 'Two']);
  await button(site, 'Forward').click();
  await button(site, 'Forward').click();
  await inOrder(site, ['Two', 'Three', 'Four']);
  await button(site, 'Slide 4 / 4').click();
  await inOrder(site, ['Four', 'One', 'Two']);
  await expect(button(site, 'Slide 4 / 4')).toHaveAttribute('aria-current', 'true');
  await site.setViewportSize({ width: 900, height: 800 });
  await inOrder(site, ['Four', 'One']);
  await site.setViewportSize(PHONE);
  await inOrder(site, ['Four']);
  expect(await site.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBe(0);
  await site.setViewportSize({ width: 1200, height: 800 });
  await check(site, 'carousel');
  expect(problems).toEqual([]);
  await context.close();
});

test('what hangs out below a slide is drawn whole', async ({ page, browser, browserName }, info) => {
  await join(page, browserName, 'administrator', 'Kari Baker');
  // Heights that end between two pixels, which is where a browser can cut off the frame.
  const address = await make(page, [200.6, 210.6, 220.6, 230.6, 240.6].map((height) => element('carousel', { label: `${height}` }, NAMES.map((words) =>
    element('container', {}, [element('paragraph', { text: words })], { base: { minHeight: `${height}px`, borderWidth: '1px', borderColor: 'color.text', radius: '10px' } })))));
  const { page: site, context, problems } = await visitor(browser, info);
  await site.goto(address);
  expect(problems).toEqual([]);
  for (const row of await site.locator('.track.is-on').all()) {
    await row.scrollIntoViewIfNeeded();
    const { x, y, width, height } = await row.boundingBox();
    const picture = () => site.screenshot({ clip: { x: Math.ceil(x) + 2, y: Math.floor(y) - 8, width: Math.floor(width) - 4, height: Math.ceil(height) + 20 } });
    const shown = await picture();
    await row.evaluate((one) => { one.style.overflow = 'visible'; });
    expect(shown.equals(await picture())).toBe(true);
    await row.evaluate((one) => { one.style.overflow = ''; });
  }
  await context.close();
});

test('it turns by itself, waits while somebody points at it, and stops for whoever asks', async ({ page, browser, browserName }, info) => {
  await join(page, browserName, 'administrator', 'Kari Baker');
  const address = await make(page, [carousel({ every: 5 })]);
  const { page: site, context, problems } = await visitor(browser, info);
  await site.clock.install();
  await site.goto(address);
  await inOrder(site, ['One', 'Two', 'Three']);
  const turn = async (seconds) => { await site.clock.runFor(seconds * 1000); };
  // A browser says in its own time that the slides are on the screen, and they wait for that.
  await expect.poll(async () => { await turn(1); return seen(site); }).toEqual(['Two', 'Three', 'Four']);
  await site.locator('.track').hover();
  await turn(30);
  expect(await goal(site)).toBe('Slide 2 / 4');
  await inOrder(site, ['Two', 'Three', 'Four']);
  await site.mouse.move(2, 2);
  await turn(6);
  await inOrder(site, ['Three', 'Four', 'One']);
  const stop = button(site, 'Stop the slides');
  await stop.focus();
  await site.keyboard.press('Enter');
  await expect(stop).toHaveAttribute('aria-pressed', 'true');
  await stop.evaluate((one) => one.blur());
  await turn(30);
  expect(await goal(site)).toBe('Slide 3 / 4');
  await inOrder(site, ['Three', 'Four', 'One']);
  expect(problems).toEqual([]);
  await context.close();
});

test('nothing moves by itself with less motion, and without scripts it is a row to scroll', async ({ page, browser, browserName }, info) => {
  await join(page, browserName, 'administrator', 'Kari Baker');
  const address = await make(page, [carousel({ every: 1 })]);
  const calm = await visitor(browser, info, { reducedMotion: 'reduce' });
  await calm.page.clock.install();
  await calm.page.goto(address);
  // The browser has told the slides that they are seen, as it tells this one after them.
  await calm.page.locator('.track').evaluate((track) => new Promise((done) => { new IntersectionObserver(done).observe(track); }).then(() => null));
  await calm.page.clock.runFor(6500);
  expect(await goal(calm.page)).toBe('Slide 1 / 4');
  await inOrder(calm.page, ['One', 'Two', 'Three']);
  await button(calm.page, 'Forward').click();
  await calm.page.clock.runFor(100);
  await inOrder(calm.page, ['Two', 'Three', 'Four']);
  await expect(button(calm.page, 'Stop the slides')).toBeHidden();
  await calm.context.close();
  const { page: site, context } = await visitor(browser, info, { javaScriptEnabled: false });
  await site.goto(address);
  await expect(site.locator('.c-carousel').getByRole('button')).toHaveCount(0);
  expect(await site.locator('.track').evaluate((one) => [one.children.length, one.scrollWidth > one.clientWidth, getComputedStyle(one).overflowX])).toEqual([4, true, 'auto']);
  await context.close();
});

test('it follows a finger exactly, and a flick or half a slide turns it', async ({ page, browser, browserName }, info) => {
  await join(page, browserName, 'administrator', 'Kari Baker');
  const address = await make(page, [carousel({}, NAMES, { base: { slideGap: '21px' } })]);
  const { page: site, context, problems } = await visitor(browser, info);
  await site.goto(address);
  await inOrder(site, ['One', 'Two', 'Three']);
  // The page still scrolls up and down under the same finger.
  expect(await site.locator('.track').evaluate((one) => getComputedStyle(one).touchAction)).toMatch(/^pan-y/);
  await finger(site);
  const start = await placeOf(site, 'Two');
  await touches(site, 'pointerdown', 600, 0);
  for (const by of [-40, -90, 30]) {
    await touches(site, 'pointermove', 600 + by, 400);
    expect(await placeOf(site, 'Two')).toBeCloseTo(start + by, 0);
  }
  // Not half of it, and not fast: it goes back.
  await touches(site, 'pointerup', 630, 900);
  await inOrder(site, ['One', 'Two', 'Three']);
  const flick = async (from, to) => {
    await touches(site, 'pointerdown', from, 1000);
    await touches(site, 'pointermove', to, 1100);
    await touches(site, 'pointerup', to, 1120);
  };
  await flick(600, 540);
  await inOrder(site, ['Two', 'Three', 'Four']);
  await flick(540, 600);
  await inOrder(site, ['One', 'Two', 'Three']);
  // The browser took the finger for scrolling.
  await touches(site, 'pointerdown', 600, 2000);
  await touches(site, 'pointermove', 580, 2100);
  await touches(site, 'pointercancel', 580, 2110);
  await inOrder(site, ['One', 'Two', 'Three']);
  expect(problems).toEqual([]);
  await context.close();
});

test('the mouse drags it, and nobody is taken along a link by that', async ({ page, browser, browserName }, info) => {
  await join(page, browserName, 'administrator', 'Kari Baker');
  const address = await make(page, [carousel({})]);
  const { page: site, context } = await visitor(browser, info);
  await site.goto(address);
  const link = site.getByRole('link', { name: 'More about Two' });
  const { x, y, width, height } = await link.boundingBox();
  await site.mouse.move(x + width / 2, y + height / 2);
  await site.mouse.down();
  await site.mouse.move(x + width / 2 - 300, y + height / 2, { steps: 5 });
  await site.mouse.up();
  await inOrder(site, ['Two', 'Three', 'Four']);
  expect(new URL(site.url()).hash).toBe('');
  await link.click();
  await expect.poll(() => new URL(site.url()).hash).toBe('#Two');
  await context.close();
});

test('the keyboard reaches each slide once, and no copy', async ({ page, browser, browserName }, info) => {
  await join(page, browserName, 'administrator', 'Kari Baker');
  const address = await make(page, [carousel({}, NAMES.slice(0, 3)), element('paragraph', { text: 'After' })]);
  const { page: site, context } = await visitor(browser, info);
  await site.goto(address);
  await expect(site.locator('.track > [inert]')).toHaveCount(3);
  await expect(site.getByRole('group', { name: 'What we bake' }).getByRole('link')).toHaveCount(3);
  const track = site.locator('.track');
  await track.focus();
  await site.keyboard.press('ArrowRight');
  await inOrder(site, ['Two', 'Three', 'One']);
  await site.keyboard.press('ArrowLeft');
  await inOrder(site, ['One', 'Two', 'Three']);
  await context.close();
  const small = await visitor(browser, info, { viewport: PHONE });
  await small.page.goto(address);
  // What gets the focus is brought into sight.
  await small.page.getByRole('link', { name: 'More about Three' }).focus();
  await inOrder(small.page, ['Three']);
  await small.context.close();
});

test('from right to left it goes the other way, and it can end', async ({ page, browser, browserName }, info) => {
  await join(page, browserName, 'administrator', 'Kari Baker');
  const address = await make(page, [carousel({ around: 'ends' })]);
  const { page: site, context } = await visitor(browser, info);
  await site.route(address, async (route) => {
    const answer = await route.fetch();
    await route.fulfill({ response: answer, body: (await answer.text()).replace('dir="ltr"', 'dir="rtl"') });
  });
  await site.goto(address);
  await inOrder(site, ['One', 'Two', 'Three']);
  expect(await placeOf(site, 'One')).toBeGreaterThan(await placeOf(site, 'Two'));
  await expect(button(site, 'Back')).toBeDisabled();
  await expect(site.locator('.dots button')).toHaveCount(2);
  await button(site, 'Forward').click();
  await inOrder(site, ['Two', 'Three', 'Four']);
  await expect(button(site, 'Forward')).toBeDisabled();
  await expect(site.locator('.track > [inert]')).toHaveCount(0);
  await context.close();
});

test('somebody builds one, and it stands still there', async ({ page, browserName }) => {
  const it = await build(page, browserName, { root: [carousel({ every: 1 })] });
  await it.canvas.getByText('One', { exact: true }).dblclick();
  await page.keyboard.press(END);
  await page.keyboard.type(' more');
  const words = async () => (await api(page, 'GET', `/entries/${it.id}`)).content.root[0].slots.default[0].slots.default[0].props.text;
  await expect.poll(words).toBe('One more');
  await expect(it.canvas.locator('.track.is-on')).toHaveCount(0);
  await expect(it.canvas.locator('.dots button')).toHaveCount(4);
});
