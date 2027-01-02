// The page Plugins. A site changes one plugin at a time, so each browser has a site of its own, and one test after another.
import { readFileSync } from 'node:fs';
import { api, build, element, go, on } from './building.js';
import { photo } from './pictures.js';
import { pack } from './plugin.js';
import { designPort } from './servers.js';
import { alsoNorwegian, anHourLater, check, choosesFiles, expect, forgetLostRequests, heading, join, notice, PHONE, press, somebody, test } from './support.js';

const about = (browserName) => ({
  slug: `opening-hours-${browserName}`,
  name: `Opening hours for ${browserName}`,
  description: 'Shows when you’re open, and who to call.',
});

test.describe.configure({ mode: 'serial' });
test.use({ baseURL: async ({}, use, info) => use(`http://localhost:${designPort(info)}`) });

test('a plugin is looked at, approved, updated and removed', async ({ page, browserName }, info) => {
  test.setTimeout(180_000);
  const { email } = await join(page, browserName, 'administrator', 'Kari Owner', designPort(info));
  const plugin = about(browserName);
  const send = async (more) => {
    await page.getByLabel('The file of the plugin').setInputFiles(pack({ ...plugin, ...more }));
    await page.getByRole('button', { name: 'See what it wants to do' }).last().click();
  };
  const section = page.getByRole('region', { name: plugin.name });

  await page.goto('/dashboard');
  await page.getByRole('link', { name: 'Plugins' }).click();
  await heading(page, 'Plugins');
  await page.getByLabel('The file of the plugin').setInputFiles({ name: 'a.tar.gz', mimeType: 'application/gzip', buffer: Buffer.from('nothing') });
  await page.getByRole('button', { name: 'See what it wants to do' }).last().click();
  await notice(page).toContainText('This isn’t a plugin.');

  const hooks = { save_post: { function: 'title' } };
  await send({ version: '1.0.0', permissions: ['read-published:post', 'read-users'], hooks });
  await heading(page, `Install ${plugin.name}?`);
  const may = page.getByRole('region', { name: 'What it wants to do' }).getByRole('listitem');
  await expect(may).toHaveCount(3);
  await expect(may.first()).toContainText('This is about people');
  await expect(may.last()).toContainText('Hear when something is saved');
  await check(page, 'plugin-review');
  await page.setViewportSize({ width: 1280, height: 800 });
  await press(page, 'Approve and install');
  await expect(section).toContainText('Version 1.0.0', { timeout: 30_000 });
  await expect(section.getByRole('heading', { level: 2 })).toContainText('On');
  await check(page, 'plugins');
  await page.setViewportSize({ width: 1280, height: 800 });

  await section.getByRole('button', { name: 'Turn off' }).click();
  await notice(page).toContainText(`${plugin.name} is off.`);
  await section.getByRole('button', { name: 'Turn on' }).click();
  await expect(section.getByRole('button', { name: 'Turn off' })).toBeVisible({ timeout: 30_000 });

  await send({ version: '2.0.0', permissions: ['read-published:post', 'read-published:page', 'read-users'], hooks });
  await heading(page, `Use ${plugin.name} 2.0.0?`);
  await expect(may.first()).toContainText('Pages New');
  await press(page, 'Approve and update');
  await expect(section).toContainText('Version 2.0.0', { timeout: 30_000 });

  // Removing takes more than a click: opening it, and saying who you are.
  await expect(section.getByRole('button', { name: /^Remove/ })).toBeHidden();
  await section.getByText('Remove', { exact: true }).click();
  anHourLater(email, designPort(info));
  await section.getByRole('button', { name: /^Remove/ }).click();
  await expect(page).toHaveURL(/\/dashboard\/confirm/);
  await page.getByRole('button', { name: /passkey/ }).first().click();
  await heading(page, 'Plugins');
  await section.getByText('Remove', { exact: true }).click();
  await section.getByRole('button', { name: /^Remove/ }).click();
  await expect(page.getByRole('region', { name: 'Removed' })).toContainText(plugin.name);
  await expect(section).toHaveCount(0);
});

test('every click on the page Plugins works without scripts', async ({ page, browser, browserName, baseURL }, info) => {
  test.setTimeout(120_000);
  await join(page, browserName, 'administrator', 'Kari Owner', designPort(info));
  const context = await browser.newContext({ baseURL, javaScriptEnabled: false, storageState: await page.context().storageState() });
  const plain = await context.newPage();
  const plugin = { slug: `plain-${browserName}`, name: `Plain ${browserName}`, description: 'Does nothing.', version: '1.0.0' };
  await plain.goto('/dashboard/plugins');
  await plain.getByLabel('The file of the plugin').setInputFiles(pack(plugin));
  await plain.getByRole('button', { name: 'See what it wants to do' }).last().click();
  await heading(plain, `Install ${plugin.name}?`);
  await plain.getByRole('button', { name: 'Approve and install' }).click();
  // The page asks again by itself while it's under way.
  const section = plain.getByRole('region', { name: plugin.name });
  await expect(section.getByRole('button', { name: 'Turn off' })).toBeVisible({ timeout: 30_000 });
  await section.getByRole('button', { name: 'Turn off' }).click();
  await expect(section.getByRole('button', { name: 'Turn on' })).toBeVisible();
  await section.getByText('Remove', { exact: true }).click();
  await section.getByRole('button', { name: /^Remove/ }).click();
  const removed = plain.getByRole('region', { name: 'Removed' });
  await expect(removed).toContainText(plugin.name);
  await context.close();
});

