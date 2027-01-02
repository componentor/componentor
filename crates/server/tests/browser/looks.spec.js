// Pictures, videos and colors behind a section, pictures that go out to the edge of the window, frames, icons as points and
// numbers that count: as a real browser shows them to visitors, and as somebody chooses them in the panel. What is written and
// what the API gives is tested in Rust.
import { END, MOD, api, build, element, publish, visitor } from './building.js';
import { clip, drawing, photo, put } from './pictures.js';
import { check, expect, join, PHONE, test } from './support.js';

const text = (words, style) => element('paragraph', { text: words }, undefined, style);
const heading = (words, level = 2) => element('heading', { level, text: words });
const section = (inside, base, more) => element('section', { width: 'wide' }, inside, { ...(base && { base }), ...more });

/** How far apart two pictures of the same size are where they differ the most: 1 is black and white. Browsers round where a letter begins
 * to parts of a pixel, and smooth its edges a little differently then. */
const apart = async (context, ...shots) => {
  // The pages of a site load no pictures from elsewhere.
  const empty = await context.newPage();
  const found = await empty.evaluate(async (shots) => {
    const [one, other] = await Promise.all(shots.map(async (shot) => {
      const image = new Image();
      image.src = `data:image/png;base64,${shot}`;
      await image.decode();
      const { width, height } = image;
      const context = Object.assign(document.createElement('canvas'), { width, height }).getContext('2d');
      context.drawImage(image, 0, 0);
      return context.getImageData(0, 0, width, height).data;
    }));
    return one.length === other.length ? one.reduce((most, value, index) => Math.max(most, Math.abs(value - other[index])), 0) / 255 : 1;
  }, shots.map((shot) => shot.toString('base64')));
  await empty.close();
  return found;
};

const make = async (page, root) => {
  const { id } = await api(page, 'POST', '/content/page', { title: 'Our bakery', slug: `looks-${crypto.randomUUID()}`, content: { root } });
  return { id, address: await publish(page, id) };
};
const sendFilm = (page, picture) => page.evaluate(async ([id, bytes]) => {
  const body = Uint8Array.from(atob(bytes), (letter) => letter.charCodeAt(0));
  const answer = await fetch(`/api/v1/media/${id}/film`, { method: 'POST', headers: { 'content-type': 'video/mp4' }, body });
  return answer.json();
}, [picture, clip('oven.mp4').buffer.toString('base64')]);
const box = (locator) => locator.evaluate((one) => {
  const { left, top, width, height } = one.getBoundingClientRect();
  return { left, top: top + scrollY, width, height };
});
/** The colors at these places in a picture of something. In WebKit, taking the picture logs an error, so look for others before. */
const colors = async (locator, places) => {
  const shot = (await locator.screenshot()).toString('base64');
  // The site has a policy, and it doesn't let a page read a picture of itself.
  const empty = await locator.page().context().newPage();
  const found = await empty.evaluate(async ([shot, places]) => {
    const image = new Image();
    image.src = `data:image/png;base64,${shot}`;
    await image.decode();
    const canvas = Object.assign(document.createElement('canvas'), { width: image.width, height: image.height });
    const context = canvas.getContext('2d');
    context.drawImage(image, 0, 0);
    return places.map(([x, y]) => [...context.getImageData(Math.round(x * (image.width - 1)), Math.round(y * (image.height - 1)), 1, 1).data].slice(0, 3));
  }, [shot, places]);
  await empty.close();
  return found;
};
const near = (one, other) => one.every((part, index) => Math.abs(part - other[index]) <= 6);

