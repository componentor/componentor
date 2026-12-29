// Dragging into a frame with `sandbox` and without `allow-same-origin` (record 0005, Decisions 26 and 27).
import { readFileSync } from 'node:fs';
import { expect, test } from '@playwright/test';

const read = (name) => readFileSync(new URL(name, import.meta.url), 'utf8');
const [outside, inside] = [read('outside.js'), read('inside.js')];

const FRAME = `<!doctype html><style>
  body { margin: 0; font: 16px/1.5 sans-serif; } main { min-height: 100vh; padding: 16px; box-sizing: border-box; }
  main > *, [data-holds] > * { box-sizing: border-box; min-height: 48px; margin: 0 0 12px; padding: 12px; background: #eef1f4; touch-action: none; user-select: none; }
  [data-holds] { background: #dfe6ec; min-height: 90px; } [data-holds].takes, main.takes { outline: 2px solid #2d6fdc; outline-offset: -2px; }
  .line { position: fixed; height: 3px; background: #2d6fdc; pointer-events: none; } .lifted { opacity: .4; }
</style><main>${Array.from({ length: 30 }, (_, index) => (index === 3
  ? '<section data-holds data-name="Box"><p>In one</p><p>In two</p></section>' : `<p>Line ${index}</p>`)).join('')}</main><script type="module">${inside}</script>`;

const PAGE = `<!doctype html><title>Secret</title><style>
  body { margin: 0; display: grid; grid-template-columns: 160px 1fr 80px; } iframe#page { width: 100%; height: 420px; margin: 40px 0; border: 1px solid; box-sizing: border-box; }
  .item { margin: 60px 8px; min-height: 44px; touch-action: none; }
  .ghost { position: fixed; top: 0; left: 0; z-index: 9; pointer-events: none; opacity: .85; } .ghost iframe { width: 100%; height: 100%; border: 0; }
</style><div><button class="item">Heading</button></div><iframe id="page" title="Page" sandbox="allow-scripts"></iframe><div></div>
<div class="ghost" hidden></div><p aria-live="assertive"></p>`;

test.beforeEach(async ({ page }) => {
  await page.route('http://trial.test/**', (route) => {
    const isScript = route.request().url().endsWith('.js');
    route.fulfill({ contentType: isScript ? 'text/javascript' : 'text/html', body: isScript ? outside : PAGE });
  });
  await page.goto('http://trial.test/');
  await page.evaluate(async (html) => {
    const { dragging } = await import('/outside.js');
    window.said = [];
    const frame = document.querySelector('#page');
    const ghost = document.querySelector('.ghost');
    dragging({ frame, ghost, live: document.querySelector('[aria-live]'), heard: (data) => said.push(data) })
      .source(document.querySelector('.item'), { html: '<h2>New heading</h2>' });
    // How far the ghost is from the pointer, after every event that anyone here gets.
    window.off = [];
    window.grip = null;
    addEventListener('pointermove', ({ clientX, clientY }) => {
      if (ghost.hidden) return;
      const { left, top } = ghost.getBoundingClientRect();
      const now = [clientX - left, clientY - top];
      grip ??= now;
      off.push(Math.hypot(now[0] - grip[0], now[1] - grip[1]));
    });
    frame.srcdoc = html;
  }, FRAME);
  await expect.poll(() => said(page, 'ready')).toHaveLength(1);
});

const said = (page, what) => page.evaluate((what) => window.said.filter(({ say }) => say === what), what);
const last = async (page, what) => (await said(page, what)).at(-1);
const ghostAt = (page) => page.locator('.ghost').evaluate((ghost) => (ghost.hidden ? null : { x: ghost.getBoundingClientRect().x, y: ghost.getBoundingClientRect().y }));
const middle = async (locator) => {
  const { x, y, width, height } = await locator.boundingBox();
  return { x: x + width / 2, y: y + height / 2 };
};
const line = (page, text) => page.frameLocator('#page').getByText(text, { exact: true });
const landed = async (page) => {
  await expect.poll(() => said(page, 'landed')).toHaveLength(1);
  return (await last(page, 'landed')).page;
};

