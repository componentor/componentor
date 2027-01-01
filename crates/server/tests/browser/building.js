// What the tests of the builder share: a page that is open in it, and what people do there.
import { readFileSync } from 'node:fs';
import { expect, join } from './support.js';

export const isMac = process.platform === 'darwin';
export const MOD = isMac ? 'Meta' : 'Control';
/** The key for the end of a line. */
export const END = isMac ? 'Meta+ArrowRight' : 'End';

export const api = (page, method, path, body) => page.evaluate(async ([method, path, body]) => {
  const headers = body ? { 'content-type': 'application/json' } : {};
  const answer = await fetch(`/api/v1${path}`, { method, headers, body: body && JSON.stringify(body) });
  const json = await answer.json();
  if (!answer.ok) throw new Error(JSON.stringify(json));
  return json;
}, [method, path, body]);

export const element = (type, props, inside, style) => ({ type: `core/${type}`, ...(props && { props }), ...(style && { style }), ...(inside && { slots: { default: inside } }) });

/** A text with room for five letters more. It's of words, since a browser needs many seconds to break one word this long into lines. */
export const LONG = `Long ${'bread '.repeat(8_331)}ends`;

/** A page in the builder. Gives what the tests need to work with it. */
export async function build(page, browserName, { root = [], title = 'Our bakery', slug = `built-${crypto.randomUUID()}`, role = 'administrator', name = 'Kari Baker', port } = {}) {
  await join(page, browserName, role, name, port);
  const { id } = await api(page, 'POST', '/content/page', { title, slug, content: { root } });
  await go(page, id);
  return on(page, id);
}

/** The tests say with every request who they are, and then a browser asks first whether it may get the letters for the frame. */
export const letters = (page) => page.route('**/*.woff2?frame', (route) => route.continue());

/** While the look is being made, the files come from the folder instead of the program. */
export const live = process.env.BUILDER_LIVE ? (page) => page.route(/\/dashboard\/(builder|editor|ai)\/[^/]*$/, (route) => {
  const [folder, name] = new URL(route.request().url()).pathname.split('/').slice(-2);
  if (name === 'core.wasm') return route.continue();
  return route.fulfill({ contentType: name.endsWith('.css') ? 'text/css' : 'text/javascript', body: readFileSync(new URL(`../../resources/dashboard/${folder}/${name}`, import.meta.url)) });
}) : () => {};

export async function go(page, id) {
  await letters(page);
  await live(page);
  await page.goto(`/dashboard/entries/${id}/build`);
  await expect(page.locator('c-builder[data-ready]')).toBeAttached();
}

export function on(page, id) {
  const canvas = page.frameLocator('.build-frame');
  const tile = (label) => page.locator('#build-add .build-tile', { hasText: new RegExp(`^${label}$`) });
  return {
    id,
    canvas,
    tile,
    panel: page.locator('.build-panel'),
    tree: page.getByRole('tree'),
    code: page.getByLabel('The page as code'),
    saved: () => expect(page.locator('[data-save]')).toHaveAttribute('data-save', 'saved'),
    /** Write in what was just put on the page: it says by itself when somebody can. */
    async write(words) {
      await expect(canvas.locator('[contenteditable]:empty')).toBeFocused();
      await page.keyboard.type(words);
    },
    /** What the site has: each element as its type, what it says, and what is in it. */
    async stored() {
      const { content } = await api(page, 'GET', `/entries/${id}`);
      const short = ({ type, props = {}, style, slots }) => [type.slice(5), props.text ?? null, ...(style ? [style] : []), ...(slots?.default ?? []).map(short)];
      return content.root.map(short);
    },
    /** Take something with the mouse to a place in an element on the page: `y` is a part of its height. */
    async drag(from, to, { x = 0.5, y = 0.5, drop = true } = {}) {
      await from.scrollIntoViewIfNeeded();
      const start = await from.boundingBox();
      await page.mouse.move(start.x + start.width / 2, start.y + Math.min(start.height / 2, 14));
      await page.mouse.down();
      await page.mouse.move(start.x + start.width / 2 + 12, start.y + 20);
      const end = await to.boundingBox();
      const [left, top] = [end.x + end.width * x, end.y + end.height * y];
      await page.mouse.move((start.x + left) / 2, (start.y + top) / 2, { steps: 4 });
      await page.mouse.move(left, top, { steps: 4 });
      if (!drop) return;
      await page.mouse.up();
      await expect(page.locator('.build-ghost')).toHaveCount(0);
    },
  };
}

/** What the frame hears of a pointer over something in it, when the page around it hears nothing: each move is where it is in the
 * height of that, and whether the button is down. The last may be the pointer coming up. With `isAhead`, it hears that before
 * anything that the page around it says meanwhile. */
export const hear = (target, events, isAhead = false) => target.evaluate((over, [events, isAhead]) => {
  const { left, top, width, height } = over.getBoundingClientRect();
  const say = () => {
    for (const [type, part, buttons] of events) {
      over.dispatchEvent(new PointerEvent(type, { bubbles: true, composed: true, isPrimary: true, pointerId: 1, pointerType: 'mouse', button: type === 'pointerup' ? 0 : -1, buttons, clientX: left + width / 2, clientY: top + height * part }));
    }
  };
  if (!isAhead) return say();
  const first = ({ data }) => {
    if (!['new', 'lift'].includes(data?.do)) return;
    removeEventListener('message', first, { capture: true });
    say();
  };
  addEventListener('message', first, { capture: true });
}, [events, isAhead]);

/** Press something with the mouse and take it along, a little. */
export async function carry(page, what, isMoved = true) {
  await what.scrollIntoViewIfNeeded();
  const { x, y, height } = await what.boundingBox();
  await page.mouse.move(x + 20, y + height / 2);
  await page.mouse.down();
  if (!isMoved) return;
  await page.mouse.move(x + 30, y + height / 2 + 4, { steps: 2 });
  await expect(page.locator('.build-ghost')).toBeVisible();
}

/** It has landed as the frame heard it. The button of the mouse is still down for the page around that, which hears it come up
 * after all, and nothing more happens. */
export async function letGoLate(page) {
  await page.mouse.move(700, 300);
  await page.mouse.move(400, 20);
  await page.mouse.up();
  await page.mouse.move(700, 310);
  await expect(page.locator('.build-ghost')).toHaveCount(0);
}

/** A file from the computer, in the library that is open. Playwright also gives a file to a dialog that is closed, which nobody
 * can do: then nothing has been asked for yet, and the picture has nowhere to go. */
export async function bring(page, file) {
  const picker = page.getByRole('dialog', { name: 'Choose a picture' });
  await expect(picker).toBeVisible();
  await picker.locator('input[type="file"]').setInputFiles(file);
}

/** Put the page on the site, and give its address there. */
export const publish = async (page, id, folder = '') => {
  const { version } = await api(page, 'GET', `/entries/${id}`);
  const { slug } = await api(page, 'POST', `/entries/${id}/publish`, { version });
  return new URL(`${folder}/${slug}`, page.url()).href;
};

/** Somebody who only reads the site. */
export const visitor = async (browser, info, more = {}) => {
  const context = await browser.newContext({ baseURL: info.project.use.baseURL, reducedMotion: 'no-preference', viewport: { width: 1200, height: 800 }, ...more });
  const page = await context.newPage();
  const problems = [];
  page.on('console', (message) => message.type() === 'error' && problems.push(message.text()));
  page.on('pageerror', (error) => problems.push(String(error)));
  return { page, context, problems };
};
