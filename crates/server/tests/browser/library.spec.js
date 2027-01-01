// The library of pictures (record 0009, build step 2). All tests share one site, so each person looks at their own
// pictures, and nobody uploads the same file as another.
import { AVIF, corners, drawing, film, photo, put, turned } from './pictures.js';
import { check, choosesFiles, expect, forgetLostRequests, heading, join, notice, PHONE, press, test } from './support.js';

const MINE = '/dashboard/media?by=me';
const button = (within, name) => within.getByRole('button', { name, exact: true });
const tiles = (page) => page.locator('[data-tile]');
const names = (page) => tiles(page).locator('b');
const row = (page, name) => page.locator('.upload').filter({ hasText: name });
const choose = (page, files) => page.locator('.topbar [data-files="library"]').setInputFiles(files);

const send = (page, method, path, body) => page.evaluate(async ([method, path, body]) => {
  const answer = await fetch(`/api/v1${path}`, { method, headers: { 'content-type': 'application/json' }, body: body && JSON.stringify(body) });
  return answer.json();
}, [method, path, body]);

const write = (page, title, { id }) => send(page, 'POST', '/content/post', { title, content: { root: [{ type: 'core/picture', props: { picture: id } }] } });

/** Let the test decide when the server hears about uploads. */
async function hold(page, path = '**/api/v1/media?*') {
  const waiting = [];
  let isOpen = false;
  await page.route(path, async (route) => {
    if (route.request().method() === 'POST' && !isOpen) await new Promise((go) => waiting.push(go));
    await route.continue();
  });
  return () => {
    isOpen = true;
    waiting.splice(0).forEach((go) => go());
  };
}

test('files are uploaded in line, and each says how it went', async ({ page, browserName }) => {
  await join(page, browserName, 'author', 'Uma Uploader');
  await page.goto(MINE);
  const same = photo('same.png');
  await choose(page, [same]);
  await expect(names(page)).toHaveText(['same.png']);
  await expect(page.locator('.uploads')).toBeHidden();
  await expect(tiles(page).first()).toHaveClass(/is-new/);

  const go = await hold(page);
  await choose(page, [
    photo('one.png'), photo('two.png'), { ...same, name: 'again.png' }, drawing('old-logo.svg', '<script href="https://cdn.example/x.js"/>'),
    { name: 'IMG_1.HEIC', mimeType: 'image/heic', buffer: Buffer.from('x') }, { name: 'notes.txt', mimeType: 'text/plain', buffer: Buffer.from('x') },
    { name: 'tricky.png', mimeType: 'image/png', buffer: Buffer.from('not a picture at all') },
  ]);
  await expect(page.getByRole('heading', { name: '5 pictures left' })).toBeVisible();
  await expect(row(page, 'one.png').getByRole('progressbar', { name: 'Progress for one.png' })).toBeVisible();
  await expect(row(page, 'one.png').locator('canvas')).toBeVisible();
  await expect(row(page, 'old-logo.svg')).toContainText('Waiting in line');
  await expect(row(page, 'IMG_1.HEIC')).toContainText('Save the picture as JPEG');
  await expect(row(page, 'notes.txt')).toContainText('We couldn’t find a picture in this file');
  await check(page, 'uploading');
  go();
  await expect(row(page, 'old-logo.svg')).toContainText('It has a script inside, on line 2');
  await expect(row(page, 'old-logo.svg').locator('code')).toHaveText('2<script href="https://cdn.example/x.js"/>');
  await expect(row(page, 'old-logo.svg')).toContainText('Save the drawing again without scripts');
  await expect(row(page, 'tricky.png')).toContainText('We couldn’t find a picture in this file');
  await expect(row(page, 'again.png')).toContainText('Already here, as “same.png”');
  await expect(page.getByRole('heading', { name: 'Done' })).toBeVisible();
  await expect(names(page)).toHaveCount(3);
  expect((await names(page).allTextContents()).sort()).toEqual(['one.png', 'same.png', 'two.png']);
  await check(page, 'uploaded');
  // What went wrong stays until it's answered, and the keyboard goes on with the next one.
  await expect(page.locator('.upload')).toHaveCount(5);
  await button(row(page, 'old-logo.svg'), 'Remove old-logo.svg from the list').press('Enter');
  await expect(button(row(page, 'IMG_1.HEIC'), 'Remove IMG_1.HEIC from the list')).toBeFocused();
  await row(page, 'again.png').getByRole('link', { name: 'Show' }).click();
  await heading(page, 'same.png');
});

/** The color of a picture on the page near its left and its right edge, as `[red, green, blue, alpha]`. */
const edges = (page, picture) => page.evaluate(async (src) => {
  const image = Object.assign(new Image(), { src });
  await image.decode();
  const [width, height] = [image.naturalWidth, image.naturalHeight];
  const context = Object.assign(document.createElement('canvas'), { width, height }).getContext('2d');
  context.drawImage(image, 0, 0);
  return [0.1, 0.9].map((part) => [...context.getImageData(Math.floor(width * part), Math.floor(height / 2), 1, 1).data]);
}, picture.file.copies.at(-1).address);
/** The newest picture in the grid, as the API knows it. */
const newest = async (page) => (await send(page, 'GET', `/media/${await tiles(page).first().getAttribute('data-key')}`)).picture;

test('a picture that is too large is made smaller, and still looks the same', async ({ page, browserName }) => {
  await join(page, browserName, 'author', 'Siri Smaller');
  await page.goto(MINE);
  // Too many pixels, and held on its side. Only the site knows how many are too many.
  await choose(page, [await turned(page, 'harbor.jpg', [2100, 1400])]);
  const says = /We made the picture smaller so it fits: 1,73\d × 1,15\d\./;
  await expect(row(page, 'harbor.jpg')).toContainText(says);
  await expect(page.locator('[role=status]').filter({ hasText: says })).toHaveCount(1);
  await expect(names(page)).toHaveText(['harbor.jpg']);
  await check(page, 'made-smaller');
  await page.setViewportSize({ width: 1280, height: 800 });
  const [left, right] = await edges(page, await newest(page));
  expect([left[0] > 180, left[2] < 90, right[0] < 90, right[2] > 180]).toEqual([true, true, true, true]);
  await button(row(page, 'harbor.jpg'), 'Remove harbor.jpg from the list').click();

  // Too many bytes, and half of it is seen through.
  await choose(page, [photo('glass.png', { clear: true, note: 2_200_000 })]);
  await expect(row(page, 'glass.png')).toContainText('We made the picture smaller so it fits');
  await expect(names(page)).toHaveText(['glass.png', 'harbor.jpg']);
  expect((await edges(page, await newest(page))).map((color) => color[3])).toEqual([0, 255]);
});

