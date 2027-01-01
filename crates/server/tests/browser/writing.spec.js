// Writing: the text, saving it, and what happens when something is in the way.
import { randomInt } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { photo, put } from './pictures.js';
import { check, expect, forgetLostRequests, heading, join, notice, PHONE, press, test, wroteEnough } from './support.js';
import { finished, fromStoredPage, samePage, tidy, toStoredPage } from '../../resources/dashboard/editor/page.js';
import { carryCursor, carryPart, fromStored, isAddress, together, toStored } from '../../resources/dashboard/editor/text.js';
import { apply, merge, plan, without } from '../../resources/dashboard/editor/changes.js';
import { joined } from '../../resources/dashboard/editor/joined.js';
import { LINES } from '../../resources/dashboard/editor/saver.js';
import { connect } from './tool.js';
import { blank, dice, step } from './writing.js';

const MOD = process.platform === 'darwin' ? 'Meta' : 'Control';

/** Ask the API as the person who is signed in on this page. */
const api = (page, method, path, body) => page.evaluate(async ([method, path, body]) => {
  const headers = body ? { 'content-type': 'application/json' } : {};
  const answer = await fetch(`/api/v1${path}`, { method, headers, body: body && JSON.stringify(body) });
  return answer.json();
}, [method, path, body]);

const paragraph = (text, more) => ({ type: 'core/paragraph', props: { text }, ...more });

/** An entry, and the page to write it on. */
async function open(page, { type = 'post', title = 'Bread', root = [] } = {}) {
  const entry = await api(page, 'POST', `/content/${type}`, { title, content: { root } });
  await page.goto(`/dashboard/entries/${entry.id}`);
  await ready(page);
  return entry;
}

const ready = (page) => expect(page.locator('c-editor[data-ready]')).toBeAttached();
const text = (page) => page.getByRole('textbox', { name: 'Content' });
const saved = (page) => expect(page.locator('[data-save]')).toHaveText('Saved');
const stored = async (page, { id }) => (await api(page, 'GET', `/entries/${id}`));
/** What is stored, as short lines: the type, the text, and what is inside. */
const outline = (elements) => elements.map(({ type, props, slots }) => {
  const own = [type.replace('core/', ''), props.level ?? (props.ordered ? 'ordered' : null), props.text].filter((part) => part != null).join(' ');
  return slots ? [own, outline(slots.default)] : own;
});
const ids = (elements) => elements.flatMap(({ id, slots }) => [id, ...ids(slots?.default ?? [])]);

/** Put the cursor in the line with these words. The keys for it differ between systems. */
const caret = async (page, words, offset = words.length) => {
  await text(page).getByText(words, { exact: true }).click();
  await text(page).getByText(words, { exact: true }).evaluate((line, offset) => {
    const node = document.createTreeWalker(line, NodeFilter.SHOW_TEXT).nextNode();
    getSelection().setBaseAndExtent(node, offset, node, offset);
  }, offset);
};

/** Let what others do wait on its way to this page, until the answer is called. So both write at the same moment. */
async function apart(page, { id }) {
  let done;
  const until = new Promise((resolve) => { done = resolve; });
  const isIt = (url) => url.pathname === `/api/v1/entries/${id}`;
  await page.route(isIt, async (route) => {
    await until;
    await route.continue();
  });
  return done;
}

test('a post is written, saved all the time, published and read', async ({ page, browserName }) => {
  await join(page, browserName, 'author', 'Kari Writer');
  await page.goto('/dashboard/content/post');
  await press(page, 'New post');
  await ready(page);
  await expect(page.getByRole('textbox', { name: 'Title' })).toBeFocused();
  await page.keyboard.type('Our bread');
  await page.keyboard.press('Enter');
  await page.keyboard.type('We bake every ');
  await page.keyboard.press(`${MOD}+b`);
  await page.keyboard.type('morning');
  await page.keyboard.press(`${MOD}+b`);
  await page.keyboard.type('.');
  await page.keyboard.press('Enter');
  await page.getByLabel('Text style').selectOption('Heading');
  await page.keyboard.type('Opening hours');
  await page.keyboard.press('Enter');
  await page.getByRole('button', { name: 'List', exact: true }).click();
  await page.keyboard.type('Monday');
  await page.keyboard.press('Enter');
  await page.keyboard.type('Friday');
  await page.keyboard.press('Shift+Enter');
  await page.keyboard.type('until noon');
  await page.keyboard.press('Enter');
  await page.keyboard.press('Enter');
  await page.keyboard.type('Welcome!');
  await saved(page);

  const id = page.url().split('/').at(-1);
  const entry = await stored(page, { id });
  expect(entry.title).toBe('Our bread');
  expect(outline(entry.content.root)).toEqual([
    'paragraph We bake every morning.', 'heading 2 Opening hours', ['list', ['list-item Monday', 'list-item Friday\nuntil noon']], 'paragraph Welcome!',
  ]);
  expect(entry.content.root[0].props.marks).toEqual([{ type: 'bold', from: 14, to: 21 }]);

  await press(page, 'Publish');
  await notice(page).toContainText('It’s published.');
  await ready(page);
  await expect(page.getByRole('button', { name: 'Publish changes' })).toBeDisabled();
  await expect(text(page).locator('strong')).toHaveText('morning');
  await caret(page, 'Welcome!');
  await page.keyboard.type(' Come in.');
  await expect(page.getByRole('button', { name: 'Publish changes' })).toBeEnabled();
  await page.goto('/post/our-bread');
  await heading(page, 'Our bread');
  await expect(page.getByText('Welcome!')).toHaveText('Welcome!');
});

test('a link in a text leads to a page that is found by its title', async ({ page, browserName }) => {
  await join(page, browserName, 'editor', 'Tove Title');
  const word = `Zebra${crypto.randomUUID().slice(0, 8)}`;
  const there = await api(page, 'POST', '/content/post', { title: `${word} rolls` });
  await api(page, 'POST', `/entries/${there.id}/publish`, { version: there.version });
  const entry = await open(page, { root: [paragraph('We bake every morning.')] });
  await caret(page, 'We bake every morning.');
  await page.keyboard.press(`${MOD}+a`);
  await page.keyboard.press(`${MOD}+k`);
  const dialog = page.getByRole('dialog', { name: 'Link' });
  await dialog.getByRole('combobox').fill(word);
  await expect(dialog.getByRole('option')).toHaveCount(1);
  await check(page, 'post-link', { widths: [1440, PHONE.width] });
  await dialog.getByRole('combobox').fill(word);
  await dialog.getByRole('combobox').press('Enter');
  await expect(dialog.getByRole('combobox')).toHaveValue(`/post/${word.toLowerCase()}-rolls`);
  await dialog.getByRole('button', { name: 'Done' }).click();
  await saved(page);
  await expect.poll(async () => (await stored(page, entry)).content.root[0].props.marks).toEqual([{ type: 'link', href: `/post/${word.toLowerCase()}-rolls`, from: 0, to: 22 }]);
});

test('without a title it isn’t published, and the cursor is where the title goes', async ({ page, browserName }) => {
  await join(page, browserName, 'editor', 'Tove Title');
  await open(page, { title: '', root: [paragraph('We bake every morning.')] });
  await press(page, 'Publish');
  await notice(page).toContainText('It needs a title or a heading with letters or numbers before it can be published.');
  await ready(page);
  await expect(page.getByRole('textbox', { name: 'Title' })).toBeFocused();
  await page.keyboard.type(`Bread ${crypto.randomUUID().slice(0, 8)}`);
  await press(page, 'Publish');
  await notice(page).toContainText('It’s published.');
});

test('a click counts, also when the page is shown again before the browser has said so', async ({ page, browserName }) => {
  await join(page, browserName, 'editor', 'Kari Writer');
  const entry = await open(page, { root: ['one', 'two', 'three'].map((words) => paragraph(words)) });
  await caret(page, 'one');
  await page.keyboard.press(`${MOD}+a`);
  // The event for a new selection comes later, and what the site answers can come in between.
  await page.evaluate(() => {
    const { surface } = document.querySelector('c-editor');
    const words = [...surface.root.querySelectorAll('[data-block]')].at(-1).firstChild;
    getSelection().collapse(words, words.data.length);
    surface.show(surface.page);
  });
  await page.keyboard.type('!');
  await saved(page);
  expect(outline((await stored(page, entry)).content.root)).toEqual(['paragraph one', 'paragraph two', 'paragraph three!']);
});

test('an element keeps its ID when text is split, joined, moved and given another style', async ({ page, browserName }) => {
  await join(page, browserName, 'editor', 'Kari Writer');
  const entry = await open(page, { root: ['one two', 'three', 'four'].map((words) => paragraph(words)) });
  const [one, three, four] = ids(entry.content.root);
  await caret(page, 'one two', 3);
  await page.keyboard.press('Enter');
  await saved(page);
  let root = (await stored(page, entry)).content.root;
  expect(outline(root)).toEqual(['paragraph one', 'paragraph  two', 'paragraph three', 'paragraph four']);
  const [, two] = ids(root);
  expect(ids(root)).toEqual([one, two, three, four]);

  await page.keyboard.press('Backspace');
  await saved(page);
  root = (await stored(page, entry)).content.root;
  expect(outline(root)[0]).toBe('paragraph one two');
  expect(ids(root)).toEqual([one, three, four]);

  await page.keyboard.press('Alt+Shift+ArrowDown');
  await page.getByLabel('Text style').selectOption('Small heading');
  await saved(page);
  root = (await stored(page, entry)).content.root;
  expect(outline(root)).toEqual(['paragraph three', 'heading 3 one two', 'paragraph four']);
  expect(ids(root)).toEqual([three, one, four]);

  // In one list, one level in, and out again.
  await page.keyboard.press(`${MOD}+a`);
  await press(page, 'Numbered list');
  await text(page).getByText('four').click();
  await page.keyboard.press(`${MOD}+]`);
  await saved(page);
  root = (await stored(page, entry)).content.root;
  expect(outline(root)).toEqual([['list ordered', ['list-item three', ['list-item one two', [['list ordered', ['list-item four']]]]]]]);
  expect(ids(root)).toEqual(expect.arrayContaining([three, one, four]));

  // Every step back, and forward again.
  const undo = page.getByRole('button', { name: 'Undo', exact: true });
  while (await undo.isEnabled()) await undo.click();
  await saved(page);
  root = (await stored(page, entry)).content.root;
  expect([outline(root), ids(root)]).toEqual([['paragraph one two', 'paragraph three', 'paragraph four'], [one, three, four]]);
  const redo = page.getByRole('button', { name: 'Redo', exact: true });
  while (await redo.isEnabled()) await redo.click();
  await saved(page);
  expect(outline((await stored(page, entry)).content.root)[0][0]).toBe('list ordered');
});

test('the browser’s own undo keys take back what was typed, a word at a time', async ({ page, browserName }) => {
  await join(page, browserName, 'editor', 'Kari Writer');
  const entry = await open(page, { root: [paragraph('Start')] });
  await caret(page, 'Start');
  await page.keyboard.type(' with rye bread');
  await page.keyboard.press(`${MOD}+z`);
  await expect(text(page)).toHaveText('Start with rye ');
  await page.keyboard.press(`${MOD}+z`);
  await page.keyboard.press(`${MOD}+z`);
  await page.keyboard.press(`${MOD}+z`);
  await expect(text(page)).toHaveText('Start');
  await page.keyboard.press(`${MOD}+Shift+z`);
  await page.keyboard.press(`${MOD}+Shift+z`);
  await expect(text(page)).toHaveText('Start with ');
  await saved(page);
  expect(ids((await stored(page, entry)).content.root)).toEqual(ids(entry.content.root));
});

