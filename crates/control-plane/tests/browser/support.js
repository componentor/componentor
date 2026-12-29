import AxeBuilder from '@axe-core/playwright';
import { test as base, expect } from '@playwright/test';

export { expect };

/** The pages that are about one thing each. */
export const TOPICS = ['/why', '/ai', '/website-builder', '/plugins', '/security', '/fast'];

/** Every page of the site, with one that doesn't exist. */
export const PAGES = ['/', '/download', ...TOPICS, '/no-such-page'];

// Stands in for Google's tag: it sets the same cookies, and like the real one it saves up events
// and sends them when the page closes.
const TAG = `
  document.cookie = '_ga=GA1.1.1.1; Path=/; Max-Age=600';
  document.cookie = '_ga_TEST=GS2.1.1; Path=/; Max-Age=600';
  const collect = 'https://www.google-analytics.com/g/collect?en=';
  navigator.sendBeacon(collect + 'page_view');
  addEventListener('pagehide', () => {
    navigator.sendBeacon(collect + 'user_engagement');
    fetch(collect + 'scroll', { method: 'POST', keepalive: true });
  });
  document.documentElement.dataset.tag = 'runs';
`;

// Notes what a page sends while it closes, which Playwright doesn't report. It's kept for the tab.
const NOTE_SENT = () => {
  const { sendBeacon } = Navigator.prototype;
  const { fetch } = window;
  const note = (url) => sessionStorage.setItem('sent', `${sessionStorage.getItem('sent') ?? ''} ${new URL(url, location.href).search}`);
  Navigator.prototype.sendBeacon = function (url, ...rest) {
    note(url);
    return sendBeacon.call(this, url, ...rest);
  };
  window.fetch = (url, ...rest) => {
    note(url);
    return fetch(url, ...rest);
  };
};

/** The events that this tab's pages have sent, also while closing. */
export const sent = (page) => page.evaluate(() => sessionStorage.getItem('sent')?.trim().split(' ') ?? []);

/** Where requests to other sites are recorded instead of sent. Nothing leaves the machine. */
async function watch(context, own) {
  const outside = [];
  const problems = [];
  await context.route((url) => !own.includes(url.origin), (route) => {
    const url = new URL(route.request().url());
    outside.push(url);
    if (url.pathname === '/gtag/js') return route.fulfill({ contentType: 'text/javascript', body: TAG });
    return route.fulfill({ status: 204, headers: { 'access-control-allow-origin': '*' } });
  });
  await context.addInitScript(NOTE_SENT);
  context.on('console', (message) => {
    if (message.type() === 'error') problems.push(message.text());
  });
  context.on('weberror', (error) => problems.push(String(error.error())));
  return { outside, problems };
}

// What browsers log by themselves: that a page is missing, here on purpose, and that they skipped the
// transition between two pages, which they may do whenever they like.
// Firefox also logs a font that was still loading when a test went on to the next page. Its number means
// "cancelled": a font that is missing or refused has another one, and still fails the test.
const EXPECTED = /status of 404|View ?Transition|downloadable font: download failed .*status=2152398850 /;

/** `outside` lists every request to another site. A test also fails when a page logs an error. */
export const test = base.extend({
  /** Where the stand-ins for the providers are, for tests that need them. */
  standIns: [undefined, { option: true }],
  watched: [async ({ context, baseURL, standIns }, use) => {
    const watched = await watch(context, [new URL(baseURL).origin, standIns]);
    await use(watched);
    expect(watched.problems.filter((text) => !EXPECTED.test(text)), 'errors in the console').toEqual([]);
  }, { auto: true }],
  outside: async ({ watched }, use) => use(watched.outside),
});

/** Do this in light and dark, on a desk and on a phone, without loading the page again: only styles depend on
 * these. It ends on a phone, so what a test does next also works there. */
export async function inEveryLook(page, look, { widths = [1440, 390], height = 844 } = {}) {
  for (const width of widths) {
    await page.setViewportSize({ width, height });
    for (const colorScheme of ['light', 'dark']) {
      // Without motion, so that nothing is judged halfway through a fade.
      await page.emulateMedia({ colorScheme, reducedMotion: 'reduce' });
      await look(`in ${colorScheme}, ${width} pixels wide`);
    }
  }
}

/** Text that ends outside the window. */
export const cutOff = (page) => page.evaluate(() => {
  const found = [];
  const texts = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  while (texts.nextNode()) {
    // Only for screen readers.
    if (texts.currentNode.parentElement.closest('.hide')) continue;
    const range = document.createRange();
    range.selectNodeContents(texts.currentNode);
    const outside = ({ width, left, right }) => width > 1 && (left < -1 || right > innerWidth + 1);
    if ([...range.getClientRects()].some(outside)) found.push(texts.currentNode.data.trim());
  }
  return found;
});

/** What makes the page hard to use for some people. */
export async function accessibilityProblems(page) {
  // The other way opens a new window each time, only to read frames of other sites. We have no frames.
  expect(await page.locator('iframe, frame').count()).toBe(0);
  const { violations } = await new AxeBuilder({ page }).setLegacyMode().options({ resultTypes: ['violations'] }).analyze();
  return violations.map(({ id, nodes }) => `${id}: ${nodes.map(({ target }) => target).join(', ')}`);
}

/** For tests of the motion: what most visitors see. */
export const WITH_MOTION = { contextOptions: { reducedMotion: 'no-preference' } };

/** Scroll through the whole page, as a visitor who reads it would. */
export async function readThrough(page) {
  await page.evaluate(async () => {
    for (let top = 0; top < document.documentElement.scrollHeight; top += innerHeight / 2) {
      scrollTo({ top, behavior: 'instant' });
      // Until this frame is drawn. In browsers that draw slowly, a second one would double the time.
      await new Promise((next) => requestAnimationFrame(() => setTimeout(next)));
    }
  });
}