test('a drawing with more than browsers show quickly is saved as a picture that looks the same', async ({ page, browserName }) => {
  await join(page, browserName, 'author', 'Dagny Drawn');
  await page.goto(MINE);
  // Red to the left and nothing to the right, with thousands of see-through groups that hold nothing.
  const file = drawing('map.svg', `<path fill="red" d="M0 0H20V30H0Z"/><g>${'<g opacity=".5"/>'.repeat(2_000)}</g>`);
  await choose(page, [file]);
  await expect(row(page, 'map.svg')).toContainText('Some browsers would show this drawing slowly or differently, so we saved it as a sharp picture.');
  await expect(names(page)).toHaveText(['map.png']);
  await check(page, 'drawing-saved-as-picture', { widths: [PHONE.width] });
  const picture = await newest(page);
  expect(picture.file).toMatchObject({ width: 1632, height: 1224 });
  const [left, right] = await edges(page, picture);
  expect([left[0] > 230, left[3], right[3]]).toEqual([true, 255, 0]);
});

/** What `asPicture` makes of a drawing that is 40 wide and 30 high: its size, how many pixels it takes to get from the red
 * square on the left to nothing, and how much there is in the box from 25 to 35 and from 5 to 25. */
const drawnAs = (page, inside, limits = { bytes: 25_000_000, pixels: 16_000_000 }) => page.evaluate(async ([inside, limits]) => {
  const { asPicture } = await import('/dashboard/media/smaller.js');
  const text = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 30"><path fill="red" d="M0 0H20V30H0Z"/>${inside}</svg>`;
  const made = await asPicture(new File([text], 'a.svg', { type: 'image/svg+xml' }), limits);
  if (!made) return null;
  const { file, width, height } = made;
  const context = Object.assign(document.createElement('canvas'), { width, height }).getContext('2d', { willReadFrequently: true });
  context.drawImage(await createImageBitmap(file), 0, 0);
  const row = context.getImageData(0, 1, width, 1).data;
  let edge = 0;
  for (let x = 0; x < width; x += 1) edge += row[x * 4 + 3] > 0 && row[x * 4 + 3] < 255;
  const box = context.getImageData(width * 25 / 40, height * 5 / 30, width / 4, height * 20 / 30).data;
  let filled = 0;
  for (let at = 3; at < box.length; at += 4) filled += box[at] > 60;
  return { type: file.type, name: file.name, size: [width, height], edge, filled: filled / (box.length / 4) };
}, [inside, limits]);

test('whatever a drawing has, the picture of it is sharp on every screen', async ({ page, browserName, problems }) => {
  await join(page, browserName, 'author', 'Skarp Sharp');
  await page.goto(MINE);
  const box = 'x="25" y="5" width="10" height="20"';
  const small = photo('small.png', { width: 8, height: 8 }).buffer.toString('base64');
  for (const [what, inside, least, most] of [
    ['text', '<text x="25" y="24" font-size="22" font-family="sans-serif" font-weight="bold">H</text>', 0.2, 0.9],
    ['text along a line', '<path id="a" fill="none" d="M24 24H40"/><text font-size="20"><textPath href="#a">M</textPath></text>', 0.1, 0.9],
    ['an effect', `<filter id="a"><feGaussianBlur stdDeviation=".3"/></filter><rect ${box} filter="url(#a)"/>`, 0.9, 1],
    ['a mask', `<mask id="a"><rect x="25" y="5" width="5" height="20" fill="#fff"/></mask><rect ${box} mask="url(#a)"/>`, 0.45, 0.55],
    ['a pattern', `<pattern id="a" width="2" height="2" patternUnits="userSpaceOnUse"><rect width="1" height="2"/></pattern><rect ${box} fill="url(#a)"/>`, 0.4, 0.6],
    ['an arrowhead', '<marker id="a" markerWidth="9" markerHeight="9" refX="4" refY="4" markerUnits="userSpaceOnUse"><rect width="9" height="9"/></marker><path d="M30 15h1" marker-start="url(#a)"/>', 0.3, 0.5],
    ['a picture', `<image ${box} preserveAspectRatio="none" href="data:image/png;base64,${small}"/>`, 0.9, 1],
    ['a style sheet', `<style>.b{fill:none}</style><rect ${box} class="b"/><text y="9">.</text>`, 0, 0],
    ['colors that are mixed', `<rect ${box} fill="blue" style="mix-blend-mode:multiply"/>`, 0.99, 1],
  ]) {
    const made = await drawnAs(page, inside);
    // As wide as the site's largest copy, which is twice as many pixels as most screens show.
    expect(made, what).toMatchObject({ type: 'image/png', name: 'a.png', size: [2560, 1920] });
    expect(made.edge, what).toBeLessThanOrEqual(1);
    expect(made.filled, what).toBeGreaterThanOrEqual(least);
    expect(made.filled, what).toBeLessThanOrEqual(most);
  }
  // As many pixels as the site takes, and still sharp.
  expect(await drawnAs(page, '', { bytes: 25_000_000, pixels: 1_000_000 })).toMatchObject({ size: [1154, 866] });
  // A file that isn't a drawing at all.
  expect(await page.evaluate(async () => {
    const { asPicture } = await import('/dashboard/media/smaller.js');
    return asPicture(new File(['<svg'], 'a.svg'), { bytes: 1e6, pixels: 1e6 });
  })).toBeNull();
  // WebKit says that styles aren't used while a drawing is only read. They are when it's drawn, as was just seen.
  problems.splice(0, Infinity, ...problems.filter((text) => !text.startsWith('Refused to apply a stylesheet')));
});

