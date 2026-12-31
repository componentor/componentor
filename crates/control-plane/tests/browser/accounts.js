// What the tests of the sign-in and account pages share. The stand-ins let anyone say who they are.
import { createHmac, randomBytes, randomInt } from 'node:crypto';
import { DatabaseSync } from 'node:sqlite';
import { fileURLToPath } from 'node:url';
import { accessibilityProblems, expect, inEveryLook } from './support.js';

const port = Number(process.env.BROWSER_TEST_PORT ?? 18400);
/** The database of the server with the stand-ins. */
const databaseOf = (server) => fileURLToPath(new URL(`../../storage/app/browser-${server}.sqlite`, import.meta.url));
export const DATABASE = databaseOf(port);
/** The server with hosting has a database of its own. */
export const HOSTING_DATABASE = databaseOf(port + 3);
export const PHONE = { width: 390, height: 844 };
/** The first page of an account, and the one about how its owner gets in. */
export const OVERVIEW = 'Overview';
export const SECURITY = 'Sign-in and security';

/** For `test.use`: the server with the stand-ins, where each test is a visitor with an address of its own. */
export const ACCOUNTS = {
  baseURL: `http://localhost:${port + 1}`,
  standIns: `http://127.0.0.1:${port + 2}`,
  extraHTTPHeaders: async ({}, use) => {
    await use({ 'x-forwarded-for': `10.${randomInt(256)}.${randomInt(256)}.${randomInt(1, 255)}` });
  },
};

export const heading = (page, name) => expect(page.getByRole('heading', { level: 1 })).toHaveText(name);
export const status = (page) => expect(page.getByRole('status'));
export const press = (page, name) => page.getByRole('button', { name, exact: true }).click();
/** The menu: beside the page, or behind a button where there's no room for it. */
export async function menu(page) {
  // Not by looking for the button: a page that is still loading its styles shows it everywhere.
  if (page.viewportSize().width > 640) return page.getByRole('navigation', { name: 'Menu', exact: true });
  await page.getByRole('button', { name: 'Open the menu' }).click();
  return page.getByRole('dialog', { name: 'Menu' });
}
/** Go to a place in the menu. */
export async function goTo(page, place, title = place) {
  await (await menu(page)).getByRole('link', { name: place, exact: true }).click();
  await heading(page, title);
}
/** The person at the bottom of the menu, with what is behind their name. */
export async function me(page) {
  await (await menu(page)).getByRole('button', { name: /Anna? Example/ }).click();
}
/** Something behind their name. It's in a menu once the script has started, and otherwise a plain button or link. */
export const mine = (page, name) =>
  page.locator('.menu:popover-open').locator('a, button').filter({ hasText: new RegExp(`^${name}$`) });
/** Wait until it's done: opening another page at once can cancel it, and then they're still signed in. */
export async function signOut(page) {
  // The page itself has the button too when it's about signing in, or when the account is blocked.
  const here = page.getByRole('main').getByRole('button', { name: 'Sign out', exact: true });
  if (await here.count()) {
    await here.click();
  } else {
    await me(page);
    await mine(page, 'Sign out').click();
  }
  await heading(page, 'Sign in');
}
export const somebody = () => `${randomBytes(8).toString('hex')}@example.com`;

/** On the page of a stand-in: say who you are. */
export async function approve(page, provider, email, { verified = true, hide = false } = {}) {
  await heading(page, `Stand-in for ${provider.toLowerCase()}`);
  await page.getByLabel('Name').fill('Ann Example');
  await page.getByLabel('Email address').fill(email);
  if (!verified) await page.getByLabel('Verified').uncheck();
  if (hide) await page.getByLabel('Hide my address').check();
  // On a busy machine, Firefox now and then ignores a press on this page right after it opens. The page
  // isn't ours, so pressing again hides nothing.
  await expect(async () => {
    await page.getByRole('button', { name: 'Continue', exact: true }).click({ timeout: 5_000 });
    await page.waitForURL((url) => !url.pathname.endsWith('/authorize'), { timeout: 5_000 });
  }).toPass();
}