/** Paste as another program would have put it on the clipboard. */
const paste = (page, data) => page.evaluate((data) => {
  const clipboardData = new DataTransfer();
  for (const [type, value] of Object.entries(data)) clipboardData.setData(type, value);
  const event = new ClipboardEvent('paste', { clipboardData, bubbles: true, cancelable: true });
  // Firefox makes an empty one.
  if (!event.clipboardData?.types.length) Object.defineProperty(event, 'clipboardData', { value: clipboardData });
  document.activeElement.dispatchEvent(event);
}, data);

const WORD = `<html xmlns:o="urn:x"><head><style>p { color: red }</style><!--[if gte mso 9]><xml><o:p></o:p></xml><![endif]--></head><body>
<!--StartFragment--><h1>Our <span style='mso-fareast-font-family:"Times New Roman"'>recipe</span></h1>
<p class=MsoNormal>Mix <b>rye</b>&nbsp;and
<i style='mso-bidi-font-style:normal'>water</i>.<o:p></o:p></p>
<p class=MsoListParagraphCxSpFirst style='text-indent:-18.0pt;mso-list:l0 level1 lfo1'><![if !supportLists]><span><span style='mso-list:Ignore'>1.<span>&nbsp;&nbsp; </span></span></span><![endif]>Knead</p>
<p class=MsoListParagraphCxSpLast style='text-indent:-18.0pt;mso-list:l0 level2 lfo1'><![if !supportLists]><span><span style='mso-list:Ignore'>a.<span>&nbsp;&nbsp; </span></span></span><![endif]>Slowly</p>
<table><tr><td><p>Rye</p></td><td><p>500 g</p></td></tr></table><!--EndFragment--></body></html>`;
const DOCS = `<meta charset='utf-8'><b style="font-weight:normal;" id="docs-internal-guid-1"><h2 dir="ltr"><span style="font-weight:400">Hours</span></h2>
<p dir="ltr"><span style="font-weight:700">Open</span><span style="font-weight:400"> from </span><span style="font-style:italic;font-weight:400">nine</span></p>
<ul><li dir="ltr" aria-level="1"><p dir="ltr"><span>Monday</span></p></li><ul><li aria-level="2"><p><span>Early</span></p></li></ul><li aria-level="1"><p><span>Friday</span></p></li></ul><br /></b>`;

test('what is pasted from other programs keeps its shape, and nothing else', async ({ page, browserName, problems }) => {
  await join(page, browserName, 'editor', 'Kari Writer');
  const entry = await open(page);
  const pasted = async (data) => {
    await text(page).focus();
    await page.keyboard.press(`${MOD}+a`);
    await page.keyboard.press('Backspace');
    await page.keyboard.press('Backspace');
    await paste(page, data);
    await saved(page);
    return (await stored(page, entry)).content.root;
  };
  let root = await pasted({ 'text/html': WORD, 'text/plain': 'x' });
  expect(outline(root).slice(0, 3)).toEqual([
    'heading 2 Our recipe', 'paragraph Mix rye and water.', ['list ordered', [['list-item Knead', [['list ordered', ['list-item Slowly']]]]]],
  ]);
  expect(root[1].props.marks).toEqual([{ type: 'bold', from: 4, to: 7 }, { type: 'italic', from: 12, to: 17 }]);
  expect(JSON.stringify(root)).toContain('500 g');

  root = await pasted({ 'text/html': DOCS });
  expect(outline(root)).toEqual([
    'heading 2 Hours', 'paragraph Open from nine', ['list', [['list-item Monday', [['list', ['list-item Early']]]], 'list-item Friday']],
  ]);
  expect(root[1].props.marks).toEqual([{ type: 'bold', from: 0, to: 4 }, { type: 'italic', from: 10, to: 14 }]);

  root = await pasted({ 'text/plain': 'First line\nsecond line\n\n\n<b>New</b> paragraph\u0007\r\n' });
  expect(outline(root)).toEqual(['paragraph First line\nsecond line', 'paragraph <b>New</b> paragraph']);

  // Into the middle of a line, and an address on a word.
  root = await pasted({ 'text/plain': 'Read more here' });
  await page.keyboard.press(`${MOD}+a`);
  await paste(page, { 'text/plain': 'https://example.com/a' });
  await saved(page);
  root = (await stored(page, entry)).content.root;
  expect(root[0].props).toEqual({ text: 'Read more here', marks: [{ type: 'link', from: 0, to: 14, href: 'https://example.com/a' }] });
  // WebKit says that the page's policy kept it from using the styles in what was pasted. That is the point.
  problems.splice(0, Infinity, ...problems.filter((problem) => !problem.startsWith('Refused to apply a stylesheet')));
});

test('an attack in pasted text or in a link is only text', async ({ page, browserName }) => {
  await join(page, browserName, 'editor', 'Kari Writer');
  await page.exposeFunction('hacked', () => { throw new Error('a script ran'); });
  const entry = await open(page);
  await text(page).focus();
  await paste(page, {
    'text/html': `<p onclick="hacked()">Safe <img src=x onerror="hacked()"><script>hacked()</script><a href="javascript:hacked()">one</a>
      <a href=" java\nscript:hacked()">two</a> <a href="data:text/html,<script>hacked()</script>">three</a>
      <a href="//evil.example">four</a> <a href="https://bank.example@evil.example">five</a> <a href="https://good.example/?a=1&amp;b=2">six</a></p>
      <svg><a xlink:href="javascript:hacked()"><text>seven</text></a></svg><iframe srcdoc="<script>parent.hacked()</script>"></iframe>
      <form action="https://evil.example"><input name=q value=eight></form><math><mtext><table><mglyph><style><img src=x onerror=hacked()>`,
  });
  await saved(page);
  const { root } = (await stored(page, entry)).content;
  expect(outline(root)).toEqual(['paragraph Safe one two three four five six']);
  expect(root[0].props.marks).toEqual([{ type: 'link', from: 29, to: 32, href: 'https://good.example/?a=1&b=2' }]);

  // The same rules when someone writes the address.
  await page.keyboard.type(' ');
  await page.keyboard.press(`${MOD}+k`);
  const dialog = page.getByRole('dialog', { name: 'Link' });
  for (const wrong of ['javascript:hacked()', 'JaVaScRiPt:alert(1)', '//evil.example', 'a b', '']) {
    await dialog.getByLabel('Address').fill(wrong);
    await dialog.getByRole('button', { name: 'Done' }).click();
    await expect(dialog.getByText('Write a web address')).toBeVisible();
  }
  await dialog.getByLabel('Address').fill('example.com/bread');
  await dialog.getByLabel('Text').fill('Rye');
  await dialog.getByLabel('Text').press('Enter');
  await expect(text(page).getByRole('link', { name: 'Rye' })).toHaveAttribute('href', 'https://example.com/bread');
  await saved(page);
});

// The list of pages comes and goes under the field, and would move the button below it from under the mouse.
for (const isThere of [true, false]) {
  test(`the button of the window for a link is pressed while the list of pages is ${isThere ? 'there' : 'on its way'}`, async ({ page, browserName }) => {
    await join(page, browserName, 'editor', 'Kari Writer');
    await api(page, 'POST', '/content/post', { title: 'Something to find' });
    await open(page);
    let arrives;
    const held = new Promise((done) => { arrives = done; });
    await page.route('**/dashboard/leads?*', async (route) => {
      if (!isThere) await held;
      await route.continue();
    });
    await text(page).focus();
    await page.keyboard.press(`${MOD}+k`);
    const dialog = page.getByRole('dialog', { name: 'Link' });
    await expect(dialog).toBeVisible();
    if (isThere) await expect(dialog.getByRole('option').first()).toBeVisible();
    const done = dialog.getByRole('button', { name: 'Done' });
    await done.hover();
    const { y } = await done.boundingBox();
    await page.mouse.down();
    arrives();
    // Whatever was asked before this has its answer by then.
    await page.evaluate(() => fetch('/dashboard/leads?find=').then((answer) => answer.text()));
    expect(Math.abs((await done.boundingBox()).y - y)).toBeLessThan(2);
    await page.mouse.up();
    await expect(dialog.getByText('Write a web address')).toBeVisible();
  });
}

const problem = (page) => page.locator('[data-notice="saving"]');

test('without a connection, what is written waits in the browser', async ({ page, context, browserName, problems }) => {
  await join(page, browserName, 'editor', 'Kari Writer');
  const entry = await open(page, { root: [paragraph('Before.')] });
  await caret(page, 'Before.');
  await context.setOffline(true);
  await page.keyboard.type(' During.');
  await expect(problem(page)).toContainText('kept in this browser');
  await expect(page.locator('[data-save]')).not.toHaveText('Saved');
  // Leaving would lose nothing, but the person is asked. Publishing waits.
  await press(page, 'Publish');
  await expect(problem(page)).toBeVisible();
  await caret(page, 'Before. During.');
  await context.setOffline(false);
  await page.evaluate(() => dispatchEvent(new Event('online')));
  await saved(page);
  await expect(problem(page)).toHaveCount(0);
  expect(outline((await stored(page, entry)).content.root)).toEqual(['paragraph Before. During.']);

  // The window is closed before the connection is back.
  await context.setOffline(true);
  await page.keyboard.type(' After.');
  await expect(problem(page)).toBeVisible();
  await page.close({ runBeforeUnload: false });
  await context.setOffline(false);
  const again = await context.newPage();
  await again.goto(`/dashboard/entries/${entry.id}`);
  await expect(again.locator('[data-notice="restored"]')).toContainText('It’s back');
  await expect(text(again)).toHaveText('Before. During. After.');
  await saved(again);
  expect(outline((await stored(again, entry)).content.root)).toEqual(['paragraph Before. During. After.']);
  // Once is enough.
  await again.reload();
  await ready(again);
  await expect(again.locator('[data-notice]')).toHaveCount(0);
  forgetLostRequests(problems);
});

test('an answer that never came doesn’t double or lose anything', async ({ page, browserName, problems }) => {
  await join(page, browserName, 'editor', 'Kari Writer');
  const entry = await open(page, { root: [paragraph('One')] });
  // The save arrives, and the connection is cut before the answer.
  const cut = new Promise((done) => page.route('**/edits', async (route) => {
    await route.fetch();
    await route.abort();
    done();
  }, { times: 1 }));
  await caret(page, 'One');
  await page.keyboard.press('Enter');
  // The live connection may tell the page about its own save, and then it goes on before anyone sees a problem.
  await cut;
  await page.keyboard.type('Two');
  await saved(page);
  await expect(page.locator('[data-notice]')).toHaveCount(0);
  const { root } = (await stored(page, entry)).content;
  expect(outline(root)).toEqual(['paragraph One', 'paragraph Two']);
  expect(ids(root)[0]).toBe(ids(entry.content.root)[0]);
  forgetLostRequests(problems);
});