test('a moving picture that is too large is never made into one that stands still', async ({ page, browserName }) => {
  await join(page, browserName, 'author', 'Mons Moving');
  await page.goto(MINE);
  const moving = film('dance.gif');
  // The same film, with a long note that no program shows.
  const note = Buffer.concat(Array(8_500).fill(Buffer.concat([Buffer.from([255]), Buffer.alloc(255, 65)])));
  const end = moving.buffer.subarray(0, -1);
  moving.buffer = Buffer.concat([end, Buffer.from([0x21, 0xfe]), note, Buffer.from([0, 0x3b])]);
  await choose(page, [moving]);
  await expect(row(page, 'dance.gif')).toContainText('A file can have up to 2 MB, and this one has more. Make it a bit smaller, and it will fit.');
  await expect(names(page)).toHaveCount(0);
});

/** What `smaller` makes of a file with half as many pixels to each side: its type, its size, and which color is in each
 * corner. `null` when it doesn't touch it. */
const madeSmaller = (page, file, pixels = 600) => page.evaluate(async ([bytes, name, type, pixels]) => {
  const { smaller } = await import('/dashboard/media/smaller.js');
  const file = new File([Uint8Array.from(atob(bytes), (letter) => letter.charCodeAt(0))], name, { type });
  const made = await smaller(file, { bytes: 1_000_000, pixels });
  if (!made) return null;
  const { width, height } = made;
  const context = Object.assign(document.createElement('canvas'), { width, height }).getContext('2d');
  context.drawImage(await createImageBitmap(made.file), 0, 0);
  const color = (x, y) => {
    const [red, green, blue, alpha] = context.getImageData(Math.floor(width * x), Math.floor(height * y), 1, 1).data;
    if (alpha < 128) return '-';
    return red > 180 && green > 180 ? 'W' : red > 180 ? 'R' : blue > 180 ? 'B' : green > 100 ? 'G' : '?';
  };
  return [made.file.type, `${width}x${height}`, color(0.2, 0.2) + color(0.8, 0.2) + color(0.2, 0.8) + color(0.8, 0.8)];
}, [file.buffer.toString('base64'), file.name, file.mimeType, pixels]);

test('a file is what is in it, and is made smaller without losing anything', async ({ page, browserName }) => {
  await join(page, browserName, 'author', 'Eva Exact');
  await page.goto(MINE);
  // How the corners are seen, for each way to hold a camera.
  const seen = ['RGBW', 'GRWB', 'WBGR', 'BWRG', 'RBGW', 'BRWG', 'WGBR', 'GWRB'];
  for (const format of ['webp', 'png']) {
    for (const [index, colors] of seen.entries()) {
      const file = { name: `a.${format}`, mimeType: `image/${format}`, buffer: corners(format, index + 1) };
      const made = await madeSmaller(page, file);
      expect(made?.slice(1), `${format} ${index + 1}`).toEqual([index < 4 ? '30x20' : '20x30', colors]);
    }
  }
  // Half of it is seen through, whatever its name says.
  const clear = photo('photo.jpg', { width: 60, height: 40, clear: true });
  expect((await madeSmaller(page, { ...clear, mimeType: 'image/jpeg' }))[2]).toMatch(/^-[^-]-[^-]$/);

  // Whatever moves, or could move, stays as it is.
  const moving = film('dance.gif');
  const second = moving.buffer.lastIndexOf(Buffer.from([0x21, 0xf9]));
  const stray = Buffer.concat([moving.buffer.subarray(0, second), Buffer.from([0]), moving.buffer.subarray(second)]);
  for (const [name, mimeType, buffer] of [
    ['film.gif', 'image/gif', moving.buffer], ['stray.gif', 'image/gif', stray], ['cut.gif', 'image/gif', moving.buffer.subarray(0, second)],
    ['film.avif', 'image/avif', AVIF.film], ['film.jpg', 'image/jpeg', AVIF.film],
  ]) expect(await madeSmaller(page, { name, mimeType, buffer }, 1), name).toBeNull();
  const single = Buffer.concat([moving.buffer.subarray(0, second), Buffer.from([0x3b])]);
  expect((await madeSmaller(page, { name: 'one.gif', mimeType: 'image/gif', buffer: single }))?.[1]).toBe('1x1');

  // No pixels at all are none.
  await expect(madeSmaller(page, clear, 0)).rejects.toThrow('at least one pixel');
});

test('a broken connection and a cancelled upload leave nothing, and can be tried again', async ({ page, browserName, problems }) => {
  await join(page, browserName, 'author', 'Bo Broken');
  await page.goto(MINE);
  await page.route('**/api/v1/media?*', (route) => (route.request().method() === 'POST' ? route.abort() : route.continue()));
  await choose(page, [photo('lost.png')]);
  await expect(row(page, 'lost.png')).toContainText('The connection was lost');
  await check(page, 'upload-broke', { widths: [PHONE.width] });
  await page.unroute('**/api/v1/media?*');
  await button(row(page, 'lost.png'), 'Try again').click();
  await expect(names(page)).toHaveText(['lost.png']);
  forgetLostRequests(problems);

  const go = await hold(page);
  await choose(page, [photo('a.png'), photo('b.png'), photo('c.png'), photo('d.png')]);
  await button(row(page, 'd.png'), 'Cancel d.png').click();
  await button(row(page, 'a.png'), 'Cancel a.png').click();
  await expect(page.getByRole('heading', { name: '2 pictures left' })).toBeVisible();
  await button(page, 'Cancel all').click();
  await expect(page.locator('.uploads')).toBeHidden();
  go();
  await page.reload();
  await expect(names(page)).toHaveText(['lost.png']);
  forgetLostRequests(problems);
});