/** Everything that can be done to a plugin, by somebody who only has `use(what)`. Before each, `look` sees what is there. */
async function fromFirstToLast(page, plugin, use, choose, look = () => {}) {
  const send = async (version) => {
    await choose(page.getByLabel('The file of the plugin'), pack({ ...plugin, version }));
    await use(page.getByRole('button', { name: 'See what it wants to do' }).last());
  };
  const section = page.getByRole('region', { name: plugin.name });
  await page.goto('/dashboard/plugins');
  await send('1.0.0');
  await heading(page, `Install ${plugin.name}?`);
  await look();
  await use(page.getByRole('button', { name: 'Approve and install' }));
  await expect(section).toContainText('Version 1.0.0', { timeout: 30_000 });
  await use(section.getByRole('button', { name: 'Turn off' }));
  await notice(page).toContainText(`${plugin.name} is off.`);
  await look();
  await use(section.getByRole('button', { name: 'Turn on' }));
  await expect(section.getByRole('button', { name: 'Turn off' })).toBeVisible({ timeout: 30_000 });
  await send('2.0.0');
  await heading(page, `Use ${plugin.name} 2.0.0?`);
  await use(page.getByRole('button', { name: 'Approve and update' }));
  await expect(section).toContainText('Version 2.0.0', { timeout: 30_000 });
  await use(section.getByRole('button', { name: 'Go back to 1.0.0' }));
  await expect(section).toContainText('Version 1.0.0', { timeout: 30_000 });
  await use(section.locator('summary').filter({ hasText: 'Remove' }));
  await look();
  await use(section.getByRole('button', { name: /^Remove/ }));
  const removed = page.getByRole('region', { name: 'Removed' }).locator('.plugin-new').filter({ hasText: plugin.name });
  await expect(removed).toHaveCount(1);
  await use(removed.getByRole('button', { name: 'Bring back' }));
  await expect(section.getByRole('button', { name: 'Turn off' })).toBeVisible({ timeout: 30_000 });
  await use(section.locator('summary').filter({ hasText: 'Remove' }));
  await use(section.getByRole('button', { name: /^Remove/ }));
  await expect(removed).toHaveCount(1);
}

test('a plugin comes and goes with a finger on a phone', async ({ page, browser, browserName, baseURL }, info) => {
  test.setTimeout(240_000);
  await join(page, browserName, 'administrator', 'Kari Owner', designPort(info));
  const context = await browser.newContext({ baseURL, viewport: PHONE, hasTouch: true, reducedMotion: 'reduce', storageState: await page.context().storageState() });
  const phone = await context.newPage();
  const plugin = { slug: `phone-${browserName}`, name: `Phone ${browserName}`, description: 'With a name and a text that go over more than one line on a phone.' };
  let looks = 0;
  const look = () => check(phone, `plugins-phone-${(looks += 1)}`, { widths: [PHONE.width] });
  await fromFirstToLast(phone, plugin, (what) => what.tap(), (field, file) => field.setInputFiles(file), look);
  await context.close();
});

test('a plugin comes and goes with the keyboard alone', async ({ page, browserName }, info) => {
  test.setTimeout(240_000);
  await join(page, browserName, 'administrator', 'Kari Owner', designPort(info));
  await choosesFiles(page);
  // As people go from one to the next. On a Mac, WebKit leaves links and buttons out without the other key.
  const next = browserName === 'webkit' && process.platform === 'darwin' ? 'Alt+Tab' : 'Tab';
  const reach = async (what) => {
    await expect(what).toBeVisible();
    for (let turn = 0; turn < 150; turn += 1) {
      if (await what.evaluate((element) => element === document.activeElement)) {
        // Whoever can't point must see where they are.
        expect(await what.evaluate((element) => element.matches(':focus-visible') && element.getBoundingClientRect().bottom > 0 && element.getBoundingClientRect().top < innerHeight)).toBe(true);
        return;
      }
      await page.keyboard.press(next);
    }
    throw new Error(`nobody gets to ${what} with the keyboard`);
  };
  const use = async (what) => {
    await reach(what);
    await page.keyboard.press('Enter');
  };
  const choose = async (field, file) => {
    await reach(field);
    const [chooser] = await Promise.all([page.waitForEvent('filechooser'), page.keyboard.press('Space')]);
    await chooser.setFiles(file);
  };
  const plugin = { slug: `keys-${browserName}`, name: `Keys ${browserName}`, description: 'Does nothing.' };
  await fromFirstToLast(page, plugin, use, choose);
});

// What is moved in a page is taken out of it for a moment, and then the browser forgets the key or the button that is down.
test('a key and a mouse that are held down count, also when something comes above it meanwhile', async ({ page, browserName }, info) => {
  await join(page, browserName, 'administrator', 'Kari Owner', designPort(info));
  await choosesFiles(page);
  // As when somebody else installs a plugin.
  let others = '';
  await page.route('**/dashboard/plugins', async (route) => {
    if (!route.request().headers()['x-by-itself']) return route.continue();
    const response = await route.fetch();
    return route.fulfill({ response, body: (await response.text()).replace('<section class="group', `${others}<section class="group`) });
  });
  const renew = () => page.evaluate(async () => (await import('/dashboard/refresh.js')).refresh());
  await page.goto('/dashboard/plugins');
  const field = page.getByLabel('The file of the plugin');
  await field.focus();
  const holds = [
    [() => page.keyboard.down('Space'), () => page.keyboard.up('Space')],
    [async () => { await field.hover(); await page.mouse.down(); }, async () => { await field.hover(); await page.mouse.up(); }],
  ];
  for (const [index, [press, release]] of holds.entries()) {
    await press();
    // On a Mac, Safari gives nothing the focus that is clicked on.
    const hasFocus = await field.evaluate((element) => element === document.activeElement);
    others += `<section class="group plugin" data-key="plugin-held-${index}" aria-label="Held ${index}"><h2>Held</h2></section>`;
    const renewed = renew();
    // It comes while a key is down, and waits for a button of the mouse.
    if (!index) await renewed;
    expect(await field.evaluate((element) => element === document.activeElement)).toBe(hasFocus);
    await Promise.all([page.waitForEvent('filechooser', { timeout: 15_000 }), release()]);
    await renewed;
    await expect(page.getByRole('region', { name: `Held ${index}` })).toBeVisible();
  }
  await field.focus();
  others = '';
  await renew();
  await expect(page.getByRole('region', { name: /^Held/ })).toHaveCount(0);
  await expect(field).toBeFocused();
  await page.unrouteAll({ behavior: 'wait' });
});

