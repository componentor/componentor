// Times how long browsers take to show drawings that our scale accepted, and finds those that are light to it and slow to
// them (record 0009, "As built"). The drawings are random ones out of everything that a drawing can have, each as large as
// the scale allows: see `crates/pictures/examples/random_drawings.rs`.
//
// A short round of it is one of the ordinary tests (`drawings.spec.js`). For a long one, from this folder:
//
//   npm run slow-drawings -- <first seed> <how many> [browsers]
//
// It keeps the slow ones in a new folder and says where, each with its seed.
import { execFileSync } from 'node:child_process';
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

/** Longer than this is slow. People wait a moment for a page, and a browser asks whether to stop it after about ten seconds.
 * The computer that runs the tests has other work too, so a slow one is tried again before anybody hears of it. */
export const SLOW = 10_000;
const TRIES = 3;
/** As wide as the largest copy of a picture that we make. With double density this is 27 million pixels. */
const WIDTH = 2_600;
/** Laid over each drawing, so that the photo of it is black. A photo is the only way to know that a browser is done, and it's
 * packed as a PNG. Packing many colors can take 10 seconds for a drawing that is on the screen after half a second, and
 * nobody who visits a page waits for that. One veil lets 1 part in 255 through, which can still be seen as noise. Two let
 * nothing through, but no browser knows that, so none leaves out what is under them. */
const VEIL = '<div style="position:absolute;inset:0;background:#000000fe"></div>'.repeat(2);
/** A black photo is about 100 kB. One that is larger has something of the drawing in it, and its time says nothing. */
const BLACK = 500_000;

/** With nothing in it. What this takes is what the computer needs for anything at all just then. */
const EMPTY = '<svg xmlns="http://www.w3.org/2000/svg" width="900" height="900" viewBox="0 0 900 900"/>';

/** The same headers as our server's, because they are part of what a browser does. */
const HEADERS = {
  'content-type': 'image/svg+xml; charset=utf-8',
  'content-security-policy': "default-src 'none'; style-src 'unsafe-inline'; img-src data:; sandbox",
};

/** Make random drawings in a new folder, and give those that were accepted: `[{ seed, share, file }]`. */
export function made(first, count) {
  const folder = mkdtempSync(join(tmpdir(), 'componentor-drawings-'));
  const command = ['run', '--quiet', '--release', '-p', 'componentor-pictures', '--example', 'random_drawings', '--', folder, first, count];
  const said = execFileSync('cargo', command.map(String), { cwd: fileURLToPath(new URL('../../../..', import.meta.url)), encoding: 'utf8', maxBuffer: 1 << 26 });
  return said.trim().split('\n').filter(Boolean).map((line) => {
    const [seed, share] = line.split(' ').map(Number);
    return { seed, share, file: join(folder, `${seed}.svg`) };
  });
}

/** Show each drawing as a picture on a page, {@link WIDTH} pixels wide on a screen with double density, and give
 * `[{ ...drawing, time }]`, in milliseconds. `launch` starts the browser. One that hangs is ended, and the next drawing gets
 * a new one. `heard(drawing)` hears each result. The first `least` drawings are all shown, however long it takes, and the
 * others `until` that moment. A slow one has the time `Infinity`, and `empty` is how long an empty drawing took right after
 * it, so that nobody has to guess whether it was the drawing or the computer.
 *
 * The time is until the drawing is on the screen, and a little more: most browsers draw it once again for the photo. */
export async function timed(launch, drawings, { slow = SLOW, tries = TRIES, least = 0, until = Infinity, heard = () => {} } = {}) {
  const server = createServer(({ url }, response) => {
    const at = url.match(/^\/(\d+|empty)\.svg/)?.[1];
    if (!at) return response.writeHead(200, { 'content-type': 'text/html' }).end(url === '/' ? '' : `<body style="margin:0"><img src="${url}.svg" width="${WIDTH}">${VEIL}`);
    return response.writeHead(200, HEADERS).end(at === 'empty' ? EMPTY : readFileSync(drawings[at].file));
  });
  await new Promise((ready) => { server.listen(0, '127.0.0.1', ready); });
  const origin = `http://127.0.0.1:${server.address().port}`;
  let browser;
  let page;
  const end = async () => {
    // One that hangs doesn't answer to this either.
    if (browser) await Promise.race([browser.close().catch(() => {}), new Promise((stop) => { setTimeout(stop, 2_000); })]);
    browser = null;
  };
  const show = async (at) => {
    if (!browser) {
      // On a busy computer it doesn't always come up, which says nothing about the drawing.
      browser = await launch().catch(launch).catch(launch);
      page = await browser.newPage({ viewport: { width: WIDTH, height: WIDTH }, deviceScaleFactor: 2 });
      await page.goto(`${origin}/`);
      await page.screenshot();
    }
    const since = performance.now();
    let late;
    // The page answers before the drawing is there: Playwright fails when a browser is ended while it still waits for an answer.
    const photo = await Promise.race([
      page.goto(`${origin}/${at}`, { timeout: 0, waitUntil: 'commit' }).then(() => page.waitForLoadState('load', { timeout: 0 })).then(() => page.screenshot({ timeout: 0 })).catch(() => null),
      new Promise((stop) => { late = setTimeout(stop, slow, null); }),
    ]);
    const time = performance.now() - since;
    clearTimeout(late);
    if (!photo) await end();
    else if (photo.length > BLACK) throw new Error(`The photo of drawing ${drawings[at]?.seed ?? at} isn't black, so packing it was timed too`);
    return photo ? time : Infinity;
  };
  const results = [];
  try {
    for (const at of drawings.keys()) {
      if (at >= least && performance.now() > until) break;
      let time = Infinity;
      for (let tried = 0; tried < tries && time === Infinity; tried += 1) time = await show(at);
      results.push({ ...drawings[at], time, ...(time === Infinity && { empty: await show('empty') }) });
      heard(results.at(-1));
    }
  } finally {
    await end();
    server.close();
  }
  return results;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const playwright = await import('@playwright/test');
  const [first = 1, count = 1_000, names = 'chromium,firefox,webkit'] = process.argv.slice(2);
  const drawings = made(first, count);
  const kept = mkdtempSync(join(tmpdir(), 'componentor-slow-'));
  console.log(`${drawings.length} of ${count} random drawings were accepted. Slow ones are kept in ${kept}`);
  const all = await Promise.all(names.split(',').map(async (name) => {
    const results = await timed(() => playwright[name].launch(), drawings, {
      heard: ({ seed, share, file, time, empty }) => {
        if (time !== Infinity) return;
        mkdirSync(kept, { recursive: true });
        copyFileSync(file, join(kept, `${seed}.svg`));
        console.log(`${name}: ${seed} takes longer than ${SLOW / 1_000} s, and is ${share} of what one may be. An empty one took ${Math.round(empty)} ms right after it`);
      },
    });
    const times = results.map(({ time }) => time).sort((a, b) => a - b);
    const at = (part) => `${Math.round(times[Math.floor((times.length - 1) * part)])} ms`;
    console.log(`${name}: ${results.length} drawings, half within ${at(0.5)}, 99 of 100 within ${at(0.99)}, the slowest ${at(1)}`);
    for (const { seed, share, time } of results.toSorted((a, b) => b.time - a.time).slice(0, 10)) console.log(`  ${seed}: ${Math.round(time)} ms, ${share} of what one may be`);
    return times.at(-1) === Infinity;
  }));
  process.exit(all.some(Boolean) ? 1 : 0);
}