test('on a site where others never stop, an upload still leaves the list', async ({ page, browserName }) => {
  await join(page, browserName, 'author', 'Bea Busy');
  await page.goto(MINE);
  // Each time the page asks what is new, somebody has changed something again before it hears the answer.
  await page.evaluate(async () => {
    const { refresh } = await import('/dashboard/refresh.js');
    const get = window.fetch;
    window.fetch = async (...asked) => {
      const answer = await get(...asked);
      if (asked[1]?.headers?.['x-by-itself']) refresh();
      return answer;
    };
    refresh();
  });
  await choose(page, [photo('among-others.png')]);
  await expect(names(page)).toHaveText(['among-others.png']);
  await expect(page.locator('.uploads')).toBeHidden();
});

test('files are dropped anywhere in the window, with a ghost', async ({ page, browserName }) => {
  await join(page, browserName, 'author', 'Dina Dropper');
  await page.goto(MINE);
  const drag = (name, x, y, files) => page.evaluate(([name, clientX, clientY, files]) => {
    const dataTransfer = new DataTransfer();
    for (const [name, type, bytes] of files) dataTransfer.items.add(new File([Uint8Array.from(atob(bytes), (letter) => letter.charCodeAt(0))], name, { type }));
    document.querySelector('.topbar').dispatchEvent(new DragEvent(name, { dataTransfer, clientX, clientY, bubbles: true, cancelable: true }));
  }, [name, x, y, files.map(({ name, mimeType, buffer }) => [name, mimeType, buffer.toString('base64')])]);
  const files = [photo('dropped.png'), drawing('sign.svg')];
  await drag('dragover', 300, 300, files);
  await expect(page.locator('.ghost')).toHaveText('2 pictures');
  await expect(page.getByText('Drop to upload')).toBeVisible();
  const from = await page.locator('.ghost').boundingBox();
  await drag('dragover', 420, 380, files);
  const to = await page.locator('.ghost').boundingBox();
  expect([Math.round(to.x - from.x), Math.round(to.y - from.y)]).toEqual([120, 80]);
  await drag('drop', 420, 380, files);
  await expect(page.locator('.ghost')).toHaveCount(0);
  await expect(page.getByText('Drop to upload')).toBeHidden();
  await expect(names(page)).toHaveCount(2);
});

test('several are moved to the trash after naming the pages that use them, and come back', async ({ page, browserName }) => {
  await join(page, browserName, 'editor', 'Tor Trash');
  const [bread, butter] = [await put(page, photo('bread.png')), await put(page, photo('butter.png'))];
  await put(page, photo('jam.png'));
  await page.goto(MINE);
  // With the keyboard.
  await page.getByRole('checkbox', { name: 'Select butter.png' }).press('Space');
  await expect(page.getByText('1 selected')).toBeVisible();
  await button(page, 'Move to trash').press('Enter');
  await expect(names(page)).toHaveText(['jam.png', 'bread.png']);
  await expect(page.locator('.toast')).toContainText('The picture is in the trash');
  await button(page.locator('.toast'), 'Undo').click();
  await expect(names(page)).toHaveText(['jam.png', 'butter.png', 'bread.png']);

  await write(page, 'Breakfast', bread);
  await page.getByRole('checkbox', { name: 'Select bread.png' }).check();
  await page.getByRole('checkbox', { name: 'Select jam.png' }).check();
  await expect(page.getByText('2 selected')).toBeVisible();
  await check(page, 'library-chosen');
  await button(page, 'Move to trash').click();
  const ask = page.getByRole('alertdialog', { name: 'Some of these are in use' });
  await expect(ask.getByRole('link')).toHaveText(['Breakfast']);
  await expect(button(ask, 'Cancel')).toBeFocused();
  await check(page, 'library-ask', { widths: [PHONE.width] });
  await button(ask, 'Cancel').click();
  await expect(names(page)).toHaveCount(3);
  await button(page, 'Move to trash').click();
  await button(ask, 'Move to trash').click();
  await expect(names(page)).toHaveText(['butter.png']);
  await expect(page.locator('.toast')).toContainText('2 pictures are in the trash');
  await button(page.locator('.toast'), 'Undo').click();
  await expect(names(page)).toHaveCount(3);
  expect((await send(page, 'GET', `/media/${butter.id}`)).picture.trash).toBeNull();
});

test('the library is searched while someone types, and the address follows', async ({ page, browserName }) => {
  await join(page, browserName, 'author', 'Sia Search');
  const bread = await put(page, photo('bread.png'));
  await put(page, photo('IMG_1.png'));
  await send(page, 'POST', `/media/${bread.id}/change`, { version: bread.version, description: 'Rye, with seeds' });
  await page.goto(MINE);
  const search = page.getByRole('searchbox', { name: 'Search pictures' });
  await search.pressSequentially('SEEDS');
  await expect(names(page)).toHaveText(['bread.png']);
  await expect(page).toHaveURL(/by=me&search=SEEDS$/);
  await expect(search).toBeFocused();
  await search.fill('nothing like it');
  await expect(page.getByText('No pictures match.')).toBeVisible();
  await check(page, 'library-none', { widths: [PHONE.width] });
  await search.fill('');
  await expect(names(page)).toHaveCount(2);
  await page.getByRole('link', { name: /^No description/ }).click();
  await expect(names(page)).toHaveText(['IMG_1.png']);
  await expect(tiles(page)).toContainText('No description');
  await page.getByLabel('Uploaded by').selectOption('By anyone');
  await expect(page).not.toHaveURL(/by=me/);
});