/** Sign in as people do. */
export async function signIn(page, provider, email, options) {
  await page.goto('/sign-in');
  await press(page, `Continue with ${provider}`);
  await approve(page, provider, email, options);
}

/** Send a form as this browser would, with its cookies, but without drawing the pages. */
export async function send(page, path, form, options) {
  return page.request.post(path, { form, headers: { 'sec-fetch-site': 'same-origin' }, ...options });
}

/** The address that a stand-in sends this browser back to. */
async function wayBack(page, provider, email) {
  const leaves = await send(page, `/auth/${provider.toLowerCase()}`, { for: 'sign-in' }, { maxRedirects: 0 });
  const approve = new URL(leaves.headers().location);
  approve.pathname = `/${provider.toLowerCase()}/approve`;
  for (const [name, value] of Object.entries({ name: 'Ann Example', email, verified: 'yes', answer: 'yes' })) {
    approve.searchParams.set(name, value);
  }
  return (await page.request.get(approve.href, { maxRedirects: 0 })).headers().location;
}

/** Sign in without looking at the pages on the way, for tests of what comes after them. */
export async function comeIn(page, provider, email) {
  await page.goto(await wayBack(page, provider, email));
}

/** A new account that opens with Google, just as fast. */
export async function newAccount(page, email = somebody()) {
  const isNew = await (await page.request.get(await wayBack(page, 'Google', email))).text();
  const [, terms] = isNew.match(/name="terms" value="([^"]+)"/);
  await send(page, '/sign-in/new-login/create', { terms }, { maxRedirects: 0 });
  await page.goto('/account');
  await heading(page, OVERVIEW);
  return email;
}

/** As if this person had connected their logins a month ago. */
export function anOldAccount(email) {
  const database = new DatabaseSync(DATABASE, { timeout: 10_000 });
  database
    .prepare(
      `update identities set connected_at = strftime('%Y-%m-%dT%H:%M:%S+00:00', connected_at, '-30 days')
       where person_id = (select id from people where email = ?)`,
    )
    .run(email);
  database.close();
}

/** As if this person's first passkey or second step were older than the safety period. */
export function longProtected(email, file = DATABASE) {
  const database = new DatabaseSync(file, { timeout: 10_000 });
  database
    .prepare(
      `update people set protected_since = strftime('%Y-%m-%dT%H:%M:%S+00:00', protected_since, '-8 days')
       where email = ?`,
    )
    .run(email);
  database.close();
}

/** The code that an authenticator app shows, worked out by hand (RFC 6238). */
export function code(key, later = 0) {
  const letters = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567';
  const bits = [...key].map((letter) => letters.indexOf(letter).toString(2).padStart(5, '0')).join('');
  const secret = Buffer.from(bits.match(/.{8}/g).map((byte) => parseInt(byte, 2)));
  const moment = Buffer.alloc(8);
  moment.writeBigUInt64BE(BigInt(Math.floor(Date.now() / 30_000) + later));
  const hash = createHmac('sha1', secret).update(moment).digest();
  return String((hash.readUInt32BE(hash.at(-1) & 15) & 0x7fffffff) % 1_000_000).padStart(6, '0');
}

/** Type it, send it, and wait for the next page: a message on it can be the same as on this one. */
export const type = async (page, label, text) => {
  const field = page.getByLabel(label);
  await field.fill(text);
  await Promise.all([page.waitForEvent('framenavigated'), field.press('Enter')]);
};

/** On the page of recovery codes: save them, and show it. */
export async function saveCodes(page) {
  await heading(page, 'Save your recovery codes');
  const codes = await page.getByRole('list', { name: 'Recovery codes' }).getByRole('listitem').allTextContents();
  expect(codes).toHaveLength(10);
  await type(page, 'Type one of them', codes[9]);
  await heading(page, SECURITY);
  return codes;
}

