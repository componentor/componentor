// How things move, for visitors and where somebody builds. What is written and what the API gives is tested in Rust. Here a real
// browser moves it: what waits, what never does, and that nothing is lost for whoever has asked for less motion or has no scripts.
import { MOD, api, build, element, go, on, publish, visitor } from './building.js';
import { photo, put } from './pictures.js';
import { check, expect, join, PHONE, test } from './support.js';

const text = (words, motion, more) => element('paragraph', { text: words }, undefined, { ...(motion && { motion }), ...more });
const section = (inside, motion) => element('section', { width: 'wide' }, inside, motion && { motion });
const tall = (words) => text(words, null, { base: { marginBlockEnd: '120vh' } });
const MOVING = { contextOptions: { reducedMotion: 'no-preference' } };

const make = async (page, root, more = {}) => {
  const { id } = await api(page, 'POST', '/content/page', { title: 'Our bakery', slug: `moves-${crypto.randomUUID()}`, content: { root }, ...more });
  return { id, address: await publish(page, id) };
};
const seen = (locator) => locator.evaluate((one) => getComputedStyle(one).opacity);
/** Everything that moved on the page has come to its end. */
const isStill = (page) => page.evaluate(() => Promise.allSettled(document.getAnimations().filter(({ timeline }) => timeline === document.timeline).map(({ finished }) => finished)).then(() => true));
/** Write down how each thing begins, right when its animation does. */
const noteStarts = (page) => page.addInitScript(() => {
  window.starts = [];
  document.addEventListener('animationstart', ({ target, animationName }) => {
    const [first] = target.getAnimations().find((one) => one.animationName === animationName).effect.getKeyframes();
    const { animationDelay, animationDuration } = getComputedStyle(target);
    window.starts.push({ words: target.textContent.trim().slice(0, 20), translate: first.translate, scale: first.scale, opacity: first.opacity, delay: animationDelay, duration: animationDuration });
  });
});