test('a plugin gets its settings, sends an invitation and says how much it keeps', async ({ page, browser, browserName, baseURL }, info) => {
  test.setTimeout(180_000);
  await join(page, browserName, 'administrator', 'Kari Owner', designPort(info));
  // The settings of our own one for emails, and a table.
  const ours = JSON.parse(readFileSync(new URL('../../../../plugins/email/plugin.json', import.meta.url)));
  const tables = { letters: { columns: { to: { kind: 'text', person: true } } } };
  const plugin = { ...ours, slug: `letters-${browserName}`, name: `Letters ${browserName}`, componentor: '0.1.0', tables };
  await page.goto('/dashboard/plugins');
  await page.getByLabel('The file of the plugin').setInputFiles(pack(plugin, ['accepted']));
  await page.getByRole('button', { name: 'See what it wants to do' }).last().click();
  await expect(page.getByRole('region', { name: 'What it wants to do' })).toContainText('Speak with a mail server that you type in its settings');
  await press(page, 'Approve and install');
  const section = page.getByRole('region', { name: plugin.name });
  await expect(section).toContainText('It needs its settings first', { timeout: 30_000 });
  await check(page, 'plugins-needs-settings');
  await section.getByRole('link', { name: 'Settings' }).click();
  await heading(page, `Settings for ${plugin.name}`);

  // What belongs to the other supplier is only seen when that one is chosen, also without scripts.
  const plain = await (await browser.newContext({ baseURL, javaScriptEnabled: false, storageState: await page.context().storageState() })).newPage();
  await plain.goto(page.url());
  for (const one of [page, plain]) {
    await expect(one.getByLabel('Password')).toBeVisible();
    await expect(one.getByLabel('API key', { exact: true })).toBeHidden();
    await one.getByLabel('SendGrid').check();
    await expect(one.getByLabel('Password')).toBeHidden();
    await expect(one.getByLabel('API key', { exact: true })).toBeVisible();
    await one.getByLabel('A mail server (SMTP)').check();
  }
  await check(page, 'plugin-settings');
  await plain.getByLabel('Mail server', { exact: true }).fill('localhost');
  await plain.getByRole('button', { name: 'Save' }).first().click();
  await expect(plain.getByLabel('Send from this address')).toHaveAccessibleDescription(/This is needed/);
  await expect(plain.getByLabel('Mail server', { exact: true })).toHaveAccessibleDescription(/Whoever runs the server can allow it/);
  await plain.context().close();

  await page.getByLabel('Send from this address').fill('post@example.com');
  await page.getByLabel('Mail server', { exact: true }).fill('mail.example.com');
  await page.getByLabel('Password').fill('a secret');
  await page.getByRole('button', { name: 'Save' }).first().click();
  await notice(page).toContainText('The settings are saved.');
  await expect(page.getByLabel('Password')).toHaveValue('');
  await expect(page.getByLabel('Password')).toHaveAccessibleDescription(/only sent to mail.example.com/);
  await check(page, 'plugin-settings-saved');
  await press(page, 'Send a test');
  await notice(page).toContainText('The email is sent.');

  await page.goto('/dashboard/users/invite');
  await expect(page.getByLabel('Send it by email')).toBeChecked();
  await check(page, 'invite-by-email');
  const guest = somebody();
  await page.getByLabel(/email address/i).fill(guest);
  await page.getByRole('radio', { name: /^Author/ }).check();
  await press(page, 'Make the link');
  await expect(page.locator('.notice').first()).toContainText(guest);

  // The other tests have a site that sends nothing.
  await page.goto('/dashboard/plugins');
  await section.getByText('Remove', { exact: true }).click();
  await expect(section.getByRole('link', { name: 'Get a copy' })).toBeVisible();
  await section.getByRole('button', { name: /^Remove/ }).click();
  await expect(section).toHaveCount(0);
});

test('a plugin with a long name for its page still fits the menu, and all of the name can be read', async ({ page, browserName }, info) => {
  test.setTimeout(120_000);
  await join(page, browserName, 'administrator', 'Kari Owner', designPort(info));
  const name = { en: 'Emails that never arrived, and why they did not', nb: 'Donaudampfschifffahrtselektrizitätenhauptbetriebswerkbauunterbeamtengesellschaft' };
  const pages = [{ key: 'list', icon: 'mail', function: 'title', name }];
  const plugin = { slug: `long-${browserName}`, name: `Long ${browserName}`, description: 'Has a page with a long name.', version: '1.0.0', pages };
  await page.goto('/dashboard/plugins');
  await page.getByLabel('The file of the plugin').setInputFiles(pack(plugin));
  await page.getByRole('button', { name: 'See what it wants to do' }).last().click();
  await press(page, 'Approve and install');
  const section = page.getByRole('region', { name: plugin.name });
  await expect(section.getByRole('button', { name: 'Turn off' })).toBeVisible({ timeout: 30_000 });

  /** Every row stays in the menu, and no name is cut off. */
  const fits = async (menu, words) => {
    const link = menu.getByRole('link', { name: words, exact: true });
    await expect(link).toBeVisible();
    await expect(link.locator('span')).toHaveText(words);
    const wrong = await menu.evaluate((nav) => {
      const { paddingInlineEnd } = getComputedStyle(nav);
      const { left, right } = nav.getBoundingClientRect();
      return [...nav.querySelectorAll('li a')].filter((row) => {
        const [box, span] = [row.getBoundingClientRect(), row.querySelector('span')];
        const text = document.createRange();
        text.selectNodeContents(span);
        const letters = text.getBoundingClientRect();
        return box.left < left || box.right > right - parseFloat(paddingInlineEnd) + 0.5 || letters.right > box.right + 0.5 || letters.bottom > box.bottom + 0.5 || span.scrollWidth > span.clientWidth + 1;
      }).map((row) => row.textContent);
    });
    expect(wrong).toEqual([]);
  };
  for (const [language, words] of Object.entries(name)) {
    if (language === 'nb') {
      await page.goto('/dashboard/profile');
      await page.getByText('Norsk bokmål', { exact: true }).click();
      await page.locator('section', { has: page.locator('#look') }).getByRole('button').click();
      await heading(page, 'Profilen din');
    }
    await page.setViewportSize({ width: 1280, height: 800 });
    await page.goto('/dashboard');
    await fits(page.locator('.app-body > .side'), words);
    await check(page, `menu-long-name-${language}`, { widths: [1280, 800] });
    // With room for the icons only, the name comes beside the one that somebody points at.
    await page.setViewportSize({ width: 800, height: 800 });
    const link = page.locator('.app-body > .side').getByRole('link', { name: words, exact: true });
    await link.hover();
    await expect(link.locator('span')).toHaveCSS('opacity', '1');
    const label = await link.locator('span').evaluate((span) => ({ isWhole: span.scrollWidth <= span.clientWidth + 1, right: span.getBoundingClientRect().right, width: span.offsetWidth }));
    expect(label.isWhole && label.right <= 800 && label.width > 150, JSON.stringify(label)).toBe(true);
    await page.setViewportSize(PHONE);
    await page.locator('.topbar-menu').click();
    await fits(page.locator('.drawer .side'), words);
    await check(page, `menu-long-name-phone-${language}`, { widths: [PHONE.width] });
  }
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/dashboard/plugins');
  await section.getByText('Fjern', { exact: true }).click();
  await section.getByRole('button', { name: /^Fjern/ }).click();
  await expect(section).toHaveCount(0);
});