test('what describes a picture is saved while it is written, and not lost when the connection is', async ({ page, browserName, context, problems }) => {
  await join(page, browserName, 'author', 'Dag Describer');
  const picture = await put(page, photo('bread.png', { width: 1400, height: 900 }));
  await page.goto(`/dashboard/media/${picture.id}`);
  await heading(page, 'bread.png');
  const now = async () => (await send(page, 'GET', `/media/${picture.id}`)).picture;
  const state = page.locator('[data-save]');
  const description = page.getByRole('textbox', { name: 'Description' });
  await description.fill('A bread');
  await expect(state).toHaveText('Saving');
  await expect(state).toHaveText('Saved');
  await page.getByRole('textbox', { name: 'Caption' }).fill('Fresh');
  await page.getByRole('textbox', { name: 'Name', exact: true }).fill('Bread');
  await expect(state).toHaveText('Saved');
  await expect.poll(now).toMatchObject({ name: 'Bread', description: 'A bread', caption: 'Fresh' });
  await expect(page).toHaveTitle(/^Bread/);

  await context.setOffline(true);
  await description.fill('A bread on a table');
  await expect(state).toHaveText('Not saved');
  await context.setOffline(false);
  await expect(state).toHaveText('Saved');
  await expect.poll(async () => (await now()).description).toBe('A bread on a table');
  forgetLostRequests(problems);

  // Only decoration has no description. Whoever changes their mind still has the text.
  await page.getByRole('checkbox', { name: 'Only decoration' }).check();
  await expect.poll(now).toMatchObject({ decorative: true, description: '' });
  await expect(description).toHaveValue('A bread on a table');
  await page.getByRole('checkbox', { name: 'Only decoration' }).uncheck();
  await expect.poll(now).toMatchObject({ decorative: false, description: 'A bread on a table' });

  // Someone else writes something else, and then the same.
  await send(page, 'POST', `/media/${picture.id}/change`, { version: (await now()).version, caption: 'Baked today' });
  await expect(page.getByRole('textbox', { name: 'Caption' })).toHaveValue('Baked today');
  await check(page, 'picture');
});

/** The page of a new picture, where nothing is sent by itself before the clock is moved. So the news is always first. */
async function described(page, browserName, person = 'editor') {
  await join(page, browserName, person, 'Dag Describer');
  const { id } = await put(page, photo('buns.png', { width: 1400, height: 900 }));
  await page.goto(`/dashboard/media/${id}`);
  await heading(page, 'buns.png');
  await page.clock.install();
  const now = async () => (await send(page, 'GET', `/media/${id}`)).picture;
  const field = (name) => page.getByRole('textbox', { name, exact: name === 'Name' });
  return {
    id,
    now,
    field,
    theirs: async (edit) => send(page, 'POST', `/media/${id}/change`, { version: (await now()).version, ...edit }),
    type: (name, words) => field(name).evaluate((field, words) => {
      field.value = words;
      field.dispatchEvent(new Event('input', { bubbles: true }));
    }, words),
    sent: () => page.clock.runFor(2_000),
    state: page.locator('[data-save]'),
    notice: page.locator('.notice').filter({ hasText: 'Someone else has changed this in the meantime' }),
  };
}

test('the rule for a field that two people change', async ({ page }) => {
  await page.goto('/dev/design');
  const after = await page.evaluate(async () => {
    const { compare } = await import('/dashboard/meanwhile.js');
    const all = [];
    // Every combination of three values, the empty one and one that isn't a text among them.
    const values = ['a', 'b', 'c', '', null];
    for (const base of values) for (const mine of values) for (const theirs of values) all.push([base, mine, theirs, compare(base, mine, theirs)]);
    return { all, spaces: compare('a', ' a ', 'b'), ticks: compare(false, true, true) };
  });
  expect(after.all).toHaveLength(125);
  for (const [base, mine, theirs, got] of after.all) {
    const [isMine, isTheirs] = [mine !== base, theirs !== base];
    const wanted = isMine && isTheirs && mine !== theirs ? { value: mine, base, isAsked: true }
      : { value: isMine ? mine : theirs, base: theirs, isAsked: false };
    expect(got, JSON.stringify([base, mine, theirs])).toEqual(wanted);
  }
  expect(after.spaces).toEqual({ value: 'b', base: 'b', isAsked: false });
  expect(after.ticks).toEqual({ value: true, base: true, isAsked: false });
});

test('what someone else writes about a picture meanwhile is never written over without a choice', async ({ page, browserName }) => {
  const { now, field, theirs, type, sent, state, notice } = await described(page, browserName, 'author');
  await type('Caption', 'Mine');
  await theirs({ caption: 'Theirs' });
  await expect(notice).toContainText('Caption: Theirs');
  await sent();
  await expect(state).toHaveText('Not saved');
  expect((await now()).caption).toBe('Theirs');
  await expect(field('Caption')).toHaveValue('Mine');
  // Everything else is still saved.
  await type('Description', 'Six buns');
  await sent();
  await expect.poll(now).toMatchObject({ caption: 'Theirs', description: 'Six buns' });
  await expect(state).toHaveText('Not saved');
  await check(page, 'picture-meanwhile');
  await page.setViewportSize({ width: 1280, height: 800 });
  await notice.getByRole('button', { name: 'Keep mine' }).click();
  await expect(notice).toHaveCount(0);
  await expect(field('Caption')).toBeFocused();
  await expect.poll(async () => (await now()).caption).toBe('Mine');
  await expect(state).toHaveText('Saved');

  await type('Caption', 'Mine again');
  await theirs({ caption: 'Theirs again' });
  await notice.getByRole('button', { name: 'Use theirs' }).click();
  await expect(field('Caption')).toHaveValue('Theirs again');
  await sent();
  await expect(state).toHaveText('Saved');
  expect((await now()).caption).toBe('Theirs again');
});

test('each field of a picture is a choice of its own, about what is there now', async ({ page, browserName }) => {
  const { now, field, theirs, type, sent, state, notice } = await described(page, browserName);
  await type('Caption', 'Mine');
  await type('Name', 'my-name.png');
  await theirs({ caption: 'First', name: 'their-name.png' });
  await expect(notice.locator('[data-theirs] p')).toHaveText(['Caption: First', 'Name: their-name.png']);
  // Whoever is about to choose keeps their place, and hears the new one once.
  const row = notice.locator('[data-theirs] > div').first();
  await row.getByRole('button', { name: 'Keep mine' }).focus();
  await notice.evaluate((notice) => {
    globalThis.said = [];
    new MutationObserver(() => said.push(notice.querySelector('[data-said]').textContent)).observe(notice.querySelector('[data-said]'), { childList: true, characterData: true, subtree: true });
  });
  await theirs({ caption: 'Second', description: 'Buns' });
  await expect(row).toContainText('Caption: Second');
  await expect(field('Description')).toHaveValue('Buns');
  await expect(notice).toHaveCount(1);
  await expect(row.getByRole('button', { name: 'Keep mine' })).toBeFocused();
  expect(await page.evaluate(() => said)).toEqual(['Someone else has changed this in the meantime. Caption: Second. Name: their-name.png']);
  await row.getByRole('button', { name: 'Use theirs' }).click();
  await expect(field('Caption')).toHaveValue('Second');
  await expect(field('Name')).toHaveValue('my-name.png');
  await expect(notice.locator('[data-theirs] p')).toHaveText(['Name: their-name.png']);
  await sent();
  expect(await now()).toMatchObject({ caption: 'Second', name: 'their-name.png', description: 'Buns' });
  // Both have written the same by now.
  await type('Name', 'their-name.png');
  await expect(notice).toHaveCount(0);
  await expect(state).toHaveText('Saved');
});