test('what is in the frame can’t reach what is outside', async ({ page }) => {
  expect((await last(page, 'ready')).reached).toBe('nothing');
  // Only the frame is heard, and not a window that says the same.
  await page.evaluate(() => postMessage({ say: 'lifted', html: 'x', width: 9, height: 9, dx: 0, dy: 0, x: 1, y: 1 }, '*'));
  await page.evaluate(() => new Promise((done) => { setTimeout(done); }));
  expect(await ghostAt(page)).toBeNull();
});

test('with a mouse, from the panel into the frame', async ({ page }) => {
  const item = await middle(page.locator('.item'));
  await page.mouse.move(item.x, item.y);
  await page.mouse.down();
  const to = await middle(line(page, 'Line 2'));
  await page.mouse.move(to.x, to.y - 10, { steps: 25 });
  expect(await ghostAt(page)).toEqual({ x: to.x - 16, y: to.y - 10 - 16 });
  await expect.poll(async () => (await last(page, 'place'))?.before).toBe('Line 2');
  const inBox = await middle(line(page, 'In two'));
  await page.mouse.move(inBox.x, inBox.y - 10, { steps: 10 });
  await expect.poll(async () => (await last(page, 'place'))?.before).toBe('In two');
  await expect(page.frameLocator('#page').locator('.takes')).toHaveAttribute('data-name', 'Box');
  await page.mouse.up();
  expect((await landed(page))[3]).toEqual(['Box', 'In one', 'New heading', 'In two']);
  expect(await ghostAt(page)).toBeNull();
  const off = await page.evaluate(() => window.off);
  expect(off.length).toBeGreaterThan(25);
  expect(Math.max(...off)).toBeLessThan(1);
});

test('it scrolls at the edges, and the ghost stays with the pointer', async ({ page }) => {
  const item = await middle(page.locator('.item'));
  const { x, y, width, height } = await page.locator('#page').boundingBox();
  await page.mouse.move(item.x, item.y);
  await page.mouse.down();
  const scrolled = () => page.frames()[1].evaluate(() => Math.round(scrollY));
  // Held still near the lower edge, until the page is at its end.
  await page.mouse.move(x + width / 2, y + height - 8, { steps: 10 });
  const end = await page.frames()[1].evaluate(() => document.documentElement.scrollHeight - innerHeight);
  await expect.poll(scrolled).toBe(end);
  expect(await ghostAt(page)).toEqual({ x: x + width / 2 - 16, y: y + height - 8 - 16 });
  await expect.poll(async () => (await last(page, 'place')).before).toBe(null);
  // And up again, with the pointer above the frame.
  await page.mouse.move(x + width / 2, y - 12, { steps: 5 });
  await expect.poll(scrolled).toBe(0);
  // Beyond every edge the ghost still follows.
  const { width: right, height: bottom } = page.viewportSize();
  for (const [left, top] of [[x - 30, y + 60], [x + 5, y + 5], [x + width - 3, y + 90], [right - 2, 200], [300, 1], [300, bottom - 2]]) {
    await page.mouse.move(left, top, { steps: 4 });
    const at = await ghostAt(page);
    expect([at.x, at.y].map(Math.round)).toEqual([left - 16, top - 16].map(Math.round));
  }
  // Beside the frame nothing is chosen.
  await page.mouse.move(item.x, item.y + 5);
  await expect(page.frameLocator('#page').locator('.line')).toBeHidden();
  await page.mouse.up();
  expect(await said(page, 'landed')).toHaveLength(0);
});

test('with a mouse, from one place in the frame to another, also around it', async ({ page }) => {
  const from = await middle(line(page, 'Line 1'));
  const { x, y, width } = await page.locator('#page').boundingBox();
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.mouse.move(from.x + 10, from.y + 10, { steps: 3 });
  await expect.poll(() => ghostAt(page)).not.toBeNull();
  const start = await ghostAt(page);
  for (const [left, top] of [[from.x + 40, from.y + 90], [x - 60, y + 100], [x + width + 30, y + 150], [x + 100, y - 20]]) {
    await page.mouse.move(left, top, { steps: 5 });
    await expect.poll(async () => {
      const at = await ghostAt(page);
      return [at.x - start.x, at.y - start.y].map(Math.round);
    }).toEqual([left - from.x - 10, top - from.y - 10].map(Math.round));
  }
  const to = await middle(line(page, 'In one'));
  await page.mouse.move(to.x, to.y - 10, { steps: 5 });
  await page.mouse.up();
  expect((await landed(page)).slice(0, 3)).toEqual(['Line 0', 'Line 2', ['Box', 'Line 1', 'In one', 'In two']]);
  await expect.poll(() => ghostAt(page)).toBeNull();
});

