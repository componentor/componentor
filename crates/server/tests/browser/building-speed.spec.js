// How long it takes from a press or a pointer to the picture on the screen, in the real builder, on a page of 300 elements.
// Record 0005 has the numbers, and its goals: 50 ms for a change, and three seconds until it's ready. Whoever runs this can be busy
// with much else, so it only fails when something is ten times slower.
import { build, element } from './building.js';
import { expect, test } from './support.js';

const words = 'We bake every morning, and the dough rests through the night.';
const root = Array.from({ length: 43 }, (_, index) => element('section', null, [
  element('heading', { level: 2, text: `Bread number ${index}` }),
  element('grid', null, [element('paragraph', { text: words }), element('paragraph', { text: words }), element('container', null, [element('button', { text: 'Order' })])]),
]));
const middle = (all) => [...all].sort((one, other) => one - other)[Math.floor(all.length / 2)];
const report = (name, all, most) => {
  console.log(`${name}: ${middle(all).toFixed(0)} ms in the middle, and ${Math.max(...all).toFixed(0)} ms at most`);
  expect(middle(all), name).toBeLessThan(most);
};

test('from the pointer to the picture', async ({ page, browserName }) => {
  test.setTimeout(90_000);
  await page.addInitScript(() => {
    const seen = new MutationObserver(() => {
      if (!document.querySelector('c-builder[data-ready]')) return;
      seen.disconnect();
      globalThis.readyAfter = performance.now();
    });
    seen.observe(document, { subtree: true, childList: true, attributeFilter: ['data-ready'] });
  });
  const it = await build(page, browserName, { root });
  report(`${browserName}: ready`, [await page.evaluate(() => globalThis.readyAfter)], 30_000);
  const text = it.canvas.locator('p[data-block]').nth(3);
  await text.scrollIntoViewIfNeeded();
  // In the panel: a letter is written there, and is on the page.
  await text.click();
  const body = it.canvas.locator('body');
  await body.evaluate(() => {
    globalThis.shown = [];
    globalThis.waits = [];
    const { port1, port2 } = new MessageChannel();
    port1.onmessage = () => {
      globalThis.shown.push(performance.timeOrigin + performance.now());
      for (const look of globalThis.waits.splice(0)) look();
    };
    new MutationObserver(() => requestAnimationFrame(() => port2.postMessage(0))).observe(document.querySelector('main'), { subtree: true, childList: true, characterData: true });
  });
  const field = it.panel.getByLabel('Text', { exact: true });
  const letters = [];
  for (let turn = 0; turn < 30; turn += 1) {
    const pressed = await field.evaluate((input) => { const at = performance.timeOrigin + performance.now(); input.value += 'a'; input.dispatchEvent(new Event('input', { bubbles: true })); return at; });
    letters.push(await body.evaluate((_, count) => new Promise((resolve) => {
      const look = () => { if (globalThis.shown.length > count) resolve(globalThis.shown[count]); else globalThis.waits.push(look); };
      look();
    }), turn) - pressed);
  }
  report(`${browserName}: a letter in the panel`, letters, 500);
  // While something is dragged: the pictures that the browser shows, one after another.
  const box = await it.canvas.locator('h2[data-block]').nth(1).boundingBox();
  await it.tile('Text').scrollIntoViewIfNeeded();
  const tile = await it.tile('Text').boundingBox();
  await page.mouse.move(tile.x + 20, tile.y + 20);
  await page.mouse.down();
  await page.mouse.move(tile.x + 40, tile.y + 40);
  await page.evaluate(() => {
    globalThis.moves = [];
    addEventListener('pointermove', (event) => {
      const at = event.timeStamp;
      requestAnimationFrame(() => { const { port1, port2 } = new MessageChannel(); port1.onmessage = () => globalThis.moves.push(performance.now() - at); port2.postMessage(0); });
    }, { capture: true });
  });
  for (let turn = 0; turn < 120; turn += 1) await page.mouse.move(box.x + 60 + turn, box.y + (turn % 40) * 6);
  report(`${browserName}: the ghost`, await page.evaluate(() => globalThis.moves), 500);
  await page.keyboard.press('Escape');
  await page.mouse.up();
});