test('an answer that never came doesn’t hide what was written over, or that only some of it arrived', async ({ page, browser, browserName, problems }) => {
  await join(page, browserName, 'editor', 'Kari Writer');
  const entry = await open(page, { root: [paragraph('One'), paragraph('Two')] });
  const elsewhere = await browser.newContext({ extraHTTPHeaders: { 'x-forwarded-for': '10.9.8.6' }, baseURL: new URL(page.url()).origin });
  const other = await elsewhere.newPage();
  await join(other, browserName, 'editor', 'Jonas Lie');
  const change = async (make) => {
    const { version, content } = await stored(other, entry);
    await api(other, 'POST', `/entries/${entry.id}/edits`, { version, edits: make(ids(content.root)) });
  };
  // Somebody else writes in the same text first. Then the save arrives, and its answer doesn't.
  await page.route('**/edits', async (route) => {
    await change(([one]) => [{ do: 'replace_text', block: one, text: 'Ones by Jonas' }]);
    await route.fetch();
    await route.abort();
  }, { times: 1 });
  await caret(page, 'One');
  await page.keyboard.insertText('n by Kari');
  await saved(page);
  await expect(page.locator('[data-notice="overwritten"] blockquote')).toHaveText('Ones by Jonas');
  // This one never arrives, and somebody else has done a part of the same meanwhile.
  await page.route('**/edits', async (route) => {
    await change(() => [{ do: 'set_title', title: 'Bread for all' }]);
    await route.abort();
  }, { times: 1 });
  await page.context().setOffline(true);
  await page.getByRole('textbox', { name: 'Title' }).fill('Bread for all');
  await caret(page, 'Two');
  await page.keyboard.insertText(' and an hour of work');
  await page.context().setOffline(false);
  await saved(page);
  expect(outline((await stored(page, entry)).content.root)).toEqual(['paragraph Onen by Kari', 'paragraph Two and an hour of work']);
  // It's there until it's read.
  await page.reload();
  await ready(page);
  await page.locator('[data-notice="overwritten"]').getByRole('button', { name: 'Close' }).click();
  await page.reload();
  await ready(page);
  await expect(page.locator('[data-notice]')).toHaveCount(0);
  await elsewhere.close();
  forgetLostRequests(problems);
});

test('who else wrote is named at once, though the news about them never comes', async ({ page, browser, browserName, problems }) => {
  await page.route('**/dashboard/live?*', (route) => route.abort());
  await join(page, browserName, 'editor', 'Kari Writer');
  // Whoever comes after the page was opened isn't among the names that it began with.
  const entry = await open(page, { root: [paragraph('One')] });
  const other = await another(page, false, browser, browserName);
  await page.route('**/edits', async (route) => {
    await api(other, 'POST', `/entries/${entry.id}/edits`, { version: entry.version, edits: [{ do: 'replace_text', block: ids(entry.content.root)[0], text: 'Something by Jonas' }] });
    await route.fallback();
  }, { times: 1 });
  await caret(page, 'One');
  await page.keyboard.insertText('s by Kari');
  await saved(page);
  await expect(overwritten(page)).toContainText('Jonas Lie changed the same text');
  // It's kept with the message.
  await page.reload();
  await ready(page);
  await expect(overwritten(page)).toContainText('Jonas Lie changed the same text');
  await other.context().close();
  forgetLostRequests(problems);
});

test('what was written while an answer got lost is saved, though nothing more happens', async ({ page, browserName, problems }) => {
  // No news from the site can wake the page either.
  await page.route('**/dashboard/live?*', (route) => route.abort());
  await join(page, browserName, 'editor', 'Kari Writer');
  const entry = await open(page, { root: [paragraph('One')] });
  let cut;
  const until = new Promise((done) => { cut = done; });
  const sent = new Promise((done) => page.route('**/edits', async (route) => {
    await route.fetch();
    done();
    await until;
    await route.abort();
  }, { times: 1 }));
  await caret(page, 'One');
  await page.keyboard.press('Enter');
  await sent;
  await page.keyboard.type('Two');
  cut();
  await saved(page);
  await expect(page.locator('[data-notice]')).toHaveCount(0);
  expect(outline((await stored(page, entry)).content.root)).toEqual(['paragraph One', 'paragraph Two']);
  forgetLostRequests(problems);
});

test('a save that is lost again and again is made again by itself', async ({ page, browserName, problems }) => {
  await join(page, browserName, 'editor', 'Kari Writer');
  const entry = await open(page, { root: [paragraph('One')] });
  let lost = 0;
  await page.route('**/edits', (route) => {
    lost += 1;
    return lost % 2 ? route.abort() : route.fulfill({ status: 500, json: { error: { code: 'failed' } } });
  }, { times: 5 });
  await caret(page, 'One');
  await page.keyboard.insertText(' and two');
  await expect(problem(page)).toBeVisible();
  await saved(page);
  await expect(problem(page)).toHaveCount(0);
  expect(lost).toBe(5);
  expect(outline((await stored(page, entry)).content.root)).toEqual(['paragraph One and two']);
  forgetLostRequests(problems);
  // The browser reports the answers that the test made up as well.
  problems.splice(0, Infinity, ...problems.filter((text) => !text.includes('500')));
});

test('when the site is back, every window saves what waits in it, without being asked', async ({ page, context, browserName, problems }) => {
  let isGone = false;
  await context.route(/\/(dashboard\/live|api\/v1)[/?]/, (route) => (isGone ? route.abort() : route.fallback()));
  await join(page, browserName, 'editor', 'Kari Writer');
  // The first window hears the news for both.
  const one = await open(page, { root: [paragraph('One')] });
  const other = await context.newPage();
  await other.goto('/dashboard');
  const two = await open(other, { root: [paragraph('Two')] });
  await caret(page, 'One');
  await caret(other, 'Two');
  isGone = true;
  await page.keyboard.insertText(' more');
  await other.keyboard.insertText(' more');
  for (const window of [page, other]) await expect(problem(window)).toContainText('kept in this browser');
  isGone = false;
  for (const window of [page, other]) {
    await saved(window);
    await expect(problem(window)).toHaveCount(0);
  }
  expect(outline((await stored(page, one)).content.root)).toEqual(['paragraph One more']);
  expect(outline((await stored(page, two)).content.root)).toEqual(['paragraph Two more']);
  forgetLostRequests(problems);
});

test('two people on the same page keep each other’s work, and hear about the rest', async ({ page, browser, browserName }) => {
  await join(page, browserName, 'editor', 'Kari Writer');
  const entry = await open(page, { root: [paragraph('Rye'), paragraph('Wheat')] });
  const elsewhere = await browser.newContext({ extraHTTPHeaders: { 'x-forwarded-for': '10.9.8.7' }, baseURL: new URL(page.url()).origin });
  const other = await elsewhere.newPage();
  await join(other, browserName, 'editor', 'Jonas Lie');
  await other.goto(page.url());
  await ready(other);

  // Different paragraphs: both are kept, and nobody is disturbed.
  await caret(other, 'Wheat');
  await other.keyboard.type(' flour');
  await saved(other);
  await caret(page, 'Rye');
  await page.keyboard.type(' bread');
  await saved(page);
  await expect(text(page)).toContainText('Wheat flour');
  await page.keyboard.type('!');
  await saved(page);
  await expect(page.locator('[data-notice]')).toHaveCount(0);

  // The same paragraph: both are kept, and nobody is told anything.
  await expect(text(other)).toContainText('Rye bread!');
  await caret(other, 'Wheat flour');
  const together = await apart(other, entry);
  await caret(page, 'Wheat flour');
  await page.keyboard.type(' from Kari');
  await saved(page);
  await other.keyboard.type(' from Jonas');
  together();
  await saved(other);
  await expect(text(page)).toContainText('Wheat flour from Jonas from Kari');
  await expect(text(other)).toContainText('Wheat flour from Jonas from Kari');
  for (const one of [page, other]) await expect(one.locator('[data-notice]')).toHaveCount(0);

  // The same word: the last one wins, and sees what they wrote over.
  await caret(other, 'Rye bread!');
  await other.keyboard.press('ArrowLeft');
  const later = await apart(other, entry);
  await caret(page, 'Rye bread!');
  await page.keyboard.press('ArrowLeft');
  await page.keyboard.type('s');
  await saved(page);
  await other.keyboard.type('y');
  later();
  await saved(other);
  const told = other.locator('[data-notice="overwritten"]');
  await expect(told).toContainText('Kari Writer changed the same text');
  await expect(told.locator('blockquote')).toHaveText('Rye breads!');
  await expect(told.getByRole('link', { name: 'See the history' })).toHaveAttribute('href', `/dashboard/entries/${entry.id}/history`);
  await check(other, 'write-overwritten', { widths: [1440, PHONE.width] });
  await told.getByRole('button', { name: 'Close' }).click();
  await expect(told).toHaveCount(0);

  // Someone takes away what the other is writing in. The words stay.
  await caret(page, 'Rye bready!');
  await page.keyboard.press('Enter');
  await saved(page);
  await page.keyboard.type('New here');
  await saved(page);
  await caret(page, 'Rye bready!');
  const { version } = await stored(other, entry);
  const again = await apart(page, entry);
  await api(other, 'POST', `/entries/${entry.id}/edits`, { version, edits: [{ do: 'remove', block: ids(entry.content.root)[0] }] });
  await page.keyboard.type(' Still here');
  again();
  await saved(page);
  expect(outline((await stored(page, entry)).content.root)).toContain('paragraph Rye bready! Still here');
  await elsewhere.close();
});

test('two windows of the same person are two editors too', async ({ page, context, browserName }) => {
  await join(page, browserName, 'editor', 'Kari Writer');
  const entry = await open(page, { root: [paragraph('Rye')] });
  const other = await context.newPage();
  await other.goto(page.url());
  await ready(other);
  await caret(page, 'Rye');
  const together = await apart(page, entry);
  await caret(other, 'Rye');
  await other.keyboard.type('s one');
  await saved(other);
  await page.keyboard.type('n two');
  together();
  await saved(page);
  await expect(page.locator('[data-notice="overwritten"]')).toContainText('in another window');
  await expect(page.locator('[data-notice="overwritten"] blockquote')).toHaveText('Ryes one');
  expect(outline((await stored(page, entry)).content.root)).toEqual(['paragraph Ryen two']);
});

for (const isNew of [true, false]) test(`one's own words in ${isNew ? 'a new text' : 'a text from before'} are never told as written over, whatever the other window does elsewhere`, async ({ page, browserName }) => {
  await join(page, browserName, 'editor', 'Kari Writer');
  const entry = await open(page, { root: [paragraph('Rye'), paragraph('Wheat')] });
  await caret(page, 'Rye');
  if (isNew) await page.keyboard.press('Enter');
  await page.keyboard.type('Fresh');
  await saved(page);
  const { version } = await stored(page, entry);
  const together = await apart(page, entry);
  // The other window saves in the same sitting, so what this one goes on from isn't in the history any more.
  await api(page, 'POST', `/entries/${entry.id}/edits`, { version, edits: [{ do: 'replace_text', block: ids(entry.content.root)[1], text: 'Wheat elsewhere' }] });
  await page.keyboard.type(' bread');
  together();
  await saved(page);
  await expect.poll(async () => outline((await stored(page, entry)).content.root)).toEqual([...(isNew ? ['paragraph Rye', 'paragraph Fresh bread'] : ['paragraph RyeFresh bread']), 'paragraph Wheat elsewhere']);
  await expect(page.locator('[data-notice="overwritten"]')).toHaveCount(0);
});