/** Turn it on with an app. Its code for now is used up. */
export async function turnOn(page) {
  await page.goto('/account/security');
  await page.getByRole('link', { name: 'Turn on with an app' }).click();
  await heading(page, 'Set up an authenticator app');
  await page.getByText('Type a key instead').click();
  const key = (await page.locator('.key').textContent()).replaceAll(' ', '');
  await type(page, 'The 6 digits', code(key));
  const codes = await saveCodes(page);
  await status(page).toContainText('Two-factor sign-in is on');
  return { key, codes };
}

/** Someone with two-factor sign-in, who is staff as if someone had run `staff:add` on the server. */
export async function appoint(page, file = DATABASE) {
  const email = await newAccount(page);
  const { key, codes } = await turnOn(page);
  longProtected(email, file);
  const database = new DatabaseSync(file, { timeout: 10_000 });
  database
    .prepare(
      `insert into staff (id, person_id, added_by, added_at)
       select id, id, 'Test', strftime('%Y-%m-%dT%H:%M:%S+00:00', 'now') from people where email = ?`,
    )
    .run(email);
  database.close();
  await signOut(page);
  return { email, key, codes };
}

/** A page of this name is easy to use, fits the window, and stays in the middle, in every look. */
export async function check(page, title, looks) {
  await heading(page, title);
  await inEveryLook(page, (look) => checkOnce(page, `${title} ${look}`), looks);
}

/** What holds the page: a column in the dashboard, the whole width on the first page, or a card without the menu. */
const PAGE = '.page, .overview, .alone-main';

async function checkOnce(page, name) {
  expect(await accessibilityProblems(page), name).toEqual([]);
  const holder = page.locator(PAGE);
  // In the middle of the window, or of what the menu leaves of it.
  const { left, right, wide, isOverview } = await holder.evaluate((card) => {
    const box = card.getBoundingClientRect();
    const around = (card.closest('.app-main') ?? document.documentElement).getBoundingClientRect();
    return { left: box.left - around.left, right: around.right - box.right, wide: box.width, isOverview: card.matches('.overview') };
  });
  expect(Math.abs(left - right), `${name}: it isn't in the middle`).toBeLessThan(2);
  if (!isOverview) expect(wide, `${name}: too wide to read`).toBeLessThanOrEqual(640);
  const room = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
  expect(room, `${name}: something sticks out`).toBeLessThanOrEqual(0);
  // The site cuts off what sticks out, so the window doesn't get wider. Only a table may be wider, and then it scrolls.
  const out = await holder.evaluate((card) => {
    const edge = card.getBoundingClientRect().right;
    const all = [...card.querySelectorAll('*')].filter((one) => !one.closest('.sheet'));
    return all.filter((one) => one.getBoundingClientRect().right > edge + 1).map((one) => one.outerHTML.slice(0, 120));
  });
  expect(out, `${name}: something sticks out of the card`).toEqual([]);
  // As in the CMS: room for a finger on a phone, and less with a mouse.
  const least = (await page.evaluate(() => innerWidth)) <= 640 ? 44 : 30;
  for (const button of await page.getByRole('button').all()) {
    // To a hundredth of a pixel: Firefox counts 44 as 43.99994 where a page has parts of pixels.
    const height = Math.round((await button.boundingBox()).height * 100) / 100;
    expect(height, `${name}: too small to press: ${await button.textContent()}`).toBeGreaterThanOrEqual(least);
  }
}

/**
 * Tests share a database, so each has site names of its own. They begin with a letter. Random digits or
 * more letters could spell a word that the site refuses: `n199` looks like the start of a slur.
 */
export const unique = (length = 10) => `n${Array.from({ length: length - 1 }, () => 'jqvwyz'[randomInt(6)]).join('')}`;