test('someone else can write back what was saved here before', async ({ page, browserName }) => {
  const { now, field, theirs, type, sent, state, notice } = await described(page, browserName);
  await type('Caption', 'A');
  await sent();
  await expect.poll(async () => (await now()).caption).toBe('A');
  await expect(state).toHaveText('Saved');
  await theirs({ caption: 'B' });
  await expect(field('Caption')).toHaveValue('B');
  await type('Caption', 'C');
  await theirs({ caption: 'A' });
  await expect(notice).toContainText('Caption: A');
  await sent();
  await expect(state).toHaveText('Not saved');
  expect((await now()).caption).toBe('A');
  // And back to what it was when it was opened here: then only mine has changed.
  await theirs({ caption: 'B' });
  await expect(notice).toHaveCount(0);
  await expect.poll(async () => (await now()).caption).toBe('C');
});

test('that a picture is only decoration is a choice too', async ({ page, browserName }) => {
  const { now, field, theirs, type, sent, state, notice } = await described(page, browserName);
  const decoration = page.getByRole('checkbox', { name: 'Only decoration' });
  await type('Description', 'Six buns');
  await theirs({ decorative: true });
  await expect(notice).toContainText('Description: Only decoration');
  await expect(decoration).not.toBeChecked();
  await expect(field('Description')).toHaveValue('Six buns');
  await notice.getByRole('button', { name: 'Keep mine' }).click();
  await sent();
  await expect(state).toHaveText('Saved');
  expect(await now()).toMatchObject({ decorative: false, description: 'Six buns' });
  await theirs({ decorative: true });
  await expect(decoration).toBeChecked();
  await expect(notice).toHaveCount(0);
});

test('a picture that someone else throws away leaves what was written about it', async ({ page, browserName, problems }) => {
  const { id, now, field, theirs, type, sent, notice } = await described(page, browserName);
  const gone = page.locator('.notice').filter({ hasText: 'What you had open isn’t there any more' });
  await type('Caption', 'Mine');
  await theirs({ caption: 'Theirs' });
  await expect(notice).toHaveCount(1);
  await send(page, 'POST', `/media/${id}/trash`, {});
  await expect(gone).toContainText('What you wrote is still here, so you can copy it.');
  await expect(notice).toHaveCount(0);
  await expect(field('Caption')).toHaveValue('Mine');
  await sent();
  expect((await now()).caption).toBe('Theirs');
  // It comes back, and so does the choice.
  await send(page, 'POST', `/media/${id}/restore`, {});
  await expect(notice).toContainText('Caption: Theirs');
  await expect(gone).toHaveCount(0);
  await send(page, 'POST', `/media/${id}/trash`, {});
  await expect(gone).toHaveCount(1);
  await page.evaluate((id) => fetch(`/dashboard/media/${id}/delete`, { method: 'POST' }), id);
  await sent();
  await expect(gone).toHaveCount(1);
  await expect(field('Caption')).toHaveValue('Mine');
  forgetLostRequests(problems);
});

test('a file that is too large is made smaller before it replaces a picture', async ({ page, browserName }) => {
  await join(page, browserName, 'editor', 'Rolf Replacer');
  const { id } = await put(page, photo('small.png'));
  await page.goto(`/dashboard/media/${id}`);
  await button(page, 'Replace').click();
  const dialog = page.getByRole('dialog', { name: 'Replace “small.png”' });
  await dialog.getByLabel('Choose a file').setInputFiles(photo('wide.png', { width: 2400, height: 1200 }));
  await button(dialog, 'Replace').click();
  await expect(page.locator('.toast')).toContainText('We made the picture smaller so it fits: 2,000 × 1,000.');
  await expect(page.getByText('2000 × 1000')).toBeVisible();
});

test('a picture gets another file, and the old one comes back', async ({ page, browserName }) => {
  await join(page, browserName, 'editor', 'Rut Replacer');
  const picture = await put(page, photo('boots.png', { width: 900, height: 600 }));
  await write(page, 'Care for leather', picture);
  await page.goto(`/dashboard/media/${picture.id}`);
  await expect(page.getByRole('link', { name: 'Care for leather' })).toBeVisible();
  const src = () => page.locator('.look-view img').getAttribute('src');
  const before = await src();
  await button(page, 'Replace').click();
  const dialog = page.getByRole('dialog', { name: 'Replace “boots.png”' });
  await expect(dialog).toContainText('The page that uses it gets the new one.');
  await expect(button(dialog, 'Replace')).toBeDisabled();
  const field = dialog.getByLabel('Choose a file');
  await field.setInputFiles(drawing('bad.svg', '<script/>'));
  await button(dialog, 'Replace').click();
  await expect(dialog).toContainText('It has a script inside, on line 2');
  await field.setInputFiles(photo('new.png', { width: 700, height: 500 }));
  await expect(dialog.locator('canvas')).toBeVisible();
  await expect(dialog.getByText(/^It has a script/)).toBeHidden();
  await check(page, 'replace', { widths: [PHONE.width] });
  await page.setViewportSize({ width: 1280, height: 800 });
  await button(dialog, 'Replace').click();
  await expect(dialog).toBeHidden();
  await expect(page.locator('.toast')).toContainText('The picture is replaced');
  await expect(page.getByText('700 × 500')).toBeVisible();
  expect(await src()).not.toBe(before);
  await expect(page.getByText('30 days left')).toBeVisible();
  await check(page, 'replaced');
  await button(page, 'Bring back').click();
  await notice(page).toContainText('The earlier version is back.');
  await expect(page.getByText('900 × 600')).toBeVisible();
  expect(await src()).toBe(before);
});