test('an AI tool or a person who read a text that somebody has just begun doesn’t take what they wrote since', async ({ page, context, browser, browserName, request, baseURL }) => {
  await join(page, browserName, 'administrator', 'Kari Writer');
  const entry = await open(page, { root: [paragraph('Rye')] });
  const tool = await connect(await context.newPage(), request, baseURL, 'Claude');
  await page.bringToFront();
  await caret(page, 'Rye');
  await page.keyboard.press('Enter');
  await page.keyboard.type('Fresh');
  await saved(page);
  const read = await tool('get_content', { id: entry.id });
  const block = read.outline[1].id;
  const other = await another(page, false, browser, browserName);
  await other.goto(`/dashboard/entries/${entry.id}`);
  await ready(other);
  await caret(other, 'Fresh');
  const together = await apart(other, entry);
  await page.keyboard.type(' every day');
  await saved(page);
  await expect.poll(async () => outline((await stored(page, entry)).content.root)).toContain('paragraph Fresh every day');

  const refused = await tool('edit_content', { id: entry.id, version: read.version, edits: [{ do: 'replace_text', block, text: 'Better' }] });
  expect([refused.error.code, refused.error.clashes[0].theirs.text]).toEqual(['overtaken', 'Fresh every day']);
  // Somebody else has their words beside those.
  await other.keyboard.type(' of mine');
  together();
  await saved(other);
  await expect(overwritten(other)).toHaveCount(0);
  expect(outline((await stored(page, entry)).content.root)).toEqual(['paragraph Rye', 'paragraph Fresh of mine every day']);
  // The tool reads it again, and then it can.
  const now = await tool('get_content', { id: entry.id });
  await tool('edit_content', { id: entry.id, version: now.version, edits: [{ do: 'replace_text', block, text: 'Better' }] });
  await expect(text(page).getByText('Better', { exact: true })).toBeVisible();
  await other.context().close();
});

test('what stops saving is said, and the words are kept', async ({ page, context, browserName }) => {
  await join(page, browserName, 'editor', 'Kari Writer');
  const entry = await open(page, { root: [paragraph('Rye')] });
  // Someone moves it to the trash.
  await api(page, 'POST', `/entries/${entry.id}/trash`, {});
  await caret(page, 'Rye');
  await page.keyboard.type(' bread');
  await expect(problem(page)).toContainText('moved this to the trash');
  // The page hears that it's back, and goes on.
  await api(page, 'POST', `/entries/${entry.id}/restore`, {});
  await saved(page);
  await expect(problem(page)).toHaveCount(0);
  // The session ends, and begins again in another window.
  const cookies = await context.cookies();
  await context.clearCookies();
  await page.keyboard.type(' rolls');
  await expect(problem(page)).toContainText('You’re signed out.');
  await expect(problem(page).getByRole('link', { name: 'Sign in' })).toHaveAttribute('target', '_blank');
  await context.addCookies(cookies);
  await press(page, 'Try again');
  await saved(page);
  expect(outline((await stored(page, entry)).content.root)).toEqual(['paragraph Rye bread rolls']);
  // More than one page takes.
  await page.evaluate(() => {
    const clipboardData = new DataTransfer();
    clipboardData.setData('text/plain', 'x'.repeat(50_001));
    const event = new ClipboardEvent('paste', { clipboardData, bubbles: true, cancelable: true });
    if (!event.clipboardData?.types.length) Object.defineProperty(event, 'clipboardData', { value: clipboardData });
    document.querySelector('[data-text]').dispatchEvent(event);
  });
  await expect(problem(page)).toContainText('too much for one page');
  await page.keyboard.press(`${MOD}+z`);
  await saved(page);
});

test('an entry that comes back while the page hears that it was in the trash is saved again', async ({ page, browserName }) => {
  await join(page, browserName, 'editor', 'Kari Writer');
  const entry = await open(page, { root: [paragraph('Rye')] });
  await page.evaluate(() => {
    window.heard = 0;
    document.addEventListener('live', () => { window.heard += 1; });
  });
  let release;
  const held = new Promise((done) => { release = done; });
  let isRead;
  const read = new Promise((done) => { isRead = done; });
  await page.route(`**/api/v1/entries/${entry.id}`, async (route) => {
    const response = await route.fetch();
    isRead();
    await held;
    await route.fulfill({ response });
  }, { times: 1 });
  await api(page, 'POST', `/entries/${entry.id}/trash`, {});
  await read;
  const before = await page.evaluate(() => window.heard);
  await api(page, 'POST', `/entries/${entry.id}/restore`, {});
  await expect.poll(() => page.evaluate(() => window.heard)).toBeGreaterThan(before);
  release();
  await caret(page, 'Rye');
  await saved(page);
  await expect(problem(page)).toHaveCount(0);
});

test('someone who has saved too much for a while loses no words', async ({ page, context, browserName }) => {
  const { email } = await join(page, browserName, 'editor', 'Kari Writer');
  const entry = await open(page, { root: [paragraph('Rye')] });
  wroteEnough(email, 3000);
  await caret(page, 'Rye');
  await page.keyboard.type(' bread');
  await expect(problem(page)).toContainText('You have saved a lot in a short time.');
  await expect(page.locator('[data-save]')).not.toHaveText('Saved');
  await page.keyboard.type(' and rolls');
  await check(page, 'too-much');
  await page.setViewportSize({ width: 1280, height: 800 });
  // It doesn't ask again before the site said it would take more.
  let asked = 0;
  page.on('request', (request) => { asked += request.url().endsWith('/edits') ? 1 : 0; });
  await page.keyboard.type(' today');
  await expect(text(page)).toHaveText('Rye bread and rolls today');
  expect(asked).toBe(0);
  expect(outline((await stored(page, entry)).content.root)).toEqual(['paragraph Rye']);

  // The words are there when the page is opened again, which is too much as well.
  await page.close({ runBeforeUnload: false });
  const again = await context.newPage();
  await again.goto(`/dashboard/entries/${entry.id}`);
  await expect(text(again)).toHaveText('Rye bread and rolls today');
  await expect(problem(again)).toContainText('saved a lot');
  wroteEnough(email, 0);
  await press(again, 'Try again');
  await saved(again);
  await expect(problem(again)).toHaveCount(0);
  expect(outline((await stored(again, entry)).content.root)).toEqual(['paragraph Rye bread and rolls today']);

  // With nobody pressing anything, it goes on as soon as it can.
  wroteEnough(email, 4);
  await caret(again, 'Rye bread and rolls today');
  await again.keyboard.type(' only');
  await expect(problem(again)).toBeVisible();
  await saved(again);
  await expect(problem(again)).toHaveCount(0);
  expect(outline((await stored(again, entry)).content.root)).toEqual(['paragraph Rye bread and rolls today only']);
});

test('words that were written on a page of long ago go on top of the newest one', async ({ page, browserName }) => {
  await join(page, browserName, 'editor', 'Kari Writer');
  const entry = await open(page, { root: [paragraph('One'), paragraph('Two')] });
  /** The next save is answered as if somebody had put something in what it takes away. Gives the versions of all requests:
   * a save that the site is too busy for is sent again as it is, so there can be more than two. */
  const refuseOnce = async () => {
    const versions = [];
    await page.unroute('**/edits');
    await page.route('**/edits', async (route) => {
      versions.push(route.request().postDataJSON().version);
      if (versions.length > 1) return route.continue();
      return route.fulfill({ status: 409, json: { error: { code: 'read_again', message: 'read it again' } } });
    });
    return versions;
  };
  // Someone else has been here meanwhile, and this page hasn't heard of it yet.
  const heard = await apart(page, entry);
  const edits = [{ do: 'replace_text', block: ids(entry.content.root)[1], text: 'Two, by another' }];
  await api(page, 'POST', `/entries/${entry.id}/edits`, { version: entry.version, edits });
  const versions = await refuseOnce();
  await caret(page, 'One');
  await page.keyboard.type(' more');
  // Now it hears of it, and what it saves still says which version the words were written on.
  heard();
  await expect.poll(() => versions.length).toBeGreaterThan(1);
  await saved(page);
  await expect(problem(page)).toHaveCount(0);
  await expect(text(page)).toContainText('Two, by another');
  expect(outline((await stored(page, entry)).content.root)).toEqual(['paragraph One more', 'paragraph Two, by another']);
  expect([...new Set(versions)]).toEqual([entry.version]);

  // The address is saved by itself, and nothing is wrong with it.
  const again = await refuseOnce();
  const address = page.getByRole('textbox', { name: 'Address' });
  await address.fill(`long-ago-${browserName}`);
  await address.press('Tab');
  await expect.poll(() => again.length).toBeGreaterThan(1);
  await saved(page);
  await expect(address).not.toHaveAttribute('aria-invalid', 'true');
  expect((await stored(page, entry)).slug).toBe(`long-ago-${browserName}`);
});

test('the address, and what is wrong with it', async ({ page, browserName }) => {
  await join(page, browserName, 'editor', 'Kari Writer');
  const slug = `about-${browserName}`;
  const taken = await api(page, 'POST', '/content/post', { title: `About ${browserName}`, slug });
  await api(page, 'POST', `/entries/${taken.id}/publish`, { version: taken.version });
  const entry = await open(page, { title: 'Other' });
  const address = page.getByRole('textbox', { name: 'Address' });
  await address.fill(`  About ${browserName}!`);
  await address.press('Tab');
  await expect(address).toHaveValue(slug);
  await expect(page.getByText(`This one is free: ${slug}-2`)).toBeVisible();
  await expect(address).toHaveAttribute('aria-invalid', 'true');
  // The text is saved all the same, and publishing stops at the address.
  await text(page).click();
  await page.keyboard.type('Words');
  await saved(page);
  await press(page, 'Publish');
  await expect(address).toBeFocused();
  await address.fill(`Team ${browserName}`);
  await address.press('Tab');
  await expect(address).toHaveAttribute('aria-invalid', 'false');
  await press(page, 'Publish');
  await notice(page).toContainText('It’s published.');
  expect(await stored(page, entry)).toMatchObject({ slug: `team-${browserName}` });
  await page.goto(`/post/team-${browserName}`);
  await heading(page, 'Other');
});

test('an input method writes in its own time', async ({ page, browserName }) => {
  test.skip(browserName !== 'chromium', 'only Chromium has an input method to steer');
  await join(page, browserName, 'editor', 'Kari Writer');
  const entry = await open(page, { root: [paragraph('東'), paragraph('End')] });
  await caret(page, '東');
  const chrome = await page.context().newCDPSession(page);
  for (const text of ['k', 'きょ', 'きょう']) await chrome.send('Input.imeSetComposition', { text, selectionStart: text.length, selectionEnd: text.length });
  // Meanwhile someone changes something else, and it's shown when the word is done.
  await api(page, 'POST', `/entries/${entry.id}/edits`, { version: entry.version, edits: [{ do: 'replace_text', block: ids(entry.content.root)[1], text: 'The end' }] });
  await expect(text(page)).toHaveText('東きょうEnd');
  await chrome.send('Input.insertText', { text: '京' });
  await saved(page);
  await expect(text(page)).toHaveText('東京The end');
  await page.keyboard.type('!');
  await saved(page);
  const { root } = (await stored(page, entry)).content;
  expect([outline(root), ids(root)]).toEqual([['paragraph 東京!', 'paragraph The end'], ids(entry.content.root)]);

  // Over several lines at once, as phones do with a word that is chosen.
  await page.keyboard.press(`${MOD}+a`);
  await chrome.send('Input.imeSetComposition', { text: 'ny', selectionStart: 2, selectionEnd: 2 });
  await chrome.send('Input.insertText', { text: 'nytt' });
  await saved(page);
  expect(outline((await stored(page, entry)).content.root)).toEqual(['paragraph nytt']);
});