test.describe('for visitors', () => {
  test('what is below the window waits until it is seen, and the first screen never does', async ({ page, browser, browserName }, info) => {
    await join(page, browserName, 'administrator', 'Kari Baker');
    const { address } = await make(page, [section([
      text('First', { seen: 'fade' }), tall('Then'),
      text('Later', { seen: 'from-below', speed: 'speed.slow', delay: 'delay.short' }),
    ])]);
    const { page: site, context, problems } = await visitor(browser, info);
    await noteStarts(site);
    const answer = await site.goto(address);
    const policy = answer.headers()['content-security-policy'];
    expect(policy).toMatch(/script-src 'sha256-[\w+/=]+'(;|$)/);
    expect(policy).not.toContain('unsafe');
    const [first, later] = ['First', 'Later'].map((words) => site.getByText(words, { exact: true }));
    expect(await seen(first)).toBe('1');
    expect(await seen(later)).toBe('0');
    await expect(first).not.toHaveClass(/m-waits|m-plays/);
    expect(await site.evaluate(() => window.starts)).toEqual([]);
    await later.scrollIntoViewIfNeeded();
    await expect(later).toHaveClass(/m-plays/);
    await isStill(site);
    expect(await seen(later)).toBe('1');
    const [start] = await site.evaluate(() => window.starts);
    expect(start).toMatchObject({ words: 'Later', opacity: '0', duration: '0.9s', delay: '0.15s' });
    // It's all one small script, in the page.
    const scripts = await site.locator('script:not([type])').allTextContents();
    expect(scripts).toHaveLength(1);
    expect(scripts[0].length).toBeLessThan(1_200);
    expect(problems).toEqual([]);
    await context.close();
  });

  test('without scripts, and with less motion, everything is there at once', async ({ page, browser, browserName }, info) => {
    await join(page, browserName, 'administrator', 'Kari Baker');
    const all = { seen: 'grow', each: true, hover: 'both' };
    const { address } = await make(page, [section([tall('Then'), text('Later', { seen: 'from-end', hover: 'lift' })]), section([text('One'), text('Two')], { ...all, hover: undefined })]);
    for (const more of [{ javaScriptEnabled: false }, { reducedMotion: 'reduce' }]) {
      const { page: site, context, problems } = await visitor(browser, info, more);
      await site.goto(address);
      for (const words of ['Later', 'One', 'Two']) {
        const one = site.getByText(words, { exact: true });
        expect(await seen(one), words).toBe('1');
        await expect(one).not.toHaveClass(/m-waits|m-plays/);
      }
      if (more.reducedMotion) {
        const later = site.getByText('Later', { exact: true });
        await later.hover();
        expect(await later.evaluate((one) => [getComputedStyle(one).translate, document.getAnimations().length])).toEqual(['none', 0]);
      }
      expect(problems).toEqual([]);
      await context.close();
    }
  });

  test('a page without motion has no script at all', async ({ page, browser, browserName }, info) => {
    await join(page, browserName, 'administrator', 'Kari Baker');
    const { address } = await make(page, [section([text('Bread', { hover: 'lift' })])]);
    const { page: site, context } = await visitor(browser, info);
    const answer = await site.goto(address);
    expect(answer.headers()['content-security-policy']).not.toContain('script-src');
    await expect(site.locator('script:not([type])')).toHaveCount(0);
    await context.close();
  });

  test('what is in it comes one after another, and never for longer than five seconds', async ({ page, browser, browserName }, info) => {
    await join(page, browserName, 'administrator', 'Kari Baker');
    const items = Array.from({ length: 10 }, (_, index) => text(`Item ${index}`));
    const { address } = await make(page, [section([tall('Then')]), section(items, { seen: 'from-start', each: true, delay: 'delay.long', speed: 'speed.slow' })]);
    const { page: site, context } = await visitor(browser, info, { viewport: { width: 1200, height: 1400 } });
    await noteStarts(site);
    await site.goto(address);
    await site.evaluate(() => scrollTo({ top: document.documentElement.scrollHeight, behavior: 'instant' }));
    await expect.poll(() => site.evaluate(() => window.starts.length)).toBe(10);
    const delays = (await site.evaluate(() => window.starts)).map(({ delay }) => Number.parseFloat(delay));
    expect(delays.slice(0, 3)).toEqual([0.4, 0.58, 0.76]);
    // The last ones come together.
    expect(delays[9]).toBe(delays[8]);
    expect(Math.max(...delays) + 0.9).toBeLessThan(5);
    await isStill(site);
    for (const item of await site.getByText(/^Item/).all()) expect(await seen(item)).toBe('1');
    await context.close();
  });

  test('from right to left, it comes from the other side', async ({ page, browser, browserName }, info) => {
    await join(page, browserName, 'administrator', 'Kari Baker');
    const { address } = await make(page, [section([tall('Then'), text('Later', { seen: 'from-start' })])]);
    const sides = [];
    for (const dir of ['ltr', 'rtl']) {
      const { page: site, context } = await visitor(browser, info);
      await noteStarts(site);
      await site.route(address, async (route) => {
        const answer = await route.fetch();
        await route.fulfill({ response: answer, body: (await answer.text()).replace('dir="ltr"', `dir="${dir}"`) });
      });
      await site.goto(address);
      const later = site.getByText('Later', { exact: true });
      // Where it begins, as the browser has worked it out: at the start of the movement, stopped there.
      sides.push(await later.evaluate((one) => {
        one.classList.replace('m-waits', 'm-plays');
        const [moves] = one.getAnimations();
        moves.pause();
        moves.currentTime = 0;
        return Math.sign(Number.parseFloat(getComputedStyle(one).translate));
      }));
      expect(await site.evaluate(() => document.documentElement.scrollWidth - innerWidth), 'it sticks out').toBeLessThanOrEqual(0);
      await context.close();
    }
    expect(sides).toEqual([-1, 1]);
  });

  test('what somebody points at is lifted, also with the keyboard, and only place and transparency change', async ({ page, browser, browserName }, info) => {
    await join(page, browserName, 'administrator', 'Kari Baker');
    const { address } = await make(page, [section([element('button', { text: 'Order', link: '/order' }, undefined, { motion: { hover: 'both', strength: 'strength.much' } })])]);
    const { page: site, context } = await visitor(browser, info);
    await site.goto(address);
    const button = site.getByRole('link', { name: 'Order' });
    const look = () => site.locator('.m-lift').evaluate((one) => {
      const { translate, color, backgroundColor } = getComputedStyle(one);
      return { translate, color, backgroundColor, tint: Number(getComputedStyle(one, '::before').opacity) };
    });
    const before = await look();
    expect(before).toMatchObject({ translate: 'none', tint: 0 });
    await button.hover();
    const lifted = { ...before, translate: '0px -8px', tint: 0.2 };
    await expect.poll(look).toEqual(lifted);
    // The pointer is where it was, below what has moved, and it doesn't fall down again.
    const box = await button.boundingBox();
    await site.mouse.move(box.x + box.width / 2, box.y + box.height + 6);
    await expect.poll(look).toEqual(lifted);
    await site.mouse.move(0, 700);
    await expect.poll(look).toEqual({ ...before, translate: expect.stringMatching(/none|0px/) });
    // As a key brings somebody there. Which key that is differs between browsers.
    await site.keyboard.press('Shift');
    await button.evaluate((one) => one.focus({ focusVisible: true }));
    await expect(button).toBeFocused();
    await expect.poll(look).toEqual(lifted);
    await context.close();
  });

  test('a picture moves slower than the page, and a line shows how far somebody has read', async ({ page, browser, browserName }, info) => {
    await join(page, browserName, 'administrator', 'Kari Baker');
    const picture = await put(page, photo('bread.png'));
    const { address } = await make(page, [element('progress'), section([
      tall('Then'),
      element('picture', { picture: picture.id, decorative: true }, undefined, { motion: { scroll: 'slow' } }), tall('After'),
    ])]);
    const { page: site, context, problems } = await visitor(browser, info);
    await site.goto(address);
    const line = site.locator('.c-progress');
    const can = await site.evaluate(() => CSS.supports('animation-timeline: view()'));
    if (!can) {
      // Nothing is wrong with it, it only stands still.
      await expect(line).toBeHidden();
      expect(await site.locator('.m-frame img').evaluate((one) => getComputedStyle(one).translate)).toBe('none');
      await context.close();
      return;
    }
    const at = (part) => site.evaluate((part) => scrollTo({ top: (document.documentElement.scrollHeight - innerHeight) * part, behavior: 'instant' }), part);
    const width = async () => Math.round((await line.boundingBox()).width / 12);
    await at(0);
    await expect.poll(width).toBe(0);
    await at(0.5);
    await expect.poll(width).toBe(50);
    await at(1);
    await expect.poll(width).toBe(100);
    const image = site.locator('.m-frame img');
    // A browser moves it with the next picture that it draws.
    const covers = () => image.evaluate(async (one) => {
      for (let index = 0; index < 2; index += 1) await new Promise(requestAnimationFrame);
      const [inside, frame] = [one, one.closest('.m-frame')].map((each) => each.getBoundingClientRect());
      return [inside.top <= frame.top + 0.5 && inside.bottom >= frame.bottom - 0.5, Math.round(inside.top - frame.top)];
    });
    const places = [];
    for (const block of ['end', 'center', 'start']) {
      await image.evaluate((one, block) => one.closest('.m-frame').scrollIntoView({ block, behavior: 'instant' }), block);
      await expect.poll(async () => (await covers())[0], block).toBe(true);
      places.push((await covers())[1]);
    }
    expect(places[0]).toBeLessThan(places[1]);
    expect(places[1]).toBeLessThan(places[2]);
    expect(problems).toEqual([]);
    await context.close();
  });
});