test('the builder says which plugin stopped a page, and why', async ({ page, browserName }, info) => {
  await build(page, browserName, { port: designPort(info) });
  const plugins = [{ name: 'Guard', why: 'It has no picture.' }, { name: 'Sleeper', why: null }];
  const error = { code: 'stopped', message: 'plugins said no', plugins };
  await page.route('**/publish', (route) => route.fulfill({ status: 422, json: { error } }));
  await press(page, 'Publish');
  const said = page.locator('c-toasts');
  await expect(said).toContainText('The plugin “Guard” says no: It has no picture.');
  await expect(said).toContainText('Sleeper');
  await expect(page.getByRole('button', { name: 'Publish', exact: true })).toBeEnabled();
});

/** Every way to put a form on a Norwegian page gives a Norwegian form, also to somebody whose dashboard is English. */
async function beginsInNorwegian(page, port) {
  alsoNorwegian(port);
  const root = [element('section', {}, [element('heading', { text: 'Spør oss', level: 1 })])];
  const { id } = await api(page, 'POST', '/content/page', { title: 'Spør oss', language: 'nb', slug: `spor-${crypto.randomUUID()}`, content: { root } });
  await go(page, id);
  const it = on(page, id);
  const names = ['Navnet ditt', 'E-post', 'Hva gjelder det?'];
  const title = it.canvas.getByRole('heading', { name: 'Spør oss' });
  // With a click. It's the one that is chosen then.
  await title.click();
  await it.tile('Form').click();
  await expect(it.canvas.locator('.forms--form .forms--question')).toContainText(names);
  await expect(it.panel.getByRole('textbox', { name: 'Name of the form' })).toHaveValue('Kontakt');
  // With the mouse.
  await it.drag(it.tile('Dropdown'), title, { y: 0.9 });
  await expect(it.canvas.getByText('Hvilken størrelse?')).toBeVisible();
  await expect(it.canvas.locator('option')).toContainText(['Liten', 'Middels', 'Stor']);
  await it.saved();
  // In the code. Its lines are as far in as the one that it's written on.
  await page.getByRole('button', { name: 'Code', exact: true }).click();
  const end = (await it.code.inputValue()).lastIndexOf('\n</section>');
  await it.code.evaluate((input, at) => {
    input.focus();
    input.setSelectionRange(at, at);
  }, end);
  await page.keyboard.press('Enter');
  await page.keyboard.type('<forms:sev');
  await expect(page.getByRole('option').first()).toContainText('forms:several');
  await page.keyboard.press('Enter');
  await expect(it.code).toHaveValue(/\n {2}<forms:several label="Hvor fant du oss\?">\n {4}<forms:check>I butikken<\/forms:check>\n {4}<forms:check>På nettet<\/forms:check>\n {2}<\/forms:several>\n<\/section>/);
  await expect(it.canvas.getByText('Hvor fant du oss?')).toBeVisible();
  await it.saved();
  await check(page, 'builder-form-nb', { widths: [1440] });
}