test('a browser that changes the page by itself is read again', async ({ page, browserName }) => {
  await join(page, browserName, 'editor', 'Kari Writer');
  const entry = await open(page, { root: [paragraph('One'), paragraph('Two'), paragraph('Three')] });
  await text(page).focus();
  // As some phone keyboards do: two lines become one, one is copied, and text is left outside of any.
  await text(page).evaluate((root) => {
    const [one, two, three] = root.children;
    one.append(' and ', ...two.childNodes);
    two.remove();
    three.after(three.cloneNode(true), 'Four');
  });
  await saved(page);
  const { root } = (await stored(page, entry)).content;
  expect(outline(root)).toEqual(['paragraph One and Two', 'paragraph Three', 'paragraph Three', 'paragraph Four']);
  const [one, , three] = ids(entry.content.root);
  expect([ids(root)[0], ids(root)[1]]).toEqual([one, three]);
});

test('the editor and the server allow the same links', async () => {
  const { good, bad } = JSON.parse(readFileSync(new URL('../../../core/src/page/links.json', import.meta.url)));
  for (const href of good) expect(isAddress(href), href).toBe(true);
  for (const href of bad) expect(isAddress(href), JSON.stringify(href)).toBe(false);
});

test('the editor and the server put what two people wrote in one text together in the same way', async () => {
  const all = JSON.parse(readFileSync(new URL('../../../core/src/page/together.json', import.meta.url)));
  const read = (one) => (typeof one === 'string' ? { text: one, marks: [] } : one && { text: one.text, marks: fromStored(one.text, one.marks) });
  for (const one of all) {
    const made = together(...[one.base, one.mine, one.theirs].map(read));
    const both = read(one.both);
    expect(made && { text: made.text, marks: toStored(made) }, JSON.stringify(one)).toEqual(both && { text: both.text, marks: toStored(both) });
  }
});

test('whatever is written, the changes between two pages give the page, and an undo takes only its own', async () => {
  const same = (one, other, what) => expect(samePage(one, other), what).toBe(true);
  for (let seed = 1; seed <= 150; seed += 1) {
    const random = dice(seed);
    const pages = [blank()];
    for (let at = 0; at < 25; at += 1) pages.push(step(pages.at(-1), random).page);
    // Places without a picture are only on the screen.
    const [middle, beforeLast, last] = [pages[10], pages.at(-2), pages.at(-1)].map(finished).map((page) => (page.lines.length ? page : blank()));
    same(tidy(last), last, `seed ${seed}: it’s tidy already`);
    same(fromStoredPage(toStoredPage(last)), last, `seed ${seed}: stored and read`);
    for (const [from, to] of [[beforeLast, last], [middle, last], [last, middle]]) {
      same(apply(from, plan(from, to).edits).page, to, `seed ${seed}: all at once`);
      let part = plan(from, to, 20);
      while (part.edits.length) part = plan(part.page, to, 20);
      same(part.page, to, `seed ${seed}: some at a time`);
    }
    same(tidy(pages.at(-1)), pages.at(-1), `seed ${seed}: it’s tidy with them too`);
    same(without(pages.at(-2), pages.at(-1), pages.at(-1)), pages.at(-2), `seed ${seed}: undo`);
    // Two people from the same page: what each of them added is there.
    let [mine, theirs] = [middle, middle];
    for (let at = 0; at < 5; at += 1) [mine, theirs] = [step(mine, random).page, step(theirs, random).page];
    const both = merge(middle, mine, theirs);
    same(tidy(both), both, `seed ${seed}: both, tidy`);
    const known = new Set(middle.lines.map(({ id }) => id));
    for (const { id, text } of [...mine.lines, ...theirs.lines]) {
      if (!known.has(id)) expect(both.lines.find((line) => line.id === id)?.text, `seed ${seed}: both`).toBe(text);
    }
    // Undo of all that one of them did: what the other one added is still there, or nothing happens.
    const left = without(middle, mine, both);
    for (const { id, text } of theirs.lines) if (left && !known.has(id)) expect(left.lines.find((line) => line.id === id)?.text, `seed ${seed}: undo`).toBe(text);
  }
});

test('the server makes the same page of the edits as the editor, whatever is written', async ({ page, browserName }) => {
  test.skip(browserName !== 'chromium', 'it’s about the server');
  await join(page, browserName, 'editor', 'Kari Writer');
  const pictures = [await put(page, photo('one.png')), await put(page, photo('two.png'))].map(({ id }) => id);
  for (let seed = 1; seed <= 12; seed += 1) {
    const random = dice(seed, pictures);
    let entry = await api(page, 'POST', '/content/post', { title: `Seed ${seed}` });
    let written = blank();
    for (let save = 0; save < 8; save += 1) {
      for (let steps = random.below(12); steps >= 0; steps -= 1) written = step(written, random).page;
      const base = fromStoredPage(entry.content);
      const { edits } = plan(base, finished(written));
      if (!edits.length) continue;
      const answer = await api(page, 'POST', `/entries/${entry.id}/edits`, { version: entry.version, edits });
      expect(answer.error, `seed ${seed}, save ${save}`).toBeUndefined();
      entry = answer.entry;
      expect(entry.content, `seed ${seed}, save ${save}`).toEqual(toStoredPage(finished(written)));
      expect(samePage(fromStoredPage(entry.content), finished(written))).toBe(true);
    }
  }
});

test('everything can be done from the keyboard', async ({ page, browserName }) => {
  await join(page, browserName, 'editor', 'Kari Writer');
  const entry = await open(page, { root: ['One', 'Two'].map((words) => paragraph(words)) });
  const tab = browserName === 'webkit' ? 'Alt+Tab' : 'Tab';
  const reach = async (name, role = 'button', key = tab) => {
    const wanted = page.getByRole(role, { name, exact: true });
    for (let tries = 0; tries < 60; tries += 1) {
      if (await wanted.evaluate((element) => element === document.activeElement)) return;
      await page.keyboard.press(key);
    }
    throw new Error(`${name} can't be reached`);
  };
  await reach('Title', 'textbox');
  await page.keyboard.press(tab);
  await expect(text(page)).toBeFocused();
  // Tab isn't kept by the text.
  await page.keyboard.press(tab);
  await expect(text(page)).not.toBeFocused();
  await reach('Address', 'textbox');
  await page.keyboard.type('by-keyboard');
  await caret(page, 'Two');
  await page.keyboard.press(`Shift+${tab}`);
  await page.keyboard.press(`Shift+${tab}`);
  // From the tools, back in the text the cursor is where it was.
  await page.locator('[data-tool="quote"]').focus();
  await page.keyboard.press('Enter');
  await saved(page);
  expect(outline((await stored(page, entry)).content.root)).toEqual(['paragraph One', ['quote', ['paragraph Two']]]);
  await expect(page.locator('[data-tool="quote"]')).toHaveAttribute('aria-pressed', 'true');
  await reach('More', 'button', `Shift+${tab}`);
  await page.keyboard.press('Enter');
  await expect(page.getByRole('menuitem', { name: 'History' })).toBeFocused();
  await page.keyboard.press('Enter');
  await heading(page, 'History');
});

/** An entry with some of everything. */
const openFull = (page) => {
  const words = 'We bake every morning, and the shop smells of cardamom until noon. ';
  const item = (text, more = {}) => ({ type: 'core/list-item', props: { text }, ...more });
  return open(page, {
    title: 'How we bake our bread',
    root: [
      { type: 'core/paragraph', props: { text: words.repeat(3), marks: [{ type: 'bold', from: 3, to: 21 }, { type: 'link', from: 40, to: 65, href: '/about' }, { type: 'italic', from: 70, to: 90 }] } },
      { type: 'core/heading', props: { level: 2, text: 'What you need' } },
      { type: 'core/list', slots: { default: [item('Rye flour'), item('Water', { slots: { default: [{ type: 'core/list', slots: { default: [item('Cold in summer'), item('Warm in winter')] } }] } })] } },
      { type: 'core/heading', props: { level: 3, text: 'Then' } },
      { type: 'core/list', props: { ordered: true }, slots: { default: [item('Mix'), item('Wait'), item('Bake')] } },
      { type: 'core/quote', slots: { default: [paragraph('The best bread in town.')] } },
      paragraph(words),
    ],
  });
};

test('the writing page is easy to use for everyone, empty and full', async ({ page, browserName }) => {
  await join(page, browserName, 'editor', 'Kari Writer');
  await open(page, { title: '' });
  await check(page, 'write-empty');
  await openFull(page);
  await caret(page, 'Cold in summer');
  await check(page, 'write');
  // On a phone, the menu has what the bar has no room for.
  await press(page, 'More');
  await expect(page.getByRole('menuitem', { name: 'Preview' })).toBeVisible();
  await check(page, 'write-menu', { widths: [PHONE.width] });
  await page.keyboard.press('Escape');
  await page.keyboard.press('Escape');
  await text(page).focus();
  await page.keyboard.press(`${MOD}+k`);
  await check(page, 'write-link');
});

test('what is written is easy to use for everyone, published, changed and in the trash', async ({ page, browserName }) => {
  await join(page, browserName, 'editor', 'Kari Writer');
  const entry = await openFull(page);
  const { slug } = await api(page, 'POST', `/entries/${entry.id}/publish`, { version: (await stored(page, entry)).version });
  await page.goto(`/dashboard/entries/${entry.id}/preview`);
  await check(page, 'preview');
  // The other browsers write a post with the same title, so the address can end with a number.
  await page.goto(`/post/${slug}`);
  await heading(page, 'How we bake our bread');
  await check(page, 'site-post');
  await page.goto('/');
  await check(page, 'site-front');
  await page.goto(`/dashboard/entries/${entry.id}`);
  await ready(page);
  await caret(page, 'Then');
  await page.keyboard.type(' this');
  await saved(page);
  await press(page, 'More');
  await page.getByRole('menuitem', { name: 'Throw away the changes' }).click();
  await check(page, 'write-discard');
  await page.getByRole('dialog').getByRole('button', { name: 'Throw away the changes' }).click();
  await notice(page).toContainText('The changes are thrown away.');
  await expect(text(page).getByText('Then', { exact: true })).toBeVisible();
  await press(page, 'More');
  await page.getByRole('menuitem', { name: 'Move to trash' }).click();
  await notice(page).toContainText('It’s in the trash.');
  await page.goto(`/dashboard/entries/${entry.id}`);
  await check(page, 'write-trash');
  await press(page, 'Restore');
  await notice(page).toContainText('It’s a draft again.');
});