test.describe('where somebody builds', () => {
  test.use(MOVING);
  const root = () => [section([element('heading', { level: 2, text: 'Our bread' }), text('We bake every morning.')])];
  const motionOf = async (page, id) => {
    const { content } = await api(page, 'GET', `/entries/${id}`);
    return content.root[0].slots.default[1].style?.motion ?? null;
  };
  /** Each thing that is played, as the frame has heard it. */
  const listen = (it) => it.canvas.locator('body').evaluate(() => {
    window.played = [];
    document.addEventListener('animationstart', ({ target }) => window.played.push(target.textContent.trim()));
  });
  const played = (it) => it.canvas.locator('body').evaluate(() => window.played);

  test('somebody chooses how a text comes in, sees it, takes it back, and finds it in the code', async ({ page, browserName }) => {
    const it = await build(page, browserName, { root: root() });
    await listen(it);
    const words = it.canvas.getByText('We bake every morning.');
    await words.click();
    await it.panel.getByRole('tab', { name: 'Motion' }).click();
    // Only what has something to say is there.
    await expect(it.panel.getByLabel('How much', { exact: true })).toBeHidden();
    await expect(it.panel.getByRole('button', { name: 'Play' })).toBeHidden();
    await expect(it.panel.locator('.build-for')).toHaveCount(0);
    await it.panel.getByLabel('When it comes into view', { exact: true }).selectOption('from-below');
    await expect.poll(() => played(it)).toEqual(['We bake every morning.']);
    await expect(words).not.toHaveClass(/m-plays|m-on/);
    await it.panel.getByLabel('How fast', { exact: true }).selectOption('speed.slow');
    await it.saved();
    expect(await motionOf(page, it.id)).toEqual({ seen: 'from-below', speed: 'speed.slow' });
    await it.panel.getByRole('button', { name: 'Play' }).click();
    await expect.poll(async () => (await played(it)).length).toBe(3);
    // The same button is at the element, for whoever works there.
    await it.canvas.getByRole('toolbar').getByRole('button', { name: 'Play' }).click();
    await expect.poll(async () => (await played(it)).length).toBe(4);
    await page.getByRole('button', { name: 'Undo' }).click();
    await page.getByRole('button', { name: 'Undo' }).click();
    await it.saved();
    expect(await motionOf(page, it.id)).toBeNull();
    await expect(it.canvas.getByRole('toolbar').getByRole('button', { name: 'Play' })).toHaveCount(0);
    await page.getByRole('button', { name: 'Redo' }).first().click();
    await it.saved();
    expect(await motionOf(page, it.id)).toEqual({ seen: 'from-below' });
    await page.keyboard.press(`${MOD}+e`);
    await expect(it.code).toHaveValue(/motion="seen: from-below"/);
    await it.code.fill((await it.code.inputValue()).replace('seen: from-below', 'seen: grow; hover: lift; strength: strength.much'));
    await it.saved();
    expect(await motionOf(page, it.id)).toEqual({ seen: 'grow', hover: 'lift', strength: 'strength.much' });
    await expect(it.panel.getByLabel('When it comes into view', { exact: true })).toHaveValue('grow');
    await it.code.fill((await it.code.inputValue()).replace('seen: grow', 'seen: spin'));
    await expect(page.locator('[data-problem]')).toBeVisible();
    expect(await motionOf(page, it.id)).toEqual({ seen: 'grow', hover: 'lift', strength: 'strength.much' });
  });

  test('two people choose different things about the same text, and both count', async ({ page, browser, browserName }, info) => {
    const it = await build(page, browserName, { root: root() });
    const context = await browser.newContext({ baseURL: info.project.use.baseURL, reducedMotion: 'no-preference', extraHTTPHeaders: { 'x-forwarded-for': `10.8.${Math.floor(Math.random() * 250)}.7` } });
    const second = await context.newPage();
    await join(second, browserName, 'administrator', 'Ola Baker');
    await go(second, it.id);
    const other = on(second, it.id);
    for (const one of [it, other]) {
      await one.canvas.getByText('We bake every morning.').click();
      await one.panel.getByRole('tab', { name: 'Motion' }).click();
    }
    await Promise.all([
      it.panel.getByLabel('When it comes into view', { exact: true }).selectOption('fade'),
      other.panel.getByLabel('When somebody points at it', { exact: true }).selectOption('lift'),
    ]);
    await it.saved();
    await other.saved();
    await expect.poll(() => motionOf(page, it.id)).toEqual({ seen: 'fade', hover: 'lift' });
    await expect(it.panel.getByLabel('When somebody points at it', { exact: true })).toHaveValue('lift');
    await expect(other.panel.getByLabel('When it comes into view', { exact: true })).toHaveValue('fade');
    // Each of them takes back only their own.
    await page.getByRole('button', { name: 'Undo' }).click();
    await it.saved();
    await expect.poll(() => motionOf(page, it.id)).toEqual({ hover: 'lift' });
    await context.close();
  });

  test('nothing moves away from the pointer, and what is empty still says what it is', async ({ page, browserName }) => {
    const it = await build(page, browserName, { root: [section([text('Bread', { hover: 'both' }), text('', { hover: 'tint' })])] });
    const words = it.canvas.getByText('Bread', { exact: true });
    await words.hover();
    expect(await words.evaluate((one) => [getComputedStyle(one).translate, getComputedStyle(one, '::before').opacity])).toEqual(['none', '0']);
    const empty = it.canvas.locator('p[data-hint]');
    expect(await empty.evaluate((one) => [getComputedStyle(one, '::before').opacity, getComputedStyle(one, '::before').position])).toEqual(['1', 'static']);
    // The line is about the whole window. So it stands on the page itself, whatever was chosen, and without a section around it.
    await words.click();
    await it.tile('Progress line').click();
    await expect.poll(async () => (await it.stored()).map(([type]) => type)).toEqual(['section', 'progress']);
    const line = it.canvas.locator('.c-progress');
    await line.click();
    await expect(it.panel.getByRole('heading', { name: 'Progress line' })).toBeVisible();
    await expect(it.panel.getByRole('tab', { name: 'Motion' })).toBeHidden();
  });

  test('on a phone too, and easy for everybody', async ({ page, browserName }) => {
    const it = await build(page, browserName, { root: root() });
    await it.canvas.getByText('We bake every morning.').click();
    await it.panel.getByRole('tab', { name: 'Motion' }).click();
    await it.panel.getByLabel('When it comes into view', { exact: true }).selectOption('from-end');
    await it.panel.getByLabel('When somebody points at it', { exact: true }).selectOption('both');
    await it.saved();
    await check(page, 'motion', { widths: [1440] });
    await page.setViewportSize(PHONE);
    await page.locator('[data-sheet-for="panel"]').click();
    const tabs = await it.panel.getByRole('tab').filter({ visible: true }).evaluateAll((all) => all.map((one) => one.getBoundingClientRect().right));
    expect(tabs).toHaveLength(4);
    expect(Math.max(...tabs)).toBeLessThanOrEqual(PHONE.width);
  });
});

test('whoever has asked for less motion is told why nothing moves', async ({ page, browserName }) => {
  const it = await build(page, browserName, { root: [section([text('Bread', { seen: 'fade' })])] });
  await it.canvas.getByText('Bread', { exact: true }).click();
  await it.panel.getByRole('tab', { name: 'Motion' }).click();
  await expect(it.panel.getByText('Your device is set to less motion')).toBeVisible();
  await expect(it.panel.getByRole('button', { name: 'Play' })).toBeHidden();
  await expect(it.canvas.getByRole('toolbar').getByRole('button', { name: 'Play' })).toHaveCount(0);
});