test('a form is put on a page, a visitor answers, and the answers are in the dashboard', async ({ page, browser, browserName, baseURL }, info) => {
  test.setTimeout(240_000);
  const port = designPort(info);
  await join(page, browserName, 'administrator', 'Kari Owner', port);
  await page.goto('/dashboard/plugins');
  // It comes with the program, so there's no file to choose.
  await expect(page.getByRole('region', { name: 'Comes with Componentor' })).toContainText('Forms for your pages');
  await check(page, 'plugins-ours');
  await page.getByRole('button', { name: 'Install Forms' }).click();
  await heading(page, 'Install Forms?');
  await expect(page.getByRole('main')).toContainText('8 elements for your pages');
  await expect(page.getByRole('main')).not.toContainText('We don’t know who made this');
  await check(page, 'plugin-review-forms');
  await press(page, 'Approve and install');
  const section = page.getByRole('region', { name: 'Forms' });
  await expect(section.getByRole('button', { name: 'Turn off' })).toBeVisible({ timeout: 30_000 });
  await check(page, 'plugins-forms');
  await page.setViewportSize({ width: 1280, height: 800 });

  // It comes with its questions, and those can be written in the panel.
  const root = [element('section', {}, [element('heading', { text: 'Ask us', level: 1 })])];
  const { id } = await api(page, 'POST', '/content/page', { title: 'Ask us', slug: `ask-${crypto.randomUUID()}`, content: { root } });
  await go(page, id);
  const builder = on(page, id);
  await builder.canvas.getByRole('heading', { name: 'Ask us' }).click();
  const tiles = builder.tile('Form').locator('xpath=..').getByRole('button');
  await expect(tiles).toHaveText(['Form', 'Question', 'One of several', 'Any of several', 'Choice', 'Checkbox', 'Dropdown', 'Line in the dropdown']);
  await builder.tile('Form').click();
  const form = builder.canvas.locator('form, .forms--form').first();
  await expect(form).toBeVisible();
  const first = form.locator('.forms--question').first();
  await first.click();
  await builder.panel.getByLabel('Question', { exact: true }).fill('What may we call you?');
  await expect(first).toContainText('What may we call you?');
  await builder.panel.getByLabel('Hint in the field', { exact: true }).fill('Your first name is enough');
  await expect(first.locator('input')).toHaveAttribute('placeholder', 'Your first name is enough');
  await builder.saved();
  await check(page, 'builder-form', { widths: [1440] });
  await press(page, 'Publish');
  await expect(page.locator('c-toasts')).toContainText(/published/i);

  await beginsInNorwegian(page, port);

  // A visitor has no scripts.
  const entry = await api(page, 'GET', `/entries/${builder.id}`);
  const { slug } = entry;
  const all = (elements) => elements.flatMap((one) => [one, ...all(one.slots?.default ?? [])]);
  const holder = all(entry.content.root).find((one) => one.type === 'forms/form');
  // Only what says something new is of the new version.
  expect(all([holder]).filter((one) => one.type === 'forms/question').map((one) => one.version)).toEqual([2, 1, 1]);
  const sizes = ['Small', 'Large'].map((text) => ({ type: 'forms/dropdown-option', props: { text } }));
  const block = { type: 'forms/dropdown', props: { label: 'Which size?', begins: 'first' }, slots: { default: sizes } };
  const changed = await api(page, 'POST', `/entries/${builder.id}/edits`, { version: entry.version, edits: [{ do: 'insert', block, at: { end_of: holder.id } }] });
  expect(changed.error).toBeUndefined();
  await api(page, 'POST', `/entries/${builder.id}/publish`, { version: changed.entry.version });
  const visitor = await (await browser.newContext({ baseURL, javaScriptEnabled: false })).newPage();
  await visitor.goto(`/${slug}`);
  await expect(visitor.getByPlaceholder('Your first name is enough')).toBeVisible();
  await expect(visitor.getByLabel('Which size?')).toHaveValue('Small');
  await visitor.getByLabel('What may we call you?').fill('Bo Baker');
  await visitor.getByLabel('Email').fill('bo@example.com');
  await visitor.getByLabel('What is it about?').fill('Do you bake cakes?');
  await visitor.locator('form').getByRole('button').click();
  await heading(visitor, 'Thank you');
  await visitor.context().close();

  // Whatever an element says about its place, it stays below the header of the site.
  const looker = await (await browser.newContext({ baseURL })).newPage();
  await looker.goto(`/${slug}`);
  const covers = await looker.locator('.text > *, .forms--form').evaluateAll((all) => {
    const link = document.querySelector('header a');
    const { x, y, height } = link.getBoundingClientRect();
    return all.flatMap((one) => ['position: absolute; inset: 0; z-index: 9', 'position: absolute; top: -900px; left: 0; width: 3000px; height: 3000px', 'transform: translateY(-300px) scale(20)', 'margin-top: -900px'].filter((style) => {
      one.style.cssText = `${style}; background: red`;
      const at = document.elementFromPoint(x + 2, y + height / 2);
      one.style.cssText = '';
      return !link.contains(at);
    }));
  });
  expect(covers).toEqual([]);
  await looker.context().close();

  await page.goto('/dashboard');
  await page.getByRole('link', { name: 'Answers' }).click();
  await heading(page, 'Answers');
  await check(page, 'plugin-page');
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.getByRole('link', { name: 'bo@example.com' }).click();
  await expect(page.getByRole('main')).toContainText('Do you bake cakes?');
  await expect(page.getByRole('main')).toContainText('Small');
  await check(page, 'plugin-page-one');
  // On a phone now. Nobody hits Delete by mistake.
  const [button, link] = await Promise.all([page.getByRole('main').getByRole('button', { name: 'Delete' }), page.getByRole('link', { name: 'All answers' })].map((one) => one.boundingBox()));
  expect(link.y - button.y - button.height).toBeGreaterThanOrEqual(16);
  expect(link.height).toBeGreaterThanOrEqual(43.5);
  await page.setViewportSize({ width: 1280, height: 800 });

  // The page for personal data finds it, and deletes it when somebody has said yes.
  await page.goto('/dashboard/personal-data');
  await page.getByLabel(/email/i).fill('bo@example.com');
  await page.getByRole('main').getByRole('button').first().click();
  await expect(page.getByRole('main')).toContainText('Forms');
  await check(page, 'personal-data');
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.getByRole('main').getByRole('button', { name: /^Delete/ }).first().click();
  await page.getByRole('alertdialog').getByRole('button', { name: /^Delete/ }).click();
  await notice(page).toContainText('One thing is deleted.');
  await page.goto('/dashboard/plugins/forms/pages/answers');
  await expect(page.getByRole('main')).toContainText('Nobody has answered yet.');

  await page.goto('/dashboard/plugins');
  await section.getByText('Remove', { exact: true }).click();
  await expect(section).toContainText('Ask us');
  await section.getByRole('button', { name: /^Remove/ }).click();
  await expect(section).toHaveCount(0);
});

test('a product is written, gets its variations beside its fields, and a visitor sees it', async ({ page, browser, browserName, baseURL }, info) => {
  test.setTimeout(240_000);
  const port = designPort(info);
  await join(page, browserName, 'administrator', 'Kari Owner', port);
  await page.goto('/dashboard/plugins');
  await page.getByRole('button', { name: 'Install Shop' }).click();
  await heading(page, 'Install Shop?');
  await check(page, 'plugin-review-shop');
  await press(page, 'Approve and install');
  const section = page.getByRole('region', { name: 'Shop' });
  await expect(section.getByRole('button', { name: 'Turn off' })).toBeVisible({ timeout: 30_000 });

  // What it brings is together in the menu, under its own name.
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/dashboard');
  const menu = page.locator('.app-body > .side');
  await expect(menu.getByText('Shop', { exact: true })).toBeVisible();
  await menu.getByRole('link', { name: 'Home', exact: true }).click();
  await expect(page.getByRole('main')).toContainText('Turn on a way to pay');
  await check(page, 'shop-home');
  await page.setViewportSize({ width: 1280, height: 800 });
  await menu.getByRole('link', { name: 'Products', exact: true }).click();
  await page.getByRole('main').or(page.locator('.topbar')).getByRole('button', { name: 'New', exact: true }).first().click();
  // The site has two languages when the test of forms was here first.
  const english = page.getByRole('menuitem', { name: 'English' });
  await expect(english.or(page.locator('c-editor'))).toBeAttached();
  if (await english.count()) await english.click();

  await expect(page.locator('c-editor[data-ready]')).toBeAttached();
  await page.getByLabel('Title', { exact: true }).fill('Shirt');
  const tab = (name) => page.locator('.write-sections > details > summary', { hasText: new RegExp(`^\\s*${name}\\s*$`) });
  const panel = page.locator('#panel');
  const picture = page.getByRole('figure', { name: /^Main picture/ });
  await picture.getByLabel('Choose a file').setInputFiles(photo('shirt.png', { width: 600, height: 800 }));
  await expect(picture).toHaveAttribute('data-state', 'placed');
  await picture.getByRole('button', { name: 'No description' }).click();
  await picture.getByRole('textbox', { name: 'Description' }).fill('A blue shirt');
  await expect(page.getByLabel('Price', { exact: true }).first()).toBeVisible();
  await page.getByLabel('Kind of product').selectOption({ label: 'With variations, such as sizes' });
  // One is open at a time, and the keyboard opens them too.
  await tab('Attributes').focus();
  await page.keyboard.press('Enter');
  await expect(page.getByLabel('Kind of product')).toBeHidden();
  await page.getByRole('button', { name: 'Add an attribute' }).click();
  await page.getByLabel('Or a name of its own').fill('Size');
  await page.getByLabel('Choices, one on each line').fill('Small\nLarge');
  await page.getByLabel('Use it for variations').check();
  // The panel is about what is saved, and follows it by itself.
  await panel.getByRole('button', { name: 'Make every variation' }).click();
  await notice(page).toContainText('2 variations are in the draft.');
  await panel.getByLabel('Price').fill('249');
  await panel.getByRole('button', { name: 'Give all of them this price' }).click();
  await notice(page).toContainText('All variations have the price now');
  await tab('Variations').click();
  await expect(page.locator('.write-sections')).toContainText('Size: Large');
  await check(page, 'shop-product');
  await page.setViewportSize({ width: 1280, height: 800 });
  await press(page, 'Publish');
  await notice(page).toHaveText(/It’s published\./);

  // Nothing of the plugin's own runs in the browser of a visitor.
  const visitor = await (await browser.newContext({ baseURL, javaScriptEnabled: false })).newPage();
  await visitor.goto('/product/shirt');
  await expect(visitor.getByRole('main')).toContainText('249.00');
  await expect(visitor.getByRole('main').getByRole('listitem').filter({ hasText: 'Large' }).first()).toContainText('249.00');
  // Nobody can buy before somebody has turned on a way to pay.
  await expect(visitor.getByRole('button', { name: 'Put in the cart' })).toHaveCount(0);
  await visitor.context().close();
  const looker = await (await browser.newContext({ baseURL, reducedMotion: 'reduce' })).newPage();
  await looker.goto('/product/shirt');
  await check(looker, 'shop-visitor');
  await looker.context().close();

});