test('throwing changes away doesn’t take what someone else wrote after the question', async ({ page, browserName, browser, problems }) => {
  await join(page, browserName, 'editor', 'Kari Writer');
  const context = await browser.newContext({ reducedMotion: 'reduce' });
  const other = await context.newPage();
  await join(other, browserName, 'editor', 'Bo Beside');
  await other.goto('/dashboard');
  const entry = await openFull(page);
  await api(page, 'POST', `/entries/${entry.id}/publish`, { version: (await stored(page, entry)).version });
  await page.goto(`/dashboard/entries/${entry.id}`);
  await ready(page);
  await caret(page, 'Then');
  await page.keyboard.type(' this');
  await saved(page);
  await press(page, 'More');
  await page.getByRole('menuitem', { name: 'Throw away the changes' }).click();
  const now = await stored(page, entry);
  await api(other, 'POST', `/entries/${entry.id}/edits`, { version: now.version, edits: [{ do: 'set_title', title: 'Written meanwhile' }] });
  await expect(page.getByRole('textbox', { name: 'Title' })).toHaveValue('Written meanwhile');
  await expect(page.locator('[data-save]')).toHaveText('Saved');
  await page.getByRole('dialog').getByRole('button', { name: 'Throw away the changes' }).click();
  await notice(page).toContainText('Someone has changed this since you opened it.');
  expect((await stored(page, entry)).title).toBe('Written meanwhile');
  // Asked again, it's about what is there now.
  await ready(page);
  await press(page, 'More');
  await page.getByRole('menuitem', { name: 'Throw away the changes' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Throw away the changes' }).click();
  await notice(page).toContainText('The changes are thrown away.');
  await context.close();
  forgetLostRequests(problems);
});

test('a question about a page that someone else throws away says so', async ({ page, browserName, browser, problems }) => {
  await join(page, browserName, 'editor', 'Kari Writer');
  const context = await browser.newContext({ reducedMotion: 'reduce' });
  const other = await context.newPage();
  await join(other, browserName, 'editor', 'Bo Beside');
  await other.goto('/dashboard');
  const entry = await openFull(page);
  await api(page, 'POST', `/entries/${entry.id}/publish`, { version: (await stored(page, entry)).version });
  await page.goto(`/dashboard/entries/${entry.id}`);
  await ready(page);
  await caret(page, 'Then');
  await page.keyboard.type(' this');
  await saved(page);
  await press(page, 'More');
  await page.getByRole('menuitem', { name: 'Throw away the changes' }).click();
  const dialog = page.getByRole('dialog');
  await api(other, 'POST', `/entries/${entry.id}/trash`, {});
  await expect(dialog).toContainText('What you had open isn’t there any more. Someone else has changed or removed it.');
  await expect(dialog.getByRole('button', { name: 'Throw away the changes' })).toHaveCount(0);
  await dialog.getByRole('button', { name: 'Cancel' }).click();
  await expect(dialog).toHaveCount(0);
  await context.close();
  forgetLostRequests(problems);
});

test('the fields of a type are filled in and saved', async ({ page, browserName }) => {
  await join(page, browserName, 'editor', 'Kari Writer');
  const entry = await open(page, { type: 'recipe', title: 'Buns' });
  await page.getByLabel('Intro').fill('Soft.\nSweet.');
  await page.getByLabel('Minutes').fill('45');
  await page.getByLabel('Kind').selectOption('Cake');
  await page.getByRole('checkbox', { name: 'A trip' }).check();
  await expect(page.getByLabel('Keeps for months')).toBeHidden();
  await page.getByRole('switch', { name: 'Can be frozen' }).check();
  await page.getByLabel('Keeps for months').fill('3');
  await page.getByLabel('First baked').fill('1998-05-17');
  await page.getByLabel('Color', { exact: true }).fill('#c0392b');
  await page.getByLabel('Source: Address').fill('/about');
  await page.getByLabel('Source: Text to show').fill('Grandma');
  await page.getByLabel('Source: Text to show').press('Tab');
  await saved(page);
  expect((await stored(page, entry)).fields).toMatchObject({
    intro: 'Soft.\nSweet.', minutes: 45, kind: 'cake', for: ['trip'], frozen: true, months: 3, day: '1998-05-17', color: '#c0392b',
  });
  // A picture at the side, with the picture of the site itself in the value.
  const { id } = await put(page, photo('buns.png'));
  await page.reload();
  await ready(page);
  const side = page.getByRole('figure', { name: 'Photo' });
  await side.getByRole('button', { name: 'From the library' }).click();
  await page.getByRole('dialog', { name: 'Choose a picture' }).locator('.tile').filter({ has: page.locator(`[value="${id}"]`) }).dblclick();
  await expect(side).toHaveAttribute('data-state', 'placed');
  await saved(page);
  await expect.poll(async () => (await stored(page, entry)).fields.photo?.picture).toBe(id);
  await check(page, 'write-fields');
  await page.reload();
  await ready(page);
  await expect(page.getByLabel('Minutes')).toHaveValue('45');
  await expect(page.getByLabel('Source: Text to show')).toHaveValue('Grandma');
  // What the server doesn't take is said at the field, and the rest is still saved.
  await page.getByLabel('Minutes').fill('0');
  await page.getByLabel('Minutes').press('Tab');
  await expect(page.getByLabel('Minutes')).toHaveAttribute('aria-invalid', 'true');
  await page.getByLabel('Minutes').fill('50');
  await page.getByLabel('Minutes').press('Tab');
  await saved(page);
  expect((await stored(page, entry)).fields).toMatchObject({ minutes: 50 });
});

test('someone who may not publish writes, and has no button for it', async ({ page, browserName }) => {
  await join(page, browserName, 'contributor', 'Ola Helper');
  await page.goto('/dashboard');
  await expect(page.getByRole('link', { name: 'Pages' })).toHaveCount(0);
  await page.goto('/dashboard/content/post');
  await press(page, 'New post');
  await ready(page);
  await page.getByRole('textbox', { name: 'Title' }).fill('A proposal');
  await saved(page);
  await expect(page.getByRole('button', { name: 'Publish' })).toHaveCount(0);
  const id = page.url().split('/').pop();
  const { version } = await stored(page, { id });
  expect((await api(page, 'POST', `/entries/${id}/publish`, { version })).error.code).toBe('refused');
});

test.describe('on a phone', () => {
  test.use({ viewport: PHONE });

  test('writing and formatting work with a finger', async ({ page, browser, browserName }) => {
    test.skip(browserName === 'firefox', 'Firefox has no phone to act as here');
    await join(page, browserName, 'editor', 'Kari Writer');
    const entry = await open(page, { root: [paragraph('Rye')] });
    const phone = await browser.newContext({
      viewport: PHONE, hasTouch: true, isMobile: true, baseURL: new URL(page.url()).origin, storageState: await page.context().storageState(),
    });
    const small = await phone.newPage();
    await small.goto(`/dashboard/entries/${entry.id}`);
    await ready(small);
    await text(small).getByText('Rye').tap();
    await caret(small, 'Rye');
    await small.keyboard.type(' bread');
    await small.keyboard.press('Enter');
    // The keyboard stays open when a tool is pressed, because the text keeps the focus.
    await small.locator('[data-tool="list"]').tap();
    await expect(text(small)).toBeFocused();
    await small.keyboard.type('Flour');
    await saved(small);
    expect(outline((await stored(page, entry)).content.root)).toEqual(['paragraph Rye bread', ['list', ['list-item Flour']]]);
    // The tools are always there, also far down on the page.
    for (let line = 0; line < 30; line += 1) await small.keyboard.press('Shift+Enter');
    await expect(small.locator('[data-tool="bold"]')).toBeInViewport();
    await saved(small);
    await phone.close();
  });
});

test('the fields that grow with their words never have anything to scroll', async ({ page, browserName }) => {
  await join(page, browserName, 'editor', 'Kari Writer');
  const { id: picture } = await put(page, photo('bread.png', { width: 40, height: 30 }));
  await open(page, { title: '', root: [
    { type: 'core/picture', props: { picture } },
    { type: 'core/section', slots: { default: [{ type: 'core/heading', props: { text: 'Bread', level: 2 } }, paragraph('We bake.')] } },
  ] });
  const title = page.getByRole('textbox', { name: 'Title' });
  const words = 'Rye, spelt and barley, jug by jug, þeyttur rjómi, Ågot og Øystein, '.repeat(6).trim();
  // A field with more in it than it shows gets a scrollbar, in a system that always shows them.
  const over = () => page.locator('.write-page textarea').evaluateAll((all) => all.map((field) => field.scrollHeight - field.clientHeight));
  for (const width of [1280, 768, PHONE.width]) {
    await page.setViewportSize({ width, height: 800 });
    for (const said of ['', 'Bread', words]) {
      await title.fill(said);
      const found = await over();
      expect(found.length).toBeGreaterThan(1);
      expect(Math.max(...found), `${width} px, ${said.length} letters: ${found}`).toBeLessThanOrEqual(0);
    }
  }
});

test('without scripts the page can be read, and an unknown address looks like the site', async ({ page, browser, browserName }) => {
  await join(page, browserName, 'editor', 'Kari Writer');
  const entry = await open(page, { root: [paragraph('We bake every morning.')] });
  const plain = await browser.newContext({ javaScriptEnabled: false, storageState: await page.context().storageState(), baseURL: new URL(page.url()).origin });
  const quiet = await plain.newPage();
  for (const [width, colorScheme] of [[1440, 'light'], [PHONE.width, 'dark']]) {
    await quiet.setViewportSize({ width, height: PHONE.height });
    await quiet.emulateMedia({ colorScheme });
    await quiet.goto(`/dashboard/entries/${entry.id}`);
    await expect(quiet.getByText('We bake every morning.')).toBeVisible();
    await expect(quiet.locator('.needs-script').filter({ visible: true })).toHaveCount(0);
    if (process.env.SHOTS) await quiet.screenshot({ path: `${process.env.SHOTS}/write-no-script-${width}-${colorScheme}.png`, fullPage: true });
  }
  await plain.close();
  const answer = await page.request.get('/post/nothing-here');
  expect(answer.status()).toBe(404);
  // Loaded without its status, because a browser logs an answer that isn't found as an error.
  await page.route('**/post/nothing-here', async (route) => route.fulfill({ response: await route.fetch(), status: 200 }));
  await page.goto('/post/nothing-here');
  await check(page, 'site-not-found');
});

// Found by a review of the website builder's saving, on 2026-12-27.
test('a title that is put back after somebody else changed it is stored', async ({ page, browserName }) => {
  await join(page, browserName, 'administrator', 'Kari Baker');
  const entry = await open(page, { root: [paragraph('First one')] });
  const other = await page.context().newPage();
  await other.goto('/dashboard');
  // Another window renames it right before the first save arrives, which is about the text only.
  let isFirst = true;
  await page.route('**/edits', async (route) => {
    if (isFirst) {
      isFirst = false;
      const { version } = await stored(other, entry);
      await api(other, 'POST', `/entries/${entry.id}/edits`, { version, edits: [{ do: 'set_title', title: 'Their bread' }] });
    }
    await route.continue();
  });
  await caret(page, 'First one');
  await page.keyboard.type('!');
  const title = page.locator('textarea[data-title]');
  await expect(title).toHaveValue('Their bread');
  await saved(page);
  await title.fill('Bread');
  await expect.poll(async () => (await stored(page, entry)).title).toBe('Bread');
  await saved(page);
});

/** The site can't be reached for this entry from this window. The answer makes it work again. */
async function unreachable(page, { id }) {
  const isIt = (url) => url.pathname.startsWith(`/api/v1/entries/${id}`);
  await page.route(isIt, (route) => route.abort());
  return async () => {
    await page.unroute(isIt);
    await page.evaluate(() => dispatchEvent(new Event('online')));
  };
}
/** A window with the entry that loses its connection. The answer writes `more` after the line `words`, and closes it after `then`. */
async function openToClose(page, entry, { takesOver = true } = {}) {
  const window = await page.context().newPage();
  // It never hears that another window is closed. The first lock is the one for its own words.
  if (!takesOver) {
    await window.addInitScript(() => {
      // On the class: WebKit throws `navigator.locks` away when nobody holds it and makes a new one, without what was put on it.
      const { prototype } = globalThis.LockManager ?? {};
      const ask = prototype?.request;
      let isFirst = true;
      if (ask) prototype.request = function (...all) {
        if (!isFirst) return new Promise(() => {});
        isFirst = false;
        return ask.apply(this, all);
      };
    });
  }
  await window.goto(`/dashboard/entries/${entry.id}`);
  await ready(window);
  await unreachable(window, entry);
  return async (words, more, then) => {
    await window.bringToFront();
    await caret(window, words);
    await window.keyboard.type(more);
    await expect(problem(window)).toContainText('kept in this browser');
    await then?.();
    await window.close({ runBeforeUnload: false });
  };
}
/** What was written over is kept until somebody has read it. */
async function read(page) {
  while (await overwritten(page).count()) await overwritten(page).first().getByRole('button', { name: 'Close' }).click();
}
const keptHere = (page) => page.evaluate(() => Object.keys(localStorage).filter((key) => /^componentor (kept|unsaved) /.test(key)).length);
const storedTexts = async (page, entry) => outline((await stored(page, entry)).content.root).map((line) => line.replace('paragraph ', ''));
const three = () => [paragraph('First one'), paragraph('Second one'), paragraph('Third one')];

for (const [count, words] of [['two', ['First one', 'Third one']], ['three', ['First one', 'Third one', 'Second one']]]) {
  test(`what ${count} closed windows kept in different texts all comes back`, async ({ page, browserName, problems }) => {
    await join(page, browserName, 'editor', 'Kari Writer');
    const entry = await api(page, 'POST', '/content/post', { title: 'Bread', content: { root: three() } });
    const closes = [];
    for (const line of words) closes.push([line, await openToClose(page, entry)]);
    for (const [line, close] of closes) await close(line, ' more');
    // One that is still open can have taken over what another one kept.
    expect(await keptHere(page)).toBeGreaterThan(0);
    // Under a name that the version before doesn't look for: its editor doesn't open when it meets this.
    expect(await page.evaluate(() => Object.keys(localStorage).filter((key) => key.startsWith('componentor unsaved')))).toEqual([]);
    await page.goto(`/dashboard/entries/${entry.id}`);
    await ready(page);
    await expect(page.locator('[data-notice="restored"]')).toHaveCount(1);
    const wanted = three().map(({ props }) => (words.includes(props.text) ? `${props.text} more` : props.text));
    await expect.poll(() => storedTexts(page, entry)).toEqual(wanted);
    await expect.poll(() => keptHere(page)).toBe(0);
    await expect(overwritten(page)).toHaveCount(0);
    forgetLostRequests(problems);
  });
}

test('of what two closed windows kept in the same text, one is there and the other is told', async ({ page, browserName, problems }) => {
  await join(page, browserName, 'editor', 'Kari Writer');
  const entry = await api(page, 'POST', '/content/post', { title: 'Bread', content: { root: three() } });
  const [one, other] = [await openToClose(page, entry), await openToClose(page, entry)];
  // Both have words of their own before one of them closes, or the other would go on with what that one wrote.
  await one('First one', ' with rye', () => other('First one', ' with wheat'));
  await page.goto(`/dashboard/entries/${entry.id}`);
  await ready(page);
  await expect(overwritten(page)).toHaveCount(1);
  await expect(overwritten(page)).toContainText('in another window');
  // It was never saved, so it isn't in the history.
  await expect(overwritten(page).getByRole('link')).toHaveCount(0);
  await expect.poll(async () => (await storedTexts(page, entry))[0]).toMatch(/with (rye|wheat)$/);
  const [first] = await storedTexts(page, entry);
  await expect(overwritten(page).locator('blockquote')).toHaveText(first.endsWith('rye') ? 'First one with wheat' : 'First one with rye');
  await read(page);
  await expect.poll(() => keptHere(page)).toBe(0);
  forgetLostRequests(problems);
});

for (const isReached of [true, false]) {
  test(`what two closed windows wrote on different versions comes back, and what it writes over is told${isReached ? '' : ', though the site can’t be reached at first'}`, async ({ page, browser, browserName, problems }) => {
    await join(page, browserName, 'editor', 'Kari Writer');
    const entry = await api(page, 'POST', '/content/post', { title: 'Bread', content: { root: three() } });
    const jonas = await another(page, false, browser, browserName);
    const theirs = async (index, text) => {
      const { version, content } = await stored(jonas, entry);
      await api(jonas, 'POST', `/entries/${entry.id}/edits`, { version, edits: [{ do: 'replace_text', block: content.root[index].id, text, marks: [] }] });
    };
    const one = await openToClose(page, entry);
    await theirs(0, 'First ones by Jonas');
    const other = await openToClose(page, entry);
    await theirs(2, 'Third ones by Jonas');
    await one('First one', 'n more');
    await other('Third one', 'n more');
    const reach = isReached ? null : await unreachable(page, entry);
    await page.goto(`/dashboard/entries/${entry.id}`);
    await ready(page);
    const restored = page.locator('[data-notice="restored"]');
    if (reach) {
      await expect(problem(page)).toContainText('kept in this browser');
      // Both are on the screen and kept by this window. That is so after loading it again, too.
      await expect(restored).toContainText('It’s back');
      expect(await keptHere(page)).toBe(1);
      page.on('dialog', (dialog) => dialog.accept());
      await page.goto('/dashboard');
      await page.goto(`/dashboard/entries/${entry.id}`);
      await ready(page);
      await expect(restored).toContainText('It’s back');
      expect(await keptHere(page)).toBe(1);
      await reach();
    }
    await expect.poll(() => storedTexts(page, entry)).toEqual(['First onen more', 'Second one', 'Third onen more']);
    await expect(restored).toContainText('It’s back');
    await expect(overwritten(page)).toHaveCount(2);
    for (const words of ['First ones by Jonas', 'Third ones by Jonas']) await expect(overwritten(page).filter({ hasText: words })).toContainText('Jonas Lie changed the same text');
    await read(page);
    await expect.poll(() => keptHere(page)).toBe(0);
    await jonas.context().close();
    forgetLostRequests(problems);
  });
}

test('what a closed window saved without hearing it doesn’t come back over what another one wrote later', async ({ page, browserName, problems }) => {
  await join(page, browserName, 'editor', 'Kari Writer');
  const entry = await api(page, 'POST', '/content/post', { title: 'Bread', content: { root: three() } });
  const one = await page.context().newPage();
  await one.goto(`/dashboard/entries/${entry.id}`);
  await ready(one);
  await caret(one, 'First one');
  // The save arrives, but its answer is lost, and nothing after it gets through. What is read before it isn't the save.
  await one.evaluate((id) => {
    const { fetch } = window;
    let isLost = false;
    window.fetch = async (address, more) => {
      if (!String(address).startsWith(`/api/v1/entries/${id}`)) return fetch(address, more);
      if (!isLost) {
        if (!String(address).endsWith('/edits')) return fetch(address, more);
        isLost = true;
        await fetch(address, more);
      }
      throw new TypeError('lost');
    };
  }, entry.id);
  await one.keyboard.insertText(' with rye');
  await expect(problem(one)).toContainText('kept in this browser');
  await expect.poll(async () => (await storedTexts(page, entry))[0]).toBe('First one with rye');
  const other = await openToClose(page, entry);
  await one.close({ runBeforeUnload: false });
  await other('First one with rye', ' and seeds');
  expect(await keptHere(page)).toBeGreaterThan(0);
  await page.goto(`/dashboard/entries/${entry.id}`);
  await ready(page);
  await expect.poll(() => keptHere(page)).toBe(0);
  await saved(page);
  expect((await storedTexts(page, entry))[0]).toBe('First one with rye and seeds');
  await expect(overwritten(page)).toHaveCount(0);
  forgetLostRequests(problems);
});

test('when the browser is full, what closed windows kept stays there until it’s saved', async ({ page, browserName, problems }) => {
  await join(page, browserName, 'editor', 'Kari Writer');
  const entry = await api(page, 'POST', '/content/post', { title: 'Bread', content: { root: three() } });
  const [one, other] = [await openToClose(page, entry), await openToClose(page, entry, { takesOver: false })];
  await one('First one', ' more');
  await other('Third one', ' more');
  expect(await keptHere(page)).toBe(2);
  const before = await page.evaluate(() => JSON.stringify(Object.entries(localStorage).sort()));
  await page.addInitScript(() => { Storage.prototype.setItem = () => { throw new DOMException('full', 'QuotaExceededError'); }; });
  const reach = await unreachable(page, entry);
  await page.goto(`/dashboard/entries/${entry.id}`);
  await ready(page);
  // Each has a save that nobody has answered. Until the site says what became of the first, the other one stays where it is.
  await expect(text(page)).toContainText(/(First|Third) one more/);
  await expect(problem(page)).toContainText('can’t keep what you write');
  expect(await page.evaluate(() => JSON.stringify(Object.entries(localStorage).sort()))).toBe(before);
  await reach();
  await expect.poll(() => storedTexts(page, entry)).toEqual(['First one more', 'Second one', 'Third one more']);
  await expect.poll(() => keptHere(page)).toBe(0);
  await saved(page);
  await page.reload();
  await ready(page);
  await expect(page.locator('[data-notice]')).toHaveCount(0);
  forgetLostRequests(problems);
});

/** Somebody else who writes, or the same person in another window. */
const another = async (page, isSame, browser, browserName) => {
  if (isSame) return page.context().newPage();
  const context = await browser.newContext({ extraHTTPHeaders: { 'x-forwarded-for': `10.9.${randomInt(256)}.${randomInt(1, 255)}` }, baseURL: new URL(page.url()).origin });
  const other = await context.newPage();
  await join(other, browserName, 'editor', 'Jonas Lie');
  return other;
};
const overwritten = (page) => page.locator('[data-notice="overwritten"]');

for (const [who, isSame] of [['somebody else', false], ['the same person in another window', true]]) {
  const says = isSame ? 'in another window' : 'Jonas Lie changed the same text';

  test(`a text that was taken away is put back by two, and what ${who} wrote in it is told`, async ({ page, browser, browserName, problems }) => {
    await join(page, browserName, 'editor', 'Kari Writer');
    const entry = await open(page, { root: [paragraph('Rye'), paragraph('Wheat')] });
    const third = await page.context().newPage();
    await third.goto('/dashboard');
    const other = await another(page, isSame, browser, browserName);
    await other.goto(`/dashboard/entries/${entry.id}`);
    await ready(other);
    // The saves of both wait until they're let go, as with a slow connection.
    const hold = async (window) => {
      const waiting = [];
      let isOpen = false;
      await window.route('**/edits', async (route) => {
        if (!isOpen) await new Promise((go) => { waiting.push(go); });
        await route.continue();
      });
      return { count: () => waiting.length, one: () => waiting.shift()(), open: () => { isOpen = true; waiting.splice(0).forEach((go) => go()); } };
    };
    const [mine, theirs] = [await hold(page), await hold(other)];
    await other.bringToFront();
    await caret(other, 'Rye');
    await other.keyboard.type(' of the other');
    await page.bringToFront();
    await caret(page, 'Rye');
    await page.keyboard.type(' of this one');
    await expect.poll(() => [mine.count(), theirs.count()]).toEqual([1, 1]);
    await api(third, 'POST', `/entries/${entry.id}/edits`, { version: entry.version, edits: [{ do: 'remove', block: ids(entry.content.root)[0] }] });
    // Both hear that it's gone and put it back. This page is about to when the other one has.
    mine.one();
    await expect.poll(() => mine.count()).toBe(1);
    theirs.open();
    await expect.poll(async () => outline((await stored(third, entry)).content.root)).toContain('paragraph Rye of the other');
    mine.open();
    await expect.poll(async () => outline((await stored(third, entry)).content.root)).toContain('paragraph Rye of this one');
    await saved(page);
    await expect(overwritten(page)).toHaveCount(1);
    await expect(overwritten(page)).toContainText(says);
    await expect(overwritten(page).locator('blockquote')).toHaveText('Rye of the other');
    if (!isSame) await other.context().close();
    // The site says no to an element that's gone, and to one that's there already.
    problems.splice(0, Infinity, ...problems.filter((problem) => !problem.includes('422')));
  });

  test(`a text that was taken away and put back before this page saves: what ${who} wrote in it is told`, async ({ page, browser, browserName }) => {
    await join(page, browserName, 'editor', 'Kari Writer');
    // One takes it away, and the other puts it back. The page knows the names of those who were there when it was opened.
    const jonas = await another(page, false, browser, browserName);
    const entry = await open(page, { root: [paragraph('Rye'), paragraph('Wheat')] });
    const kari = await another(page, true);
    for (const window of [jonas, kari]) await window.goto('/dashboard');
    const [remover, other] = isSame ? [jonas, kari] : [kari, jonas];
    const together = await apart(page, entry);
    let go;
    const until = new Promise((done) => { go = done; });
    await page.route('**/edits', async (route) => { await until; await route.continue(); });
    await page.bringToFront();
    await caret(page, 'Rye');
    await page.keyboard.type('n of this one');
    const [block] = ids(entry.content.root);
    const { entry: { version } } = await api(remover, 'POST', `/entries/${entry.id}/edits`, { version: entry.version, edits: [{ do: 'remove', block }] });
    await api(other, 'POST', `/entries/${entry.id}/edits`, { version, edits: [{ do: 'insert', block: { id: block, ...paragraph('Ryes of the other') }, at: { start_of: null } }] });
    go();
    together();
    await saved(page);
    expect(outline((await stored(page, entry)).content.root)).toEqual(['paragraph Ryen of this one', 'paragraph Wheat']);
    await expect(overwritten(page)).toHaveCount(1);
    await expect(overwritten(page)).toContainText(says);
    await expect(overwritten(page).locator('blockquote')).toHaveText('Ryes of the other');
    await jonas.context().close();
  });
}

test('what is written over is told, also when the site can no longer say it', async ({ page, browser, browserName, problems }) => {
  await join(page, browserName, 'editor', 'Kari Writer');
  const entry = await open(page, { title: 'Bread', root: [paragraph('Rye'), paragraph('Wheat'), paragraph('Oats')] });
  const other = await another(page, false, browser, browserName);
  await other.goto('/dashboard');
  let isFirst = true;
  let go;
  const until = new Promise((done) => { go = done; });
  await page.route('**/edits', async (route) => {
    await until;
    if (!isFirst) return route.continue();
    isFirst = false;
    return route.fulfill({ status: 409, json: { error: { code: 'read_again', message: 'read it again', is_save: true } } });
  });
  const together = await apart(page, entry);
  const [rye, wheat, oats] = ids(entry.content.root);
  await api(other, 'POST', `/entries/${entry.id}/edits`, { version: entry.version, edits: [
    { do: 'set_title', title: 'Their bread' }, { do: 'replace_text', block: rye, text: 'Ryes of theirs' }, { do: 'replace_text', block: wheat, text: 'Wheat of theirs' }, { do: 'replace_text', block: oats, text: 'Oats of theirs' },
  ] });
  await caret(page, 'Rye');
  await page.keyboard.type('n of mine');
  await caret(page, 'Oats');
  for (let letter = 0; letter < 5; letter += 1) await page.keyboard.press('Backspace');
  await page.locator('textarea[data-title]').fill('My bread');
  go();
  together();
  await expect.poll(async () => outline((await stored(page, entry)).content.root)).toEqual(['paragraph Ryen of mine', 'paragraph Wheat of theirs']);
  await saved(page);
  expect((await stored(page, entry)).title).toBe('My bread');
  // Each of the three that this page has written over, and nothing of the one that it hasn't.
  await expect(overwritten(page)).toHaveCount(3);
  for (const words of ['Their bread', 'Ryes of theirs', 'Oats of theirs']) await expect(overwritten(page).locator('blockquote').filter({ hasText: words })).toHaveCount(1);
  await other.context().close();
  problems.splice(0, Infinity, ...problems.filter((problem) => !problem.includes('409')));
});

for (const isLost of [false, true]) {
  test(`what somebody else wrote while a save was on its way is told when it’s written over${isLost ? ', also when the answer is lost' : ''}`, async ({ page, browser, browserName }) => {
    await join(page, browserName, 'editor', 'Kari Writer');
    const entry = await open(page, { root: [paragraph('Rye'), paragraph('Wheat')] });
    const other = await another(page, false, browser, browserName);
    await other.goto('/dashboard');
    const [rye, wheat] = ids(entry.content.root);
    const theirs = async (block, text) => {
      const { version } = await stored(other, entry);
      await api(other, 'POST', `/entries/${entry.id}/edits`, { version, edits: [{ do: 'replace_text', block, text }] });
    };
    // The first save waits until it's sent, and so does its answer.
    await page.evaluate((isLost) => {
      const send = window.fetch;
      window.fetch = async (...request) => {
        if (window.answer || !String(request[0]).endsWith('/edits')) return send(...request);
        const wait = (name) => new Promise((done) => { window.answer[name] = done; });
        window.answer = {};
        const until = wait('go');
        await wait('send');
        const response = await send(...request);
        window.answer.status = response.status;
        await until;
        if (isLost) throw new TypeError('lost');
        return response;
      };
    }, isLost);
    const together = await apart(page, entry);
    const title = page.locator('textarea[data-title]');
    // It has a space at its end when it's sent, and none on the site. Of a lost save, it shows that it was stored.
    await title.fill(isLost ? 'My bread' : 'My bread ');
    await expect.poll(() => page.evaluate(() => Boolean(window.answer?.send))).toBe(true);
    if (!isLost) await theirs(wheat, 'Wheats of theirs');
    await page.evaluate(() => window.answer.send());
    await expect.poll(() => page.evaluate(() => window.answer.status)).toBe(200);
    if (isLost) await theirs(rye, 'Ryes of theirs');
    await caret(page, isLost ? 'Rye' : 'Wheat');
    await page.keyboard.type('n of mine');
    await title.fill('My bread and rolls');
    await page.evaluate(() => window.answer.go());
    together();
    await expect.poll(async () => outline((await stored(page, entry)).content.root)).toContain(`paragraph ${isLost ? 'Rye' : 'Wheat'}n of mine`);
    await expect.poll(async () => (await stored(page, entry)).title).toBe('My bread and rolls');
    await saved(page);
    // Only what is theirs: the title was mine all the time, though the site stores it without the space at its end.
    await expect(overwritten(page).locator('blockquote')).toHaveText([isLost ? 'Ryes of theirs' : 'Wheats of theirs']);
    await other.context().close();
  });
}

test('a cursor at the end of a word that somebody else goes on writing stays at the end of it', () => {
  expect(carryCursor('Rye bre', 'Rye bread', 7)).toBe(9);
  expect(carryCursor('Rye bre', 'Rye bread and butter', 7)).toBe(9);
  // Another word begins after the cursor, and a cursor in the middle stays where it was.
  expect(carryCursor('Rye', 'Rye bread', 3)).toBe(3);
  expect(carryCursor('Rye ', 'Rye bread', 4)).toBe(4);
  expect(carryCursor('Rye bre', 'Rye bread', 3)).toBe(3);
  expect(carryCursor('Rye', 'Good Rye', 3)).toBe(8);
  // The same in the middle of a text, and when there are other words before it too.
  expect(carryCursor('Rye bre and rolls', 'Rye bread and rolls', 7)).toBe(9);
  expect(carryCursor('Rye bre', 'Good rye bread', 7)).toBe(14);
  // What somebody has chosen doesn't get longer.
  expect(carryPart('Rye bre', 'Rye bread', 7, 7)).toEqual([9, 9]);
  expect(carryPart('Rye bre', 'Rye bread', 4, 7)).toEqual([4, 7]);
});

test('what one window writes over in another is found, and nothing else', () => {
  const page = (...lines) => fromStoredPage({ root: lines });
  const heading = (text, level) => ({ id: 'headingaaa', type: 'core/heading', version: 1, props: { text, level } });
  const picture = (description, width) => ({ id: 'pictureaaa', type: 'core/picture', version: 1, props: { picture: 'one', description, width } });
  const seen = page(heading('One', 2), picture('Bread', 'text'));
  const theirs = page(heading('One of theirs', 3), picture('Rolls', 'wide'), { id: 'newaaaaaaa', version: 1, ...paragraph('New') });
  const entry = (page) => ({ title: 'Bread', slug: null, parent: null, fields: {}, page });
  const layer = (mine) => ({ base: entry(seen), mine: entry(mine) });
  const found = (mine) => joined(entry(seen), [layer(theirs), layer(mine)], LINES).over.map(({ clash: { what, theirs } }) => [what, theirs.text ?? theirs.props?.description ?? theirs]);
  expect(found(seen)).toEqual([]);
  expect(found(theirs)).toEqual([]);
  expect(found(page(heading('One of mine', 2), picture('Bread', 'wide')))).toEqual([['text', 'One of theirs']]);
  expect(found(page(heading('One', 4), picture('Cakes', 'text')))).toEqual([['setting:level', 3], ['setting:description', 'Rolls']]);
  // Taken away here, after they changed it.
  expect(found(page())).toEqual([['text', 'One of theirs'], ['removed', 'Rolls']]);
});

test('what is written in the very moment that a save ends is saved too', async ({ page, browserName }) => {
  await join(page, browserName, 'editor', 'Kari Writer');
  const entry = await open(page, { root: [paragraph('Rye')] });
  await page.evaluate(() => {
    const { saver } = document.querySelector('c-editor');
    const { told } = saver;
    let isLate = false;
    saver.told = (state, more) => {
      told(state, more);
      if (state !== 'saved' || isLate) return;
      isLate = true;
      // The save has nothing more to do, and nobody knows yet that it's over.
      Promise.resolve().then(() => {
        const title = document.querySelector('textarea[data-title]');
        title.value = 'Bread at last';
        title.dispatchEvent(new Event('input', { bubbles: true }));
      });
    };
  });
  await caret(page, 'Rye');
  await page.keyboard.type(' bread');
  await expect.poll(async () => (await stored(page, entry)).title).toBe('Bread at last');
  await saved(page);
});

for (const [script, letter] of [['Japanese', 'あ'], ['Cyrillic', 'я'], ['Latin', 'a']]) {
  test(`a long text in ${script} is saved`, async ({ page, browserName }) => {
    await join(page, browserName, 'administrator', 'Kari Baker');
    const entry = await open(page, { root: [paragraph('First one'), paragraph(letter.repeat(40_000))] });
    await caret(page, letter.repeat(40_000), 0);
    await page.keyboard.type('begins ');
    await expect.poll(async () => JSON.stringify((await stored(page, entry)).content.root), { timeout: 20_000 }).toContain('begins ');
    await saved(page);
  });
}

test('in a browser that keeps nothing, a post is saved and published', async ({ page, browserName, problems }) => {
  await page.addInitScript(() => Object.defineProperty(window, 'localStorage', { get() { throw new DOMException('no', 'SecurityError'); } }));
  await join(page, browserName, 'administrator', 'Kari Baker');
  const entry = await open(page, { root: [paragraph('First one')] });
  await caret(page, 'First one');
  await page.keyboard.type(' more');
  await expect.poll(async () => JSON.stringify((await stored(page, entry)).content.root)).toContain('First one more');
  await page.locator('[data-publish]').first().click();
  // Not from the page itself: publishing opens it again, and what a page asks while it's left gets no answer.
  await expect.poll(async () => (await (await page.request.get(`/api/v1/entries/${entry.id}`)).json()).status).toBe('publish');
  problems.splice(0);
});
