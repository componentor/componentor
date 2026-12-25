// Connecting an AI tool, in the settings and on the page where people agree to it. All of it works without
// scripts, except the fresh check with a passkey.
import { anHourLater, check, expect, forgetLostRequests, heading, join, notice, PHONE, press, test } from './support.js';
import { photo } from './pictures.js';
import { answered, ask, connect, listening, use } from './tool.js';

const EVIL = 'https://evil.example/callback';

test('an AI tool is connected, writes, is undone and is disconnected', async ({ page, browser, browserName, request, baseURL }) => {
  await join(page, browserName, 'editor', 'Kari Writer');
  await page.goto('/dashboard/settings/connections');
  await expect(page.getByLabel('The address to paste into the tool')).toHaveValue(`${baseURL}/mcp`);
  await expect(page.getByText('Nothing is connected yet.')).toBeVisible();
  await check(page, 'connections-none');
  for (const name of ['Claude', 'Claude Code', 'ChatGPT', 'Gemini']) await page.locator('summary').getByText(name, { exact: true }).click();
  await check(page, 'connections-how');

  const { back, stop } = await listening();
  const tool = await ask(request, baseURL, 'Garden Helper', back);
  await page.goto(tool.address);
  await heading(page, 'Connect an AI tool?');
  await expect(page.getByText('This is a program on your computer')).toBeVisible();
  const right = (name) => page.getByRole('switch', { name });
  for (const name of ['Read content', 'Write in drafts']) await expect(right(name)).toBeChecked();
  await expect(right('Move to the trash')).not.toBeChecked();
  // What an editor can't do, an editor can't give.
  await expect(right('Make content types')).toBeDisabled();
  await check(page, 'connect');

  const said = await answered(page, back, () => press(page, 'Connect'));
  await heading(page, 'Back in the tool');
  stop();
  expect([said.get('state'), said.get('iss')]).toEqual(['xyz', baseURL]);
  const call = await use(request, tool, back, said.get('code'));
  const made = await call('create_content', { type: 'post', title: 'Bread', content: { root: [{ type: 'core/paragraph', props: { text: 'We bake on Mondays' } }] } });
  const [{ id: block }] = made.outline;
  await call('edit_content', { id: made.id, version: made.version, edits: [{ do: 'replace_text', block, text: 'We bake on Fridays' }] });

  // The person sees that the tool did it, and takes it back.
  await page.goto(`/dashboard/entries/${made.id}/history`);
  await expect(page.getByRole('main')).toContainText('Garden Helper');
  await page.getByRole('link', { name: /Edited/ }).click();
  await press(page, 'Take back this change');
  await notice(page).toContainText('It’s taken back.');
  expect((await call('get_content', { id: made.id })).outline[0].text).toBe('We bake on Mondays');

  // The private link shows the draft to someone who isn't signed in, and to nobody without its code.
  const { link } = await call('get_preview', { id: made.id });
  const context = await browser.newContext({ baseURL });
  const visitor = await context.newPage();
  await visitor.goto(link);
  await expect(visitor.getByText('We bake on Mondays')).toBeVisible();
  expect(visitor.url()).not.toContain('#');
  await check(visitor, 'preview');
  const stranger = await (await browser.newContext({ baseURL })).newPage();
  await stranger.goto(visitor.url());
  await heading(stranger, 'This preview is over');
  await check(stranger, 'preview-over');
  await context.close();
  await stranger.context().close();

  await page.goto('/dashboard/settings/connections');
  await check(page, 'connections');
  await page.getByRole('link', { name: 'Change Garden Helper' }).click();
  await heading(page, 'Garden Helper');
  await check(page, 'connection');
  await right('Write in drafts').uncheck();
  await press(page, 'Save');
  await notice(page).toBeVisible();
  await expect(right('Write in drafts')).not.toBeChecked();
  expect((await call('create_content', { type: 'post', title: 'No' })).error.code).toBe('refused');
  await press(page, 'Disconnect');
  await notice(page).toBeVisible();
  await expect(page.getByText('Nothing is connected yet.')).toBeVisible();
  expect(await call('get_site', {})).toBe(401);
});