/** A product with one attribute, open to somebody who writes, and what its page and the plugin's panel have sent: a list that
 * grows, with `edits` when what is written is stored and `panel` when a button of the plugin is pressed. */
async function writesProduct(page, browserName, info, fields) {
  await join(page, browserName, 'administrator', 'Kari Owner', designPort(info));
  await page.goto('/dashboard');
  const { id } = await api(page, 'POST', '/content/product', { title: 'Cap', fields });
  await page.goto(`/dashboard/entries/${id}`);
  await expect(page.locator('c-editor[data-ready]')).toBeAttached();
  const sent = [];
  // A save has a number. The same one is sent again when the connection comes back while it's on its way, and the site does it once.
  const saves = new Set();
  page.on('response', (answer) => {
    if (answer.request().method() !== 'POST' || !answer.url().endsWith('/edits')) return;
    const { number } = answer.request().postDataJSON().save;
    if (!saves.has(number)) sent.push('edits');
    saves.add(number);
  });
  page.on('request', (request) => request.method() === 'POST' && request.url().endsWith('/panel') && sent.push('panel'));
  const section = (name) => page.locator('.write-sections > details > summary', { hasText: new RegExp(`^\\s*${name}\\s*$`) });
  return { id, sent, section, panel: page.locator('#panel') };
}
const SIZES = { product_type: 'variable', attributes: [{ name: 'Size', options: 'Small\nLarge' }] };

test('a button of a plugin is sent when what was written before it is stored', async ({ page, browserName }, info) => {
  const { id, sent, section, panel } = await writesProduct(page, browserName, info, SIZES);
  // What is written is on its way for as long as this says.
  let arrives;
  const hold = async () => {
    const held = new Promise((done) => { arrives = done; });
    const isSent = page.waitForRequest('**/edits');
    await page.route('**/edits', async (route) => {
      await held;
      await route.continue();
    });
    return isSent;
  };
  let isSent = hold();
  await section('Attributes').click();
  await page.getByRole('button', { name: /^Size/ }).first().click();
  await page.getByLabel('Use it for variations').check();
  await isSent;
  const make = panel.getByRole('button', { name: 'Make every variation' });
  await make.click();
  // It shows that it works, and a second press is no second one.
  await expect(make).toHaveAttribute('aria-busy', 'true');
  await expect(make.locator('svg')).toBeVisible();
  await make.click();
  expect(sent).toEqual([]);
  arrives();
  await notice(page).toContainText('2 variations are in the draft.');
  expect(sent).toEqual(['edits', 'panel']);
  expect((await api(page, 'GET', `/entries/${id}`)).fields.variations).toHaveLength(2);

  // The same goes for a number in the panel: it's sent as it was when it was pressed, and the plugin reads the newest product.
  await page.unroute('**/edits');
  await expect(page.locator('c-editor[data-ready]')).toBeAttached();
  await section('Inventory').click();
  await page.getByRole('switch', { name: 'Count how many there are', exact: true }).check();
  const many = panel.getByLabel('All variations without a number of their own');
  await many.fill('7');
  sent.length = 0;
  isSent = hold();
  await page.getByLabel('Title', { exact: true }).fill('Warm cap');
  await isSent;
  await panel.getByRole('button', { name: 'Save the number' }).first().click();
  await expect(panel.getByRole('button', { name: 'Save the number' }).first()).toHaveAttribute('aria-busy', 'true');
  expect(sent).toEqual([]);
  arrives();
  await expect.poll(() => sent).toEqual(['edits', 'panel']);
  await expect(page.locator('c-editor[data-ready]')).toBeAttached();
  await expect(many).toHaveValue('7');
  await expect(page.getByLabel('Title', { exact: true })).toHaveValue('Warm cap');
});

test('a button of a plugin is not sent when what was written before it can’t be stored', async ({ page, browserName, problems }, info) => {
  const { sent, section, panel } = await writesProduct(page, browserName, info, SIZES);
  const make = panel.getByRole('button', { name: 'Make every variation' });
  const said = page.locator('[data-notice="saving"]');
  await page.route('**/edits', (route) => route.abort());
  await section('Attributes').click();
  await page.getByRole('button', { name: /^Size/ }).first().click();
  await page.getByLabel('Use it for variations').check();
  await make.click();
  await expect(said).toBeVisible();
  await expect(make).not.toHaveAttribute('aria-busy');
  await expect(page.getByLabel('Use it for variations')).toBeChecked();
  expect(sent).toEqual([]);
  // Without a connection nothing is sent either, also when nothing was written.
  await page.unroute('**/edits');
  // The page finds the way back by itself.
  await expect(said).toBeHidden();
  await page.route('**/api/v1/entries/**', (route) => route.abort());
  await make.click();
  await expect(said).toBeVisible();
  await expect(make).not.toHaveAttribute('aria-busy');
  expect(sent).toEqual(['edits']);
  await page.unroute('**/api/v1/entries/**');
  await make.click();
  await notice(page).toContainText('2 variations are in the draft.');
  expect(sent).toEqual(['edits', 'panel']);
  forgetLostRequests(problems);
});

