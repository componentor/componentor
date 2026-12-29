// The renderer in a browser (record 0005, Decision 15): it gives the same as on the server, byte for byte. It also says
// how fast it is on pages of 50, 500 and 2,000 elements, but a busy computer fails nothing.
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { brotliCompressSync, gzipSync } from 'node:zlib';
import { expect, test } from '@playwright/test';
import { ARABIC, bakery, ENGLISH } from './bakery.js';
import { WORKSPACE } from './setup.js';

const TARGET = process.env.CARGO_TARGET_DIR ?? `${WORKSPACE}target`;
const wasm = readFileSync(process.env.BUILDER_WASM ?? `${TARGET}/wasm32-unknown-unknown/release/componentor_platform_browser.wasm`);
const PICTURES = Object.fromEntries(['table', 'rye', 'wheatLoaf', 'buns'].map((name, index) => [name, `0193e2b4-0000-7000-8000-00000000000${index}`]));

/** An id for each element, because the two must have the same ones. */
const named = (count = 0) => {
  const name = (element) => {
    const id = `e${String(count += 1).padStart(9, '0')}`;
    const slots = element.slots && { slots: { default: element.slots.default.map(name) } };
    return { ...element, id, version: 1, props: element.props ?? {}, ...slots };
  };
  return name;
};

/** Pages of the bakery, one after another, until there are as many elements as asked for. */
function pageOf(many) {
  const name = named();
  let left = many;
  const taken = (element) => {
    if (!left) return [];
    left -= 1;
    return [{ ...element, ...(element.slots && { slots: { default: element.slots.default.flatMap(taken) } }) }];
  };
  const root = [];
  while (left) root.push(...bakery(PICTURES).flatMap(taken).map(name));
  return { format: 1, root };
}

const count = (elements) => elements.reduce((all, { slots }) => all + 1 + count(slots?.default ?? []), 0);
const find = (elements, type) => elements.flatMap((one) => [...(one.type === type ? [one] : []), ...find(one.slots?.default ?? [], type)]);

test.beforeEach(async ({ page }) => {
  await page.route('http://trial.test/**', (route) => (route.request().url().endsWith('.wasm')
    ? route.fulfill({ contentType: 'application/wasm', body: wasm })
    : route.fulfill({ contentType: 'text/html', body: '<!doctype html><title>Page</title><style></style><main></main>' })));
  await page.goto('http://trial.test/');
  await page.evaluate(async () => {
    const begun = performance.now();
    let memory;
    const random = (at, length) => { crypto.getRandomValues(new Uint8Array(memory.buffer, at, length)); };
    const { instance } = await WebAssembly.instantiateStreaming(fetch('/builder.wasm'), { browser: { random } });
    const { room, act, answer, length } = instance.exports;
    memory = instance.exports.memory;
    window.begun = performance.now() - begun;
    window.ask = (question) => {
      const bytes = new TextEncoder().encode(JSON.stringify(question));
      // Any call can make the memory larger, and then its buffer is another one.
      const at = room(bytes.length);
      new Uint8Array(memory.buffer, at, bytes.length).set(bytes);
      act();
      const [from, many] = [answer(), length()];
      return new TextDecoder().decode(new Uint8Array(memory.buffer, from, many));
    };
  });
});

test('a browser and the server make the same page of the same elements', async ({ page }) => {
  const [first] = [named()];
  const pages = [bakery(PICTURES, ENGLISH), bakery(PICTURES, ARABIC)].map((root) => ({ format: 1, root: root.map(first) }));
  const [english] = pages;
  const [heading] = find(english.root, 'core/heading');
  const [section] = english.root;
  const questions = [
    ...pages.flatMap((one, index) => [{ do: 'open', page: one, language: ['en', 'nb'][index] }, { do: 'show', all: true }]),
    { do: 'open', page: english, language: 'nb' },
    { do: 'edit', edits: [
      { do: 'replace_text', block: heading.id, text: 'Rye & “wheat” <b> 👩‍🍳' },
      { do: 'duplicate', block: section.id, as: 'aaaaaaaaaa' },
      { do: 'set_style', block: section.id, style: { base: { background: '#fff0e0', paddingBlock: '3.25rem' }, phone: { hidden: true } } },
      { do: 'move', block: english.root[2].id, at: { end_of: null } },
    ] },
    { do: 'show', all: true }, { do: 'edit', edits: [{ do: 'remove', block: 'zzzzzzzzzz' }] }, { do: 'dance' }, { do: 'show', all: true },
  ];
  const input = questions.map((one) => JSON.stringify(one)).join('\n');
  const here = execFileSync(`${TARGET}/release/examples/answers`, { input, encoding: 'utf8', maxBuffer: 2 ** 26 }).trimEnd().split('\n');
  const there = await page.evaluate((questions) => questions.map((question) => window.ask(question)), questions);
  expect(there).toEqual(here);
  expect(JSON.parse(there[1]).html).toContain(ENGLISH.title);
  expect(there.map((answer) => 'error' in JSON.parse(answer))).toEqual(questions.map((_, index) => index === 7 || index === 8));
  // An id that nobody gave comes from the browser.
  const { inserted } = await page.evaluate((block) => JSON.parse(window.ask({ do: 'edit', edits: [{ do: 'duplicate', block }] })), heading.id);
  expect(inserted[0]).toMatch(/^[a-z][a-z0-9]{9}$/);
});

test('how fast it is', async ({ page, browserName }) => {
  const results = {};
  for (const many of [50, 500, 2000]) {
    const made = pageOf(many);
    expect(count(made.root)).toBe(many);
    const [{ id }] = find(made.root, 'core/heading');
    results[many] = await page.evaluate(({ made, id }) => {
      const main = document.querySelector('main');
      const style = document.querySelector('style');
      const time = (act) => {
        const all = [...Array(30)].map((_, index) => {
          const begun = performance.now();
          act(index);
          return performance.now() - begun;
        }).sort((a, b) => a - b);
        return [all[15], all[28]].map((time) => Number(time.toFixed(1)));
      };
      const write = (index) => window.ask({ do: 'edit', edits: [{ do: 'replace_text', block: id, text: `Bread ${index}` }] });
      const open = time(() => window.ask({ do: 'open', page: made }));
      const edit = time(write);
      const show = time(() => window.ask({ do: 'show', all: true }));
      const seen = time((index) => {
        write(index);
        const { html, css } = JSON.parse(window.ask({ do: 'show', all: true }));
        main.innerHTML = html;
        style.textContent = css;
        return main.offsetHeight;
      });
      const { html, css } = JSON.parse(window.ask({ do: 'show', all: true }));
      return { open, edit, show, seen, html: html.length, css: css.length };
    }, { made, id });
  }
  const size = { wasm: wasm.length, gzip: gzipSync(wasm).length, brotli: brotliCompressSync(wasm).length };
  console.log(browserName, JSON.stringify({ ...size, start: Math.round(await page.evaluate(() => window.begun)), ...results }));
});