test('one picture goes to the trash, comes back, and is deleted for good', async ({ page, browserName }) => {
  await join(page, browserName, 'editor', 'Gro Gone');
  const picture = await put(page, photo('unwanted.png', { width: 400, height: 700 }));
  await write(page, 'Old page', picture);
  const more = async (item) => {
    await button(page, 'More for unwanted.png').click();
    await page.getByRole('menuitem', { name: item }).click();
  };
  await page.goto(`/dashboard/media/${picture.id}`);
  await more('Move to trash');
  const ask = page.getByRole('alertdialog', { name: 'Move “unwanted.png” to the trash?' });
  await expect(ask).toContainText('This page shows an empty place');
  await expect(ask).toContainText('Old page');
  await button(ask, 'Move to trash').click();
  await notice(page).toContainText('It’s in the trash.');
  await page.goto('/dashboard/media/trash');
  const mine = page.getByRole('listitem').filter({ has: page.getByRole('link', { name: 'unwanted.png' }) }).first();
  await expect(mine).toContainText('30 days left');
  await expect(mine).toContainText('1 page is missing it');
  await check(page, 'trash');
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto(`/dashboard/media/${picture.id}`);
  await expect(page.getByText(/gone for good in 30 days/)).toBeVisible();
  await expect(button(page, 'Replace')).toHaveCount(0);
  await check(page, 'picture-in-trash');
  await page.setViewportSize({ width: 1280, height: 800 });
  await button(page, 'Restore').click();
  await notice(page).toContainText('The picture is back in the library.');
  await more('Move to trash');
  await button(ask, 'Move to trash').click();
  await notice(page).toContainText('It’s in the trash.');
  await page.goto(`/dashboard/media/${picture.id}`);
  await more('Delete for good');
  const last = page.getByRole('alertdialog', { name: 'Delete “unwanted.png” for good?' });
  await expect(button(last, 'Cancel')).toBeFocused();
  await button(last, 'Delete for good').click();
  await notice(page).toContainText('The picture is deleted for good.');
  // The same test in another browser has one with this name too.
  await page.goto(MINE);
  await expect(page.getByText('No pictures', { exact: false }).first()).toBeVisible();
  await expect(page.getByRole('link', { name: 'unwanted.png' })).toHaveCount(0);
});

test('the menu of a picture stays open when the pictures beside it go', async ({ page, browserName }) => {
  await join(page, browserName, 'editor', 'Moa Menu');
  await put(page, photo('left-of-it.png'));
  const picture = await put(page, photo('in-the-middle.png'));
  await put(page, photo('right-of-it.png'));
  // Everyone's pictures are beside it, so the page hears here that there are none, whatever the other tests upload.
  await page.route(`**/dashboard/media/${picture.id}`, async (route) => {
    if (route.request().headers()['x-by-itself'] === undefined) return route.continue();
    const response = await route.fetch();
    const body = (await response.text()).replace(/<a [^>]*rel="(prev|next)".*?<\/a>/g, '');
    return route.fulfill({ response, body });
  });
  await page.goto(`/dashboard/media/${picture.id}`);
  const beside = page.locator('[data-live="actions"] a:is([rel="prev"], [rel="next"])');
  await button(page, 'More for in-the-middle.png').click();
  const item = page.getByRole('menuitem', { name: 'Move to trash' });
  await expect(item).toBeVisible();
  await page.evaluate(() => document.dispatchEvent(new CustomEvent('live', { detail: { name: 'news' }, cancelable: true })));
  await expect(beside).toHaveCount(0);
  await item.click();
  await expect(page.getByRole('alertdialog', { name: 'Move “in-the-middle.png” to the trash?' })).toBeVisible();
  await page.unrouteAll({ behavior: 'wait' });
});

test('a picture from someone else shows up by itself', async ({ page, browser, browserName, baseURL }) => {
  await join(page, browserName, 'editor', 'Lea Listener');
  const name = `from-another-window-${browserName}.png`;
  await page.goto(`/dashboard/media?search=${name}`);
  await expect(page.getByText('No pictures match.').or(page.getByText('No pictures yet'))).toBeVisible();
  const other = await browser.newContext({ storageState: await page.context().storageState(), baseURL });
  const window = await other.newPage();
  await window.goto(MINE);
  await choose(window, [photo(name)]);
  await expect(names(page)).toHaveText([name]);
  await other.close();
});

test('a picture that moves can be stopped, and stands still for those who want less motion', async ({ page, browserName }) => {
  await join(page, browserName, 'author', 'Mia Mover');
  const { id, file } = await put(page, film('snow.gif'));
  const [moving, still] = ['moving', 'first_frame'].map((kind) => file.copies.find((copy) => copy.kind === kind).address);
  await page.goto(MINE);
  await expect(tiles(page)).toContainText('Moving');
  const shown = () => page.locator('.look-view img').evaluate((image) => image.currentSrc && new URL(image.currentSrc).pathname);
  await page.goto(`/dashboard/media/${id}`);
  await expect.poll(shown).toBe(still);
  await button(page, 'Play').click();
  await expect.poll(shown).toBe(moving);
  await button(page, 'Stop the movement').click();
  await expect.poll(shown).toBe(still);
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  await page.reload();
  await expect.poll(shown).toBe(moving);
  await button(page, 'Stop the movement').press('Space');
  await expect.poll(shown).toBe(still);
  await expect(button(page, 'Play')).toBeFocused();
  await check(page, 'picture-moving');
});