// On a screen that shows all of it, nothing can be scrolled to keep the button where it is.
for (const height of [3000, 800]) {
  test(`a button is not moved while somebody presses it, when what is above it comes and goes, on a screen of ${height}`, async ({ page, browserName, problems }, info) => {
    await page.setViewportSize({ width: 1280, height });
    const { panel } = await writesProduct(page, browserName, info, { ...SIZES, attributes: [{ ...SIZES.attributes[0], variation: true }] });
    const make = panel.getByRole('button', { name: 'Make every variation' });
    const said = page.locator('[data-notice="saving"]');
    const state = page.locator('[data-save]');
    // It comes while the button is held down.
    await make.hover();
    const { y } = await make.boundingBox();
    const top = async () => Math.abs((await make.boundingBox()).y - y);
    await page.route('**/edits', (route) => route.abort());
    await page.mouse.down();
    await page.getByLabel('Title', { exact: true }).evaluate((element) => {
      element.value = 'Warm cap';
      element.dispatchEvent(new Event('input', { bubbles: true }));
    });
    await expect(state).toHaveAttribute('data-save', /^(no-answer|offline)$/);
    expect(await top()).toBeLessThan(2);
    await expect(said).toHaveCount(0);
    // Whoever lets go somewhere else presses nothing.
    await page.mouse.move(2, y);
    await page.mouse.up();
    await expect(said).toBeVisible();
    if (height === 800) expect(await top()).toBeLessThan(2);

    // And it goes, when the site is there again.
    await make.hover();
    const { y: now } = await make.boundingBox();
    await page.mouse.down();
    await page.unroute('**/edits');
    await expect(state).toHaveAttribute('data-save', 'saved');
    expect(Math.abs((await make.boundingBox()).y - now)).toBeLessThan(2);
    await page.mouse.up();
    await notice(page).toContainText('2 variations are in the draft.');
    forgetLostRequests(problems);
  });
}

test('the shop is set up: where it sends to, what the taxes are, and how people pay', async ({ page, browserName }, info) => {
  test.setTimeout(180_000);
  await join(page, browserName, 'administrator', 'Kari Owner', designPort(info));
  const main = page.getByRole('main');
  const to = (name) => page.goto(`/dashboard/plugins/shop/pages/${name}`);
  // The owner's own pages, which the checkout leads to.
  await to('home');
  await expect(main).toContainText('Choose your pages about terms and returns');
  for (const title of ['Terms of sale', 'Returns']) {
    const made = await api(page, 'POST', '/content/page', { title, content: { root: [element('paragraph', { text: `Our ${title.toLowerCase()}.` })] } });
    await api(page, 'POST', `/entries/${made.id}/publish`, { version: made.version });
  }
  await page.goto('/dashboard/plugins/shop/settings');
  await page.getByLabel('Your terms of sale').selectOption({ label: 'Terms of sale' });
  await page.getByLabel('Your page about returns and the right to cancel').selectOption({ label: 'Returns' });
  await page.getByLabel('The shop charges VAT').check();
  await page.getByRole('button', { name: 'Save', exact: true }).first().click();
  await notice(page).toBeVisible();

  await to('shipping');
  await main.getByRole('link', { name: 'New zone' }).click();
  await main.getByLabel('Name', { exact: true }).fill('Norway');
  await main.getByLabel('Countries').fill('Norway');
  await main.getByRole('button', { name: 'Save the zone' }).click();
  // Whoever opens another page before the answer is there can lose what was sent.
  await notice(page).toBeVisible();
  await to('shipping');
  await main.getByRole('link', { name: 'Norway' }).click();
  await main.getByRole('link', { name: 'New way of sending' }).click();
  await main.getByLabel('Name', { exact: true }).fill('By post');
  await main.getByLabel(/^Price/).fill('99');
  await main.getByRole('button', { name: 'Save', exact: true }).click();
  // The form says "By post" too, as an example.
  await notice(page).toBeVisible();
  await expect(main).toContainText('By post');
  await check(page, 'shop-shipping');

  await to('taxes');
  await main.getByRole('button', { name: 'Fill in the usual rates' }).click();
  await notice(page).toBeVisible();
  await expect(main).toContainText('25');
  await check(page, 'shop-taxes');

  await to('coupons');
  await main.getByRole('link', { name: 'New coupon' }).click();
  await main.getByLabel('Code').fill('summer');
  await main.getByLabel(/^How much/).fill('10');
  await check(page, 'shop-coupon');
  await main.getByRole('button', { name: 'Save', exact: true }).click();
  await notice(page).toBeVisible();
  await to('coupons');
  await expect(main).toContainText('summer');

  await to('payments');
  await expect(main).toContainText('Nobody can buy anything yet.');
  await main.getByRole('button', { name: 'Turn it on' }).click();
  await expect(main).toContainText('Visitors can buy with the ways to pay that are on.');
  await check(page, 'shop-payments');
});