test('Escape leaves everything as it was', async ({ page }) => {
  for (const start of [page.locator('.item'), line(page, 'Line 1')]) {
    const from = await middle(start);
    await page.mouse.move(from.x, from.y);
    await page.mouse.down();
    await page.mouse.move(400, 200, { steps: 6 });
    await expect.poll(() => ghostAt(page)).not.toBeNull();
    await page.keyboard.press('Escape');
    await expect.poll(() => ghostAt(page)).toBeNull();
    await page.mouse.up();
  }
  expect(await said(page, 'landed')).toHaveLength(0);
});

test('with the keyboard, from the panel and in the frame', async ({ page }) => {
  await page.locator('.item').focus();
  await page.keyboard.press('Enter');
  await expect(page.locator('[aria-live]')).toHaveText('Before Line 0 in the page');
  for (let step = 0; step < 4; step += 1) await page.keyboard.press('ArrowDown');
  await expect(page.locator('[aria-live]')).toHaveText('Before In one in Box');
  // The ghost is where it would land.
  const { x, y } = await page.locator('#page').boundingBox();
  await expect.poll(async () => Math.round((await ghostAt(page)).y - y - 1 - (await last(page, 'place')).top)).toBe(0);
  expect((await ghostAt(page)).x).toBeGreaterThan(x);
  await page.keyboard.press('Enter');
  expect((await landed(page))[3]).toEqual(['Box', 'New heading', 'In one', 'In two']);
  await expect.poll(() => ghostAt(page)).toBeNull();

  await line(page, 'Line 1').focus();
  await line(page, 'Line 1').press('Enter');
  await expect.poll(() => ghostAt(page)).not.toBeNull();
  await line(page, 'Line 1').press('ArrowUp');
  await expect(page.locator('[aria-live]')).toHaveText('Before Line 0 in the page');
  await line(page, 'Line 1').press('Enter');
  await expect(page.locator('[aria-live]')).toHaveText('Line 1 is in the page');
  expect((await last(page, 'landed')).page.slice(0, 2)).toEqual(['Line 1', 'Line 0']);
});

/** A finger, as `[name, x, y]`. Only Chromium lets a test press a real one and draw it across the screen. The others get
 * the events that a browser makes of one, which says how our part answers, and not how the browser does. */
async function finger(page, browserName, path) {
  if (browserName === 'chromium') {
    const session = await page.context().newCDPSession(page);
    for (const [index, [x, y]] of path.entries()) {
      await session.send('Input.dispatchTouchEvent', { type: index ? 'touchMove' : 'touchStart', touchPoints: [{ x, y }] });
    }
    await session.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
    return;
  }
  await page.locator('.item').evaluate((item, path) => {
    item.setPointerCapture = () => {};
    const send = (type, [clientX, clientY]) => item.dispatchEvent(new PointerEvent(type, { clientX, clientY, pointerId: 7, pointerType: 'touch', isPrimary: true, bubbles: true }));
    path.forEach((point, index) => send(index ? 'pointermove' : 'pointerdown', point));
    send('pointerup', path.at(-1));
  }, path);
}

test.describe('on a touch screen', () => {
  // Playwright has no touch screen for Firefox.
  test.use({ hasTouch: async ({ browserName }, use) => use(browserName !== 'firefox') });

  test('with a finger, from the panel into the frame', async ({ page, browserName }) => {
    const item = await middle(page.locator('.item'));
    const to = await middle(line(page, 'In two'));
    const steps = Array.from({ length: 20 }, (_, index) => [item.x + ((to.x - item.x) * (index + 1)) / 20, item.y + ((to.y - 10 - item.y) * (index + 1)) / 20]);
    await finger(page, browserName, [[item.x, item.y], ...steps]);
    expect((await landed(page))[3]).toEqual(['Box', 'In one', 'New heading', 'In two']);
    const off = await page.evaluate(() => window.off);
    expect(off.length).toBeGreaterThan(5);
    expect(Math.max(...off)).toBeLessThan(1);
  });
});