test.describe('on a phone', () => {
  test.use({ viewport: PHONE, hasTouch: true });
  test('a photo is taken or chosen from the album', async ({ page, browserName }) => {
    await join(page, browserName, 'author', 'Pia Phone');
    await choosesFiles(page);
    await page.goto(MINE);
    for (const [way, camera] of [['Take a photo', 'environment'], ['Choose from the album', null]]) {
      await button(page.locator('.topbar'), 'Upload').tap();
      const choosing = page.waitForEvent('filechooser');
      await page.getByRole('menuitem', { name: way }).tap();
      const chooser = await choosing;
      expect(await chooser.element().getAttribute('capture')).toBe(camera);
      await chooser.setFiles(photo(`${camera}.png`));
      await expect(names(page).filter({ hasText: `${camera}.png` })).toBeVisible();
    }
    await check(page, 'library-phone', { widths: [PHONE.width] });
  });
});

test('whoever may not upload can still look', async ({ page, browser, browserName, baseURL }) => {
  await join(page, browserName, 'contributor', 'Leo Looker');
  const other = await browser.newContext({ baseURL });
  const author = await other.newPage();
  await join(author, browserName, 'author', 'Aud Author');
  const name = `look-${browserName}.png`;
  const { id } = await put(author, photo(name));
  await page.goto(`/dashboard/media?search=${name}`);
  await expect(names(page)).toHaveText([name]);
  await expect(page.locator('input[type="file"], [data-row]')).toHaveCount(0);
  await page.goto(`/dashboard/media/${id}`);
  await expect(page.getByRole('textbox', { name: 'Description' })).not.toBeEditable();
  await expect(page.locator('.topbar').getByRole('button', { name: /Replace|More for/ })).toHaveCount(0);
  await check(page, 'picture-reading');
  await other.close();
});

test('the library speaks Norwegian', async ({ page, browserName }) => {
  await join(page, browserName, 'author', 'Nora Norsk');
  await page.goto('/dashboard/profile');
  await page.getByText('Norsk bokmål', { exact: true }).click();
  await page.locator('section', { has: page.locator('#look') }).getByRole('button').click();
  await heading(page, 'Profilen din');
  const picture = await put(page, photo('ovn.png'));
  await page.goto(MINE);
  await choose(page, [drawing('logo.svg', '<script/>')]);
  await expect(row(page, 'logo.svg')).toContainText('på linje 2');
  await check(page, 'library-nb');
  await page.goto(`/dashboard/media/${picture.id}`);
  await expect(page.getByRole('textbox', { name: 'Beskrivelse' })).toBeVisible();
  await check(page, 'picture-nb');
  await send(page, 'POST', `/media/${picture.id}/trash`, {});
  // The page of the picture hears of it, and has nothing to save any more when it's left.
  await expect(page.locator('[data-save]')).toHaveCount(0);
  await page.evaluate(() => {
    Object.defineProperty(document, 'hidden', { value: true });
    document.dispatchEvent(new Event('visibilitychange', { bubbles: true }));
  });
  await page.goto('/dashboard/media/trash');
  await expect(page.locator('.trash')).toContainText('30 dager igjen');
  await check(page, 'trash-nb');
});

test('everything works without scripts', async ({ page, browser, browserName, baseURL }) => {
  await join(page, browserName, 'editor', 'Nils Noscript');
  const plain = await browser.newContext({ javaScriptEnabled: false, storageState: await page.context().storageState(), baseURL });
  const quiet = await plain.newPage();
  await quiet.goto(MINE);
  await quiet.getByLabel('Pictures to upload').setInputFiles([photo('plain.png'), drawing('bad.svg', '<script/>'), film('snow.gif')]);
  await button(quiet.locator('main'), 'Upload').click();
  await notice(quiet).toContainText('2 pictures are uploaded. bad.svg: It has a script inside, on line 2.');
  await quiet.goto(MINE);
  await expect(names(quiet)).toHaveText(['snow.gif', 'plain.png']);
  if (process.env.SHOTS) await quiet.screenshot({ path: `${process.env.SHOTS}/no-scripts.png`, fullPage: true });
  // A window of its own on a phone, with the same search. Changing the size of one can hang.
  const pocket = await browser.newContext({ javaScriptEnabled: false, storageState: await plain.storageState(), baseURL, viewport: PHONE });
  const small = await pocket.newPage();
  await small.goto(MINE);
  for (const window of [small, quiet]) {
    await window.getByRole('searchbox').fill('plain');
    await window.getByRole('button', { name: 'Show' }).click();
    await expect(names(window)).toHaveText(['plain.png']);
  }
  if (process.env.SHOTS) await small.screenshot({ path: `${process.env.SHOTS}/no-scripts-phone.png`, fullPage: true });
  await pocket.close();
  await quiet.getByRole('link', { name: 'plain.png' }).click();
  await quiet.getByRole('textbox', { name: 'Description' }).fill('Written without scripts');
  await quiet.getByRole('button', { name: 'Save' }).click();
  await notice(quiet).toContainText('Saved');
  await expect(quiet.getByRole('textbox', { name: 'Description' })).toHaveValue('Written without scripts');
  if (process.env.SHOTS) await quiet.screenshot({ path: `${process.env.SHOTS}/no-scripts-picture.png`, fullPage: true });
  await button(quiet, 'Replace').click();
  await quiet.locator('#replace input[type="file"]').setInputFiles(photo('other.png', { width: 333, height: 222 }));
  await button(quiet.locator('#replace'), 'Replace').click();
  await notice(quiet).toContainText('The picture is replaced.');
  await expect(quiet.getByText('333 × 222')).toBeVisible();
  await button(quiet, 'Bring back').click();
  await notice(quiet).toContainText('The earlier version is back.');
  await quiet.goto(MINE);
  await quiet.getByRole('checkbox', { name: 'Select snow.gif' }).check();
  await quiet.getByRole('button', { name: 'Move to trash' }).click();
  await notice(quiet).toContainText('1 is moved to the trash.');
  await quiet.goto('/dashboard/media/trash');
  await quiet.getByRole('button', { name: 'Restore snow.gif' }).first().click();
  await notice(quiet).toContainText('The picture is back in the library.');
  await plain.close();
});