/** From the product to the receipt. `use` presses something, `choose` chooses one of several, and `write` types in a field. */
async function buys(page, { use, choose, write, look = async () => {} }) {
  const main = page.getByRole('main');
  await page.goto('/product/shirt');
  await choose(main.getByRole('radio', { name: /Large/ }));
  await use(main.getByRole('button', { name: 'Put in the cart' }));
  await expect(page).toHaveURL(/\/p\/shop\/cart/);
  await expect(main).toContainText('is in the cart');
  // Nothing here may run a script in the page: one of the visitors has them off, and then Firefox never answers.
  const picture = main.locator('.picture img');
  await expect(picture).toBeVisible();
  const file = await page.request.get(await picture.getAttribute('src'));
  expect([file.status(), file.headers()['content-type']]).toEqual([200, 'image/webp']);
  // What stands beside each other is as high. Firefox says 47.99997 of some.
  const fields = await main.locator('.shop--cart').locator('input:not([type=hidden]), button, .on').all();
  const heights = await Promise.all(fields.map(async (one) => Math.round((await one.boundingBox()).height)));
  expect(new Set(heights)).toEqual(new Set([48]));
  await write(main.getByRole('spinbutton', { name: 'How many: Shirt' }), '2');
  await use(main.getByRole('button', { name: /^Update how many/ }));
  await expect(main).toContainText('498.00');
  await write(main.getByLabel('Coupon'), 'Summer');
  await use(main.getByRole('button', { name: 'Use it' }));
  await expect(main).toContainText('49.80');
  await look('cart');
  await use(main.getByRole('link', { name: 'Go to the checkout' }));
  await expect(page).toHaveURL(/\/p\/shop\/checkout/);
  for (const [field, value] of [['Email', 'visitor@example.com'], ['First name', 'Vera'], ['Last name', 'Visitor'], ['Address', '1 Harbour Street'], ['Postcode', '0150'], ['City', 'Oslo']]) {
    await write(main.getByRole('textbox', { name: field, exact: true }).first(), value);
  }
  await choose(main.getByRole('radio', { name: /By post/ }));
  await choose(main.getByRole('radio', { name: /Pay on invoice/ }));
  await expect(main.getByRole('link', { name: 'Returns and the right to cancel' })).toHaveAttribute('href', '/returns');
  await expect(main.getByRole('link', { name: 'terms of sale' })).toHaveAttribute('href', '/terms-of-sale');
  await choose(main.getByRole('checkbox', { name: /I have read and agree to the/ }));
  await look('checkout');
  // 498 less 49.80, and 99 for the post.
  await expect(main).toContainText('547.20');
  await use(main.getByRole('button', { name: 'Order and pay' }));
  await expect(page).toHaveURL(/\/p\/shop\/order\?key=/);
  await expect(main).toContainText('Thank you for your order!');
  await expect(main).toContainText('547.20');
  await look('order');
}

test('a visitor buys without scripts', async ({ browser, baseURL }) => {
  const plain = await (await browser.newContext({ baseURL, javaScriptEnabled: false })).newPage();
  await buys(plain, { use: (what) => what.click(), choose: (what) => what.check(), write: (field, text) => field.fill(text) });
  // Whoever has the link sees the order, and nobody else.
  await plain.goto('/p/shop/order?key=made-up');
  await expect(plain.getByRole('main')).toContainText('There is no order here.');
  await plain.context().close();
});

test('a visitor buys with a finger on a phone', async ({ browser, baseURL }) => {
  test.setTimeout(120_000);
  const phone = await (await browser.newContext({ baseURL, viewport: PHONE, hasTouch: true, reducedMotion: 'reduce' })).newPage();
  await buys(phone, {
    use: (what) => what.tap(),
    choose: (what) => what.tap(),
    write: async (field, text) => { await field.tap(); await field.fill(text); },
    look: (name) => check(phone, `shop-phone-${name}`, { widths: [PHONE.width] }),
  });
  await phone.context().close();
});

test('a visitor buys with the keyboard alone', async ({ browser, browserName, baseURL }) => {
  test.setTimeout(120_000);
  const keys = await (await browser.newContext({ baseURL, reducedMotion: 'reduce' })).newPage();
  const next = browserName === 'webkit' && process.platform === 'darwin' ? 'Alt+Tab' : 'Tab';
  const isOn = (what) => what.evaluate((element) => element === document.activeElement);
  const reach = async (what) => {
    await expect(what).toBeVisible();
    for (let turn = 0; turn < 80; turn += 1) {
      if (await isOn(what)) return expect(await what.evaluate((element) => element.matches(':focus-visible'))).toBe(true);
      await keys.keyboard.press(next);
    }
    throw new Error(`nobody gets to ${what} with the keyboard`);
  };
  await buys(keys, {
    use: async (what) => { await reach(what); await keys.keyboard.press('Enter'); },
    // One stop for all that belong together, and the arrows inside.
    choose: async (what) => {
      const group = await what.getAttribute('name');
      const first = keys.locator(`input[name="${group}"]`);
      for (let turn = 0; turn < 80 && !(await first.evaluateAll((all) => all.includes(document.activeElement))); turn += 1) await keys.keyboard.press(next);
      for (let turn = 0; turn < 5 && !(await isOn(what)); turn += 1) await keys.keyboard.press('ArrowDown');
      if (!(await what.isChecked())) await keys.keyboard.press('Space');
      await expect(what).toBeChecked();
    },
    write: async (field, text) => { await reach(field); await keys.keyboard.press('ControlOrMeta+a'); await keys.keyboard.type(text); },
  });
  await keys.context().close();
});

test('the orders are in the dashboard, and one is paid, sent and paid back', async ({ page, browser, browserName, baseURL }, info) => {
  test.setTimeout(180_000);
  await join(page, browserName, 'administrator', 'Kari Owner', designPort(info));
  const main = page.getByRole('main');
  const looker = await (await browser.newContext({ baseURL, reducedMotion: 'reduce' })).newPage();
  await buys(looker, {
    use: (what) => what.click(), choose: (what) => what.check(), write: (field, text) => field.fill(text),
    look: (name) => check(looker, `shop-${name}`, { widths: [1440] }),
  });
  await page.goto('/dashboard/plugins/shop/pages/orders');
  await expect(main).toContainText('1004 Vera Visitor');
  await check(page, 'shop-orders');
  await page.setViewportSize({ width: 1280, height: 800 });
  // Several at once.
  await main.getByRole('checkbox', { name: /1001/ }).check();
  await main.getByRole('checkbox', { name: /1002/ }).check();
  await main.getByRole('button', { name: 'Mark as done' }).click();
  await notice(page).toBeVisible();
  await main.getByRole('link', { name: /1004/ }).first().click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Order 1004');
  await main.getByRole('button', { name: 'The money has come' }).click();
  await notice(page).toContainText('To be sent');
  await main.getByLabel('A new note').fill('Sent today');
  await main.getByLabel('Send it to the customer').check();
  await main.getByRole('button', { name: 'Add the note' }).click();
  await expect(main).toContainText('Sent today');
  await main.getByLabel(/^Amount/).fill('100');
  await main.getByRole('button', { name: 'Pay back', exact: true }).click();
  await notice(page).toContainText('It’s paid back.');
  await check(page, 'shop-order-in-the-dashboard');
  await looker.reload();
  await expect(looker.getByRole('main')).toContainText('100.00');
  await looker.context().close();
});

test('the shop is taken away', async ({ page, browserName }, info) => {
  await join(page, browserName, 'administrator', 'Kari Owner', designPort(info));
  const section = page.getByRole('region', { name: 'Shop' });
  await page.goto('/dashboard/plugins');
  await section.getByText('Remove', { exact: true }).click();
  await section.getByRole('button', { name: /^Remove/ }).click();
  await expect(section).toHaveCount(0);
});