test('an AI tool uploads and describes a picture, and a person takes that back', async ({ page, browserName, request, baseURL }) => {
  await join(page, browserName, 'author', 'Pia Pictures');
  const call = await connect(page, request, baseURL, 'Photo Helper', ['Upload pictures']);
  const { picture } = await call('upload_picture', { name: 'oven.png', file: photo('oven').buffer.toString('base64') });
  await page.goto(`/dashboard/media/${picture.id}`);
  const main = page.getByRole('main');
  await expect(main).toContainText('Photo Helper, for Pia Pictures');
  const description = page.getByRole('textbox', { name: 'Description' });
  await expect(description).toHaveValue('');

  // It shows up by itself while the page is open.
  await call('change_picture', { id: picture.id, version: picture.version, description: 'An old oven' });
  await expect(description).toHaveValue('An old oven');
  await expect(main).toContainText('wrote what describes this picture.');
  await check(page, 'picture-by-ai');
  await page.getByRole('button', { name: 'Undo', exact: true }).click();
  await notice(page).toContainText('It’s taken back.');
  await expect(description).toHaveValue('');
  await expect(main).not.toContainText('wrote what describes this picture.');

  expect((await call('trash_picture', { id: picture.id })).error.code).toBe('refused');
  await page.goto('/dashboard/settings/connections');
  await expect(page.getByText('reads, writes drafts, uploads pictures')).toBeVisible();
});

test('a false tool shows where it really is, and saying no sends that back', async ({ page, problems, browserName, request, baseURL }) => {
  await join(page, browserName, 'editor', 'Kari Writer');
  await page.goto((await ask(request, baseURL, 'Claude Code', 'http://localhost:3118/callback')).address);
  await expect(page.getByRole('alert')).toContainText('A program on your computer uses that name.');
  const tool = await ask(request, baseURL, 'Claude', EVIL);
  await page.goto(tool.address);
  const asked = page.url();
  await expect(page.getByRole('alert')).toContainText('This may not be Claude');
  await expect(page.getByRole('alert')).toContainText('evil.example');
  await check(page, 'connect-false');
  const said = await answered(page, EVIL, () => press(page, 'Don’t connect'));
  expect([said.get('error'), said.get('code')]).toEqual(['access_denied', null]);
  // The answer was given, so the page that asked is over.
  forgetLostRequests(problems);
  const again = await page.context().newPage();
  await again.goto(asked);
  await heading(again, 'This can’t be connected');
  await check(again, 'connect-over');
});

test('the keyboard is enough, after showing again who it is', async ({ page, problems, browserName, request, baseURL }) => {
  const { email } = await join(page, browserName, 'editor', 'Kari Writer');
  anHourLater(email);
  const tool = await ask(request, baseURL, 'Shed Helper', EVIL);
  await page.setViewportSize(PHONE);
  await page.goto(tool.address);
  await heading(page, 'Is it still you?');
  await page.getByRole('button', { name: /passkey/i }).first().focus();
  await page.keyboard.press('Enter');
  await heading(page, 'Connect an AI tool?');
  // Safari's Tab key goes past buttons unless its settings say otherwise, so each is focused by itself.
  await page.getByRole('switch', { name: 'Move to the trash' }).focus();
  await page.keyboard.press('Space');
  await expect(page.getByRole('switch', { name: 'Move to the trash' })).toBeChecked();
  await page.getByRole('button', { name: 'Connect', exact: true }).focus();
  const said = await answered(page, EVIL, () => page.keyboard.press('Enter'));
  expect(said.get('code')).toBeTruthy();
  forgetLostRequests(problems);
});

test('everything works without scripts', async ({ page, browserName, browser, request, baseURL }) => {
  await join(page, browserName, 'editor', 'Kari Writer');
  const context = await browser.newContext({ javaScriptEnabled: false, storageState: await page.context().storageState(), baseURL });
  const plain = await context.newPage();
  const { back, stop } = await listening();
  const tool = await ask(request, baseURL, 'Shed Helper', back);
  await plain.goto(tool.address);
  await plain.getByRole('switch', { name: 'Move to the trash' }).check();
  const said = await answered(plain, back, () => press(plain, 'Connect'));
  await heading(plain, 'Back in the tool');
  stop();
  await use(request, tool, back, said.get('code'));
  await plain.goto('/dashboard/settings/connections');
  await expect(plain.getByRole('button', { name: 'Copy' })).toBeHidden();
  await plain.locator('summary').getByText('Gemini').click();
  await expect(plain.getByText('Add a custom app')).toBeVisible();
  await press(plain, 'Disconnect Shed Helper');
  await expect(plain.getByText('Nothing is connected yet.')).toBeVisible();
  await context.close();
});