test.describe('for visitors', () => {
  test('what is seen through in a drawing is seen through on a dark section too', async ({ page, browser, browserName }, info) => {
    await join(page, browserName, 'administrator', 'Kari Baker');
    const shape = await put(page, drawing('logo.svg'));
    const { address } = await make(page, [section([element('picture', { picture: shape.id, decorative: true })], { background: '#0a0118' })]);
    for (const colorScheme of ['light', 'dark']) {
      const { page: site, context, problems } = await visitor(browser, info, { colorScheme });
      await site.goto(address);
      await expect(site.locator('.drawing')).toBeVisible();
      expect(problems).toEqual([]);
      const [corner] = await colors(site.locator('.drawing'), [[0.02, 0.02]]);
      expect(near(corner, [10, 1, 24]), `${colorScheme}: ${corner}`).toBe(true);
      await context.close();
    }
  });

  test('a picture, a color on top of it and words, in that order, and nothing jumps', async ({ page, browser, browserName }, info) => {
    await join(page, browserName, 'administrator', 'Kari Baker');
    const [bread, small] = [await put(page, photo('bread.png', { width: 1600, height: 800 })), await put(page, drawing('dots.svg'))];
    const { address } = await make(page, [
      section([heading('Rye')], { backPicture: bread.id, overlay: '#0a0118', paddingBlockStart: '200px', paddingBlockEnd: '200px' }),
      section([heading('Oats')], { backPicture: small.id, backFit: 'tile', backWidth: '40px', paddingBlockEnd: '900px' }),
      section([heading('Far')], { backPicture: bread.id }, { phone: { backPicture: 'none' } }),
    ]);
    const { page: site, context, problems } = await visitor(browser, info);
    await site.addInitScript(() => {
      window.jumps = 0;
      if (PerformanceObserver.supportedEntryTypes.includes('layout-shift')) new PerformanceObserver((list) => { for (const { value } of list.getEntries()) window.jumps += value; }).observe({ type: 'layout-shift', buffered: true });
    });
    const asked = [];
    site.on('request', (request) => request.url().includes('/media/') && asked.push(request.url()));
    await site.goto(address, { waitUntil: 'load' });
    const first = site.locator('.c-section').first();
    const img = first.locator('.b-back img');
    await expect.poll(() => img.evaluate((one) => one.complete && one.naturalWidth > 0)).toBe(true);
    expect(await box(img)).toEqual(await box(first));
    // The words are on top of the picture, and of the color that hides it.
    expect(await site.evaluate(() => {
      const { left, top } = document.querySelector('h2').getBoundingClientRect();
      return document.elementFromPoint(left + 5, top + 10).tagName;
    })).toBe('H2');
    const pattern = await site.locator('.c-section').nth(1).locator('.b-back > div').evaluate((one) => {
      const { backgroundSize, backgroundRepeat, backgroundImage } = getComputedStyle(one);
      return { backgroundSize, backgroundRepeat, isThere: backgroundImage.includes('/media/') };
    });
    expect(pattern).toEqual({ backgroundSize: expect.stringMatching(/^40px( auto)?$/), backgroundRepeat: 'repeat', isThere: true });
    expect(await site.evaluate(() => window.jumps)).toBeLessThan(0.01);
    expect(problems).toEqual([]);
    const [corner] = await colors(first, [[0.01, 0.05]]);
    expect(near(corner, [10, 1, 24]), String(corner)).toBe(true);
    await context.close();
    // On a phone nobody fetches the one that isn't shown there.
    const phone = await visitor(browser, info, { viewport: PHONE });
    await phone.page.goto(address);
    await phone.page.getByText('Far').scrollIntoViewIfNeeded();
    await expect(phone.page.locator('.c-section').nth(2).locator('img')).toBeHidden();
    await phone.context.close();
  });

  test('a video from elsewhere is asked for by nobody until somebody presses', async ({ page, browser, browserName }, info) => {
    await join(page, browserName, 'administrator', 'Kari Baker');
    const bread = await put(page, photo('bread.png'));
    const { address } = await make(page, [section([heading('Rye')], { backVideo: 'https://www.youtube.com/watch?v=dQw4w9WgXcQ', backStart: 5, backEnd: 14, backPicture: bread.id, paddingBlockEnd: '300px' })]);
    const { page: site, context, problems } = await visitor(browser, info);
    const asked = [];
    await site.route(/youtube/, (route) => {
      asked.push(route.request().url());
      return route.fulfill({ contentType: 'text/html', body: `<script>
        const heard = [];
        addEventListener('message', ({ data }) => { heard.push(data); parent.postMessage(JSON.stringify({ heard }), '*'); });
        setInterval(() => parent.postMessage(JSON.stringify({ event: 'infoDelivery', info: { currentTime: 14.2 } }), '*'), 100);
      </script>` });
    });
    const answer = await site.goto(address);
    expect(answer.headers()['content-security-policy']).toContain('frame-src https://www.youtube-nocookie.com');
    const button = site.getByRole('button', { name: /YouTube/ });
    await expect(button).toBeVisible();
    await expect(site.locator('iframe')).toHaveCount(0);
    expect(asked).toEqual([]);
    await site.evaluate(() => {
      window.heard = [];
      addEventListener('message', ({ data }) => { window.heard = JSON.parse(data).heard ?? window.heard; });
    });
    await button.click();
    await expect.poll(() => asked.length).toBe(1);
    const player = new URL(asked[0]);
    expect(player.host).toBe('www.youtube-nocookie.com');
    expect(Object.fromEntries(player.searchParams)).toMatchObject({ mute: '1', start: '5' });
    // It's asked to go back to the start when it's past the end.
    await expect.poll(() => site.evaluate(() => window.heard.some((said) => said.includes('seekTo')))).toBe(true);
    await expect(button).toHaveCount(0);
    const stop = site.getByRole('checkbox', { name: 'Stop' });
    await expect(stop).toBeFocused();
    await stop.press('Space');
    await expect.poll(() => site.evaluate(() => window.heard.some((said) => said.includes('pauseVideo')))).toBe(true);
    expect(problems).toEqual([]);
    await context.close();
  });

  test('a video from elsewhere plays by itself when whoever built the page chose that, and not with less motion', async ({ page, browser, browserName }, info) => {
    await join(page, browserName, 'administrator', 'Kari Baker');
    const { address } = await make(page, [section([heading('Rye')], { backVideo: 'https://www.youtube.com/watch?v=dQw4w9WgXcQ', backPlays: 'by-itself', paddingBlockEnd: '300px' })]);
    for (const reducedMotion of ['no-preference', 'reduce']) {
      const { page: site, context, problems } = await visitor(browser, info, { reducedMotion });
      const asked = [];
      await site.route(/youtube/, (route) => {
        asked.push(route.request().url());
        return route.fulfill({ contentType: 'text/html', body: '<p>Video</p>' });
      });
      await site.goto(address);
      const [button, stop] = [site.getByRole('button', { name: /YouTube/ }), site.getByRole('checkbox', { name: 'Stop' })];
      if (reducedMotion === 'reduce') {
        await expect(button).toBeVisible();
        expect(asked).toEqual([]);
      } else {
        await expect.poll(() => asked.length).toBe(1);
        await expect(button).toHaveCount(0);
        // It can be stopped, and takes the focus from nobody.
        await expect(stop).toBeVisible();
        await expect(stop).not.toBeFocused();
      }
      expect(problems).toEqual([]);
      await context.close();
    }
  });

  test('a video from elsewhere that phones don\u2019t have has no button there, also when the width changes', async ({ page, browser, browserName }, info) => {
    await join(page, browserName, 'administrator', 'Kari Baker');
    const backVideo = 'https://www.youtube.com/watch?v=dQw4w9WgXcQ';
    for (const [backPlays, reducedMotion] of [['asked', 'no-preference'], ['by-itself', 'reduce'], ['by-itself', 'no-preference']]) {
      const { address } = await make(page, [section([heading('Rye')], { backVideo, backPlays, paddingBlockEnd: '300px' }, { phone: { backVideo: 'none' } })]);
      const { page: site, context, problems } = await visitor(browser, info, { reducedMotion, viewport: PHONE });
      const asked = [];
      await site.route(/youtube/, (route) => {
        asked.push(route.request().url());
        return route.fulfill({ contentType: 'text/html', body: '<p>Video</p>' });
      });
      await site.goto(address);
      const [button, stop, frame] = [site.getByRole('button', { name: /YouTube/ }), site.getByRole('checkbox', { name: 'Stop' }), site.locator('iframe')];
      const isQuiet = async () => {
        await expect(frame).toHaveCount(0);
        await expect(button).toHaveCount(0);
        await expect(stop).toHaveCount(0);
      };
      // What watches the width has had its say when two pictures of the page have been drawn.
      await site.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
      await isQuiet();
      expect(asked).toEqual([]);
      await site.setViewportSize({ width: 1280, height: 800 });
      if (backPlays === 'asked' || reducedMotion === 'reduce') await button.click();
      await expect(frame).toHaveCount(1);
      await expect(stop).toBeVisible();
      await expect(button).toHaveCount(0);
      await site.setViewportSize(PHONE);
      await isQuiet();
      expect(problems).toEqual([]);
      await context.close();
    }
  });

  test('a video has no button that stops it when whoever built the page chose that, but always one for less motion', async ({ page, browser, browserName }, info) => {
    await join(page, browserName, 'administrator', 'Kari Baker');
    const bread = await put(page, photo('bread.png'));
    await sendFilm(page, bread.id);
    for (const backVideo of [bread.id, 'https://www.youtube.com/watch?v=dQw4w9WgXcQ']) {
      const { address } = await make(page, [section([heading('Rye')], { backVideo, backPlays: 'by-itself', backPause: 'hidden', paddingBlockEnd: '300px' })]);
      const { page: site, context, problems } = await visitor(browser, info);
      await site.route(/youtube/, (route) => route.fulfill({ contentType: 'text/html', body: '<p>Video</p>' }));
      await site.goto(address);
      await expect(site.locator('.b-plays')).toHaveCount(1);
      await expect(site.locator('.b-stop')).toBeHidden();
      await expect(site.locator('.b-stop + label')).toBeHidden();
      await expect(site.getByRole('button', { name: /YouTube/ })).toHaveCount(0);
      // Somebody can ask for less motion while the page is open.
      await site.emulateMedia({ reducedMotion: 'reduce' });
      if (backVideo === bread.id) await expect.poll(() => site.locator('video').evaluate((one) => one.paused)).toBe(true);
      else await expect(site.getByRole('checkbox', { name: 'Stop' })).toBeVisible();
      expect(problems).toEqual([]);
      await context.close();
    }
  });

  test('a map comes when somebody presses it, or at once', async ({ page, browser, browserName }, info) => {
    await join(page, browserName, 'administrator', 'Kari Baker');
    const at = '59.9109, 10.7523';
    const { address } = await make(page, [section([
      element('map', { address: at, title: 'The bakery' }, undefined, { base: { height: '500px' } }),
      element('map', { address: 'Storgata 1, Oslo', from: 'google', shows: 'at-once', title: 'The office' }, undefined, { base: { height: '300px' } }),
    ])]);
    const { page: site, context, problems } = await visitor(browser, info);
    const asked = [];
    await site.route(/openstreetmap|google/, (route) => {
      asked.push(new URL(route.request().url()));
      return route.fulfill({ contentType: 'text/html', body: '<p>Map</p>' });
    });
    const answer = await site.goto(address);
    expect(answer.headers()['content-security-policy']).toContain('frame-src https://www.google.com https://www.openstreetmap.org');
    const [bakery, office] = [site.locator('.c-map').first(), site.locator('.c-map').last()];
    expect((await box(bakery)).height).toBe(500);
    await office.scrollIntoViewIfNeeded();
    await expect.poll(() => asked.map(({ host }) => host)).toEqual(['www.google.com']);
    expect(Object.fromEntries(asked[0].searchParams)).toEqual({ q: 'Storgata 1, Oslo', z: '15', output: 'embed' });
    await bakery.scrollIntoViewIfNeeded();
    await bakery.click();
    await expect(bakery.frameLocator('iframe').getByText('Map')).toBeVisible();
    expect(asked[1].host).toBe('www.openstreetmap.org');
    expect(asked[1].searchParams.get('marker')).toBe('59.9109,10.7523');
    expect(problems).toEqual([]);
    // Last, because it asks the frames something too, and they are from other websites.
    await check(site, 'map');
    await context.close();
  });

  test('a number counts from another one, at another pace, with another mark', async ({ page, browser, browserName }, info) => {
    await join(page, browserName, 'administrator', 'Kari Baker');
    const { address } = await make(page, [section([element('counter', { number: 1500, from: 9000, pace: 'gentle', separator: 'space', seconds: 1 })])]);
    const { page: site, context, problems } = await visitor(browser, info);
    await site.addInitScript(() => {
      window.shown = [];
      document.addEventListener('DOMContentLoaded', () => new MutationObserver((all) => { for (const { target } of all) if (target.dataset.now) window.shown.push(target.dataset.now); }).observe(document.body, { subtree: true, attributeFilter: ['data-now'] }));
    });
    await site.goto(address);
    const number = site.locator('.number');
    await expect(number).toHaveText('1\u00a0500');
    await expect.poll(() => number.evaluate((one) => one.dataset.now === undefined)).toBe(true);
    const shown = await site.evaluate(() => window.shown);
    expect(shown.every((one) => /^\d\u00a0\d{3}$/.test(one)), shown.join()).toBe(true);
    const numbers = shown.map((one) => Number(one.replace('\u00a0', '')));
    expect(numbers[0]).toBeGreaterThan(8500);
    expect(numbers).toEqual([...numbers].sort((one, other) => other - one));
    expect(problems).toEqual([]);
    await context.close();
  });

  test('a video of the site plays by itself from one second to another, stops, and never plays with less motion', async ({ page, browser, browserName }, info) => {
    await join(page, browserName, 'administrator', 'Kari Baker');
    const bread = await put(page, photo('bread.png'));
    const said = await sendFilm(page, bread.id);
    expect(said.picture.file.film).toMatchObject({ width: 128, height: 72 });
    const { address } = await make(page, [section([heading('Rye')], { backVideo: bread.id, backStart: 1, backEnd: 2, paddingBlockEnd: '300px' }), text('After', { base: { marginBlockStart: '200vh' } })]);
    const { page: site, context, problems } = await visitor(browser, info);
    await site.goto(address);
    const film = site.locator('video');
    await expect(film).toHaveClass(/b-plays/);
    const time = () => film.evaluate((one) => one.currentTime);
    const times = [];
    for (let index = 0; index < 25; index += 1) {
      times.push(await time());
      await site.evaluate(() => new Promise((done) => setTimeout(done, 80)));
    }
    expect(Math.min(...times)).toBeGreaterThan(0.85);
    expect(Math.max(...times)).toBeLessThan(2.4);
    expect(times.some((one, index) => one < times[index - 1]), `it begins again: ${times}`).toBe(true);
    const isPaused = () => film.evaluate((one) => one.paused);
    expect(await film.evaluate((one) => one.muted)).toBe(true);
    await site.getByText('After').scrollIntoViewIfNeeded();
    await expect.poll(isPaused).toBe(true);
    await site.getByText('Rye').scrollIntoViewIfNeeded();
    await expect.poll(isPaused).toBe(false);
    const stop = site.getByRole('checkbox', { name: 'Stop' });
    await stop.focus();
    await site.keyboard.press('Space');
    await expect.poll(isPaused).toBe(true);
    // Also when something else starts it, as WebKit does when it's stopped in the middle of a jump to its beginning.
    await film.evaluate((one) => one.play().catch(() => {}));
    await expect.poll(isPaused).toBe(true);
    await check(site, 'video behind');
    expect(problems).toEqual([]);
    await context.close();
    const calm = await visitor(browser, info, { reducedMotion: 'reduce' });
    await calm.page.goto(address);
    await expect(calm.page.locator('.b-back img')).toBeVisible();
    // Nothing of it was fetched. The video says so itself: WebKit on Linux tells of a request that never reaches the site.
    expect(await calm.page.locator('video').evaluate((one) => [one.paused, getComputedStyle(one).opacity, one.readyState, one.buffered.length])).toEqual([true, '0', 0, 0]);
    await calm.context.close();
  });

  test('a picture fills half of the section out to the edge, as high as the words, and is under them on a phone', async ({ page, browser, browserName }, info) => {
    await join(page, browserName, 'administrator', 'Kari Baker');
    const bread = await put(page, photo('bread.png', { width: 1600, height: 800 }));
    for (const [side, left] of [['half-end', 600], ['half-start', 0]]) {
      const inside = [element('container', {}, [heading('Rye'), text('We bake every morning. '.repeat(30))]), element('picture', { picture: bread.id, decorative: true }, undefined, { base: { reach: side } })];
      const { address } = await make(page, [section([text('Warm')], { backPicture: bread.id }), section([element('grid', {}, side === 'half-end' ? inside : inside.reverse(), { base: { columns: 2 } })])]);
      const { page: site, context, problems } = await visitor(browser, info);
      await site.goto(address);
      const [whole, picture] = [site.locator('.c-section').last(), site.locator('figure img')];
      const [around, there] = [await box(whole), await box(picture)];
      expect(there.left).toBeCloseTo(left, 0);
      expect(there.width).toBeCloseTo(600, 0);
      expect(there.top).toBeCloseTo(around.top, 0);
      expect(there.height).toBeCloseTo(around.height, 0);
      await site.setViewportSize(PHONE);
      const small = await box(picture);
      expect([small.left, small.width]).toEqual([0, PHONE.width]);
      expect(await site.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBe(0);
      expect(problems).toEqual([]);
      await context.close();
    }
  });

  test('a logo is as wide as somebody says, also when it is a drawing without a size', async ({ page, browser, browserName }, info) => {
    await join(page, browserName, 'administrator', 'Kari Baker');
    const [shape, bread] = [await put(page, drawing('logo.svg')), await put(page, photo('bread.png', { width: 1600, height: 800 }))];
    const logo = (id) => element('picture', { picture: id, decorative: true }, undefined, { base: { width: '200px', opacity: 60 } });
    const { address } = await make(page, [section([logo(shape.id), logo(bread.id)])]);
    const { page: site, context } = await visitor(browser, info);
    await site.goto(address);
    for (const one of await site.locator('figure img').all()) {
      expect((await box(one)).width).toBe(200);
      expect(await one.evaluate((img) => getComputedStyle(img.closest('figure')).filter + getComputedStyle(img).filter)).toContain('opacity(0.6)');
    }
    // No more is fetched than what is seen.
    expect(await site.locator('figure img').nth(1).evaluate((one) => one.currentSrc)).toMatch(/\/(320|480|640)\.webp$/);
    await context.close();
  });

  test('a frame has a gap and room of its own, and a list has icons', async ({ page, browser, browserName }, info) => {
    await join(page, browserName, 'administrator', 'Kari Baker');
    const { address } = await make(page, [section([
      element('container', {}, [text('In a frame')], { base: { frameWidth: '1px', frameGap: '10px', frameColor: '#ff9b7f', radiusTopStart: '40px' } }),
      element('list', {}, [element('list-item', { text: 'Rye' }), element('list-item', { text: 'Oats' })], { base: { bullet: 'check', bulletColor: '#c2410c' } }),
    ])]);
    const { page: site, context, problems } = await visitor(browser, info);
    await site.goto(address);
    expect(await site.locator('.c-container').evaluate((one) => {
      const { outlineWidth, outlineOffset, outlineColor, marginInlineStart, borderTopLeftRadius } = getComputedStyle(one);
      return { outlineWidth, outlineOffset, outlineColor, marginInlineStart, borderTopLeftRadius };
    })).toEqual({ outlineWidth: '1px', outlineOffset: '10px', outlineColor: 'rgb(255, 155, 127)', marginInlineStart: '11px', borderTopLeftRadius: '40px' });
    await expect(site.getByRole('list').locator('li > svg')).toHaveCount(2);
    expect(await site.locator('li > svg').first().evaluate((one) => getComputedStyle(one).color)).toBe('rgb(194, 65, 12)');
    await check(site, 'frame and list');
    expect(problems).toEqual([]);
    await context.close();
  });

  test('a number counts up when it is seen, and is there for everybody from the start', async ({ page, browser, browserName }, info) => {
    await join(page, browserName, 'administrator', 'Kari Baker');
    const { address } = await make(page, [section([element('counter', { number: 3000, before: 'over ', after: ' loaves' })])]);
    const { page: site, context, problems } = await visitor(browser, info);
    await site.addInitScript(() => {
      window.shown = [];
      document.addEventListener('DOMContentLoaded', () => new MutationObserver((all) => { for (const { target } of all) window.shown.push(target.dataset.now); }).observe(document.body, { subtree: true, attributeFilter: ['data-now'] }));
    });
    await site.goto(address);
    const number = site.locator('.number');
    const { width } = await box(site.locator('.c-counter'));
    // The words never change, for whoever listens.
    await expect(number).toHaveText('3,000');
    await expect.poll(() => number.evaluate((one) => one.dataset.now === undefined)).toBe(true);
    const all = await site.evaluate(() => window.shown);
    const numbers = all.filter(Boolean).map((one) => Number(one.replace(',', '')));
    expect(numbers[0]).toBeLessThan(500);
    expect(numbers.length).toBeGreaterThan(5);
    expect(numbers).toEqual([...numbers].sort((one, other) => one - other));
    expect((await box(site.locator('.c-counter'))).width).toBe(width);
    await context.close();
    for (const more of [{ javaScriptEnabled: false }, { reducedMotion: 'reduce' }]) {
      const still = await visitor(browser, info, more);
      await still.page.goto(address);
      await expect(still.page.locator('.number')).toHaveText('3,000');
      await expect(still.page.locator('[data-now]')).toHaveCount(0);
      if (more.reducedMotion) {
        // While it counts, the number stands where it ends up. One that is a pixel away is black where the other one is white.
        const counted = still.page.locator('.number');
        const after = await counted.screenshot();
        await counted.evaluate((one) => { one.dataset.now = one.textContent; });
        expect(await apart(still.context, after, await counted.screenshot())).toBeLessThan(0.4);
      }
      await still.context.close();
    }
    expect(problems).toEqual([]);
  });

  test('what comes from above comes from there', async ({ page, browser, browserName }, info) => {
    await join(page, browserName, 'administrator', 'Kari Baker');
    const { address } = await make(page, [section([text('Then', { base: { marginBlockEnd: '120vh' } }), text('Later', { motion: { seen: 'from-above' } })])]);
    const { page: site, context } = await visitor(browser, info);
    await site.goto(address);
    const later = site.getByText('Later', { exact: true });
    await expect(later).toHaveClass(/m-waits/);
    expect(await later.evaluate((one) => {
      one.classList.replace('m-waits', 'm-plays');
      const [moves] = one.getAnimations();
      moves.pause();
      moves.currentTime = 0;
      return Number.parseFloat(getComputedStyle(one).translate.split(' ')[1]);
    })).toBeLessThan(0);
    await context.close();
  });
});

test.describe('where somebody builds', () => {
  const root = () => [section([heading('Our bread'), text('We bake every morning.')])];
  const styleOf = async (page, id) => (await api(page, 'GET', `/entries/${id}`)).content.root[0].style?.base ?? null;
  const group = (it, name) => it.panel.getByRole('group', { name, exact: true });

  test('somebody chooses a gradient and a picture for a section, and finds them in the code', async ({ page, browserName }) => {
    const it = await build(page, browserName, { root: root() });
    const bread = await put(page, photo('bread.png'));
    await it.canvas.locator('.c-section').click({ position: { x: 5, y: 5 } });
    await it.panel.getByRole('tab', { name: 'Style' }).click();
    await it.panel.getByLabel('Gradient', { exact: true }).selectOption('linear');
    await it.saved();
    expect((await styleOf(page, it.id)).gradient).toBe('linear(120deg, color.accent, color.surface)');
    await it.panel.getByRole('button', { name: '90°' }).click();
    await it.saved();
    expect((await styleOf(page, it.id)).gradient).toBe('linear(90deg, color.accent, color.surface)');
    await page.getByRole('button', { name: 'Undo' }).click();
    await it.saved();
    expect((await styleOf(page, it.id)).gradient).toBe('linear(120deg, color.accent, color.surface)');
    // What makes no sense yet isn't there.
    const behind = group(it, 'Picture or video behind');
    await expect(behind.getByLabel('How it fills', { exact: true })).toBeHidden();
    await behind.getByRole('button', { name: 'Choose a picture' }).click();
    await page.getByRole('dialog', { name: 'Choose a picture' }).locator('.tile').filter({ has: page.locator(`[value="${bread.id}"]`) }).dblclick();
    await expect.poll(async () => (await styleOf(page, it.id)).backPicture).toBe(bread.id);
    await expect(it.canvas.locator('.b-back img')).toBeVisible();
    await expect(behind.getByLabel('How it fills', { exact: true })).toBeVisible();
    await page.keyboard.press(`${MOD}+e`);
    await expect(it.code).toHaveValue(new RegExp(`backPicture: ${bread.id}`));
    await it.code.fill((await it.code.inputValue()).replace('linear(120deg, color.accent, color.surface)', 'linear(120deg, #e66c25, #f47e18), nonsense(1)'));
    await expect(page.locator('[data-problem]')).toBeVisible();
    await check(page, 'backgrounds', { widths: [1440] });
  });

  test('somebody sends a video of their own, and it is there with a picture from its beginning', async ({ page, browserName }) => {
    const it = await build(page, browserName, { root: root() });
    await it.canvas.locator('.c-section').click({ position: { x: 5, y: 5 } });
    await it.panel.getByRole('tab', { name: 'Style' }).click();
    const behind = group(it, 'Picture or video behind');
    const file = page.waitForEvent('filechooser');
    await behind.getByRole('button', { name: 'Send a video' }).click();
    await (await file).setFiles(clip('oven.mp4'));
    await expect.poll(async () => (await styleOf(page, it.id))?.backVideo ?? null).toMatch(/^[\da-f-]{36}$/);
    await expect(it.canvas.locator('.b-back img')).toBeVisible();
    // Nothing plays where somebody builds, and nothing is asked for.
    await expect(it.canvas.locator('video')).toHaveCount(0);
    await behind.getByText('More', { exact: true }).click();
    await behind.getByRole('spinbutton', { name: 'From this second' }).fill('1');
    await it.saved();
    expect((await styleOf(page, it.id)).backStart).toBe(1);
  });

  test('a list with icons keeps its words where they can be written', async ({ page, browserName }) => {
    const it = await build(page, browserName, { root: [element('list', {}, [element('list-item', { text: 'Rye' })], { base: { bullet: 'check' } })] });
    const words = it.canvas.getByText('Rye', { exact: true });
    await words.dblclick();
    await page.keyboard.press(END);
    await page.keyboard.type(' bread');
    await expect.poll(async () => (await it.stored())[0].at(-1)).toEqual(['list-item', 'Rye bread']);
    await expect(it.canvas.locator('li > svg')).toHaveCount(1);
  });

  test('a color of the site gets a name, and can be chosen', async ({ page, browserName }) => {
    const it = await build(page, browserName, { root: root() });
    await page.getByRole('tab', { name: 'Design' }).click();
    const name = `Crust ${crypto.randomUUID().slice(0, 4)}`;
    await page.getByLabel('A color of your own', { exact: true }).fill(name);
    await page.keyboard.press('Enter');
    const short = name.toLowerCase().replace(' ', '-');
    await expect(page.locator(`[data-token="color.${short}"]`)).toBeVisible();
    await expect(it.canvas.locator('.c-section')).toBeVisible();
  });
});
