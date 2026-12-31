// What the tests of the dashboard share.
import {
  createCipheriv, createDecipheriv, createHash, createPrivateKey, generateKeyPairSync, randomBytes, randomInt, sign,
} from 'node:crypto';
import { DatabaseSync } from 'node:sqlite';
import AxeBuilder from '@axe-core/playwright';
import { test as base, expect } from '@playwright/test';
import { APP_KEY, databaseOf, PORT, SITE } from './servers.js';

export { expect };
export const PHONE = { width: 390, height: 844 };

// What browsers log by themselves: a page that answers with an error on purpose, and a skipped transition.
// Firefox also logs a font that was still loading when a test went on to the next page. Its number means
// "cancelled": a font that is missing or refused has another one, and still fails the test. The tool that looks at how easy
// a page is to use also writes to the frames in it, and one that is shut off doesn't get that. And Firefox logs a drawing that
// a test breaks off in the middle, sometimes only when the test is over.
const EXPECTED = /status of 4\d\d|View ?Transition|target origin provided .* does not match the recipient window|Unable to post message to http:\/\/localhost:\d+\. Recipient has origin null|downloadable font: download failed .*status=2152398850 |XML Parsing Error: unclosed token\nLocation: \S+\/dashboard\/media\?/;

/** What Firefox and Chromium say when an answer ends before all of it is there. */
const CUT = /PARTIAL_TRANSFER|CONTENT_LENGTH_MISMATCH|INCOMPLETE_CHUNKED/;
const CORRUPT = /^\[JavaScript Error: "Image corrupt or truncated\." \{file: "([^"]+)"/;

/** Each test is a visitor with an address of its own. It also fails when a page logs an error. */
export const test = base.extend({
  extraHTTPHeaders: async ({}, use) => {
    await use({ 'x-forwarded-for': `10.${randomInt(256)}.${randomInt(256)}.${randomInt(1, 255)}` });
  },
  problems: [async ({ context }, use) => {
    const problems = [];
    // How many pages were asked for so far, and how many when each picture was asked for last.
    let pages = 0;
    const asked = new Map();
    context.on('request', (request) => {
      if (request.isNavigationRequest()) pages += 1;
      if (request.resourceType() === 'image') asked.set(request.url(), pages);
    });
    // Firefox calls a picture corrupt when its page is left before it's drawn, also when all of it has arrived.
    const wasLeft = (text) => pages > asked.get(text.match(CORRUPT)?.[1]);
    context.on('console', (message) => message.type() === 'error' && !wasLeft(message.text()) && problems.push(message.text()));
    context.on('weberror', (error) => problems.push(String(error.error())));
    // A picture that the server didn't send whole. Firefox says nothing about it in the console.
    context.on('requestfailed', (request) => {
      const { errorText } = request.failure();
      if (request.resourceType() === 'image' && CUT.test(errorText)) problems.push(`${errorText}: ${request.url()}`);
    });
    await use(problems);
    expect(problems.filter((text) => !EXPECTED.test(text)), 'errors in the console').toEqual([]);
  }, { auto: true }],
});

/** Forget what the browser says about requests that a test itself has cut off. */
export const forgetLostRequests = (problems) => problems.splice(0, Infinity, ...problems.filter((text) => !/net::ERR|NetworkError|Failed to load|Could not connect|establish a connection|due to access control/.test(text)));

export const heading = (page, name) => expect(page.getByRole('heading', { level: 1 })).toHaveText(name);
/** Before a page where a test waits for the window to choose a file. The tool begins to look for that window when somebody waits for
 * it, and Chromium can open it before that: right after a page has opened, it was missed a third of the time. */
export const choosesFiles = (page) => page.on('filechooser', () => {});
export const press = (page, name) => page.getByRole('button', { name, exact: true }).click();
/** Let the pointer go where the page doesn't hear it, as when something else takes it. `inside` is an element of the page or the frame. */
export const unheard = (inside) => inside.evaluate(() => addEventListener('pointerup', (event) => event.stopImmediatePropagation(), { capture: true, once: true }));
/** What the page says about what was just done, or what was wrong with it. */
export const notice = (page) => expect(page.locator('.notice:is([role=status], [role=alert])').first());

/** A device with passkeys that says yes to everything. Chromium brings one. The other browsers get one that
 * answers for them, so what a page and the server do is tested there too. */
export async function device(page, browserName) {
  if (browserName !== 'chromium') return pretendDevice(page);
  const chrome = await page.context().newCDPSession(page);
  await chrome.send('WebAuthn.enable');
  await chrome.send('WebAuthn.addVirtualAuthenticator', {
    options: {
      protocol: 'ctap2',
      transport: 'internal',
      hasResidentKey: true,
      hasUserVerification: true,
      isUserVerified: true,
      automaticPresenceSimulation: true,
    },
  });
}

async function pretendDevice(page) {
  const passkeys = [];
  const sha256 = (data) => createHash('sha256').update(data).digest();
  // The person is there and has shown who they are. With a new passkey, its key follows.
  const about = (site, isNew) => Buffer.concat([sha256(site), Buffer.from([isNew ? 0x45 : 0x05, 0, 0, 0, 0])]);
  const said = (type, { challenge, origin }) => Buffer.from(JSON.stringify({ type, challenge, origin, crossOrigin: false }));

  await page.exposeFunction('pretendCreate', (asked) => {
    const { privateKey, publicKey } = generateKeyPairSync('ec', { namedCurve: 'P-256' });
    const { x, y } = publicKey.export({ format: 'jwk' });
    const id = randomBytes(32);
    passkeys.push({ id, user: asked.user, site: asked.site, key: privateKey.export({ format: 'pem', type: 'pkcs8' }) });
    const key = Buffer.concat([
      Buffer.from('a5010203262001215820', 'hex'), Buffer.from(x, 'base64url'),
      Buffer.from('225820', 'hex'), Buffer.from(y, 'base64url'),
    ]);
    const data = Buffer.concat([about(asked.site, true), Buffer.alloc(16), Buffer.from([0, id.length]), id, key]);
    const attestation = Buffer.concat([
      Buffer.from([0xa3, 0x63]), Buffer.from('fmt'), Buffer.from([0x64]), Buffer.from('none'),
      Buffer.from([0x67]), Buffer.from('attStmt'), Buffer.from([0xa0, 0x68]), Buffer.from('authData'),
      Buffer.from([0x58, data.length]), data,
    ]);
    return { id: [...id], clientDataJSON: [...said('webauthn.create', asked)], attestationObject: [...attestation] };
  });
  await page.exposeFunction('pretendGet', (asked) => {
    const wanted = (one) => one.site === asked.site && (!asked.allowed.length || asked.allowed.includes(one.id.toString('base64url')));
    const passkey = passkeys.findLast(wanted);
    if (!passkey) return null;
    const client = said('webauthn.get', asked);
    const data = about(asked.site, false);
    const signature = sign('sha256', Buffer.concat([data, sha256(client)]), createPrivateKey(passkey.key));
    return {
      id: [...passkey.id], clientDataJSON: [...client], authenticatorData: [...data], signature: [...signature], userHandle: passkey.user,
    };
  });
  await page.addInitScript(() => {
    const text = (bytes) => btoa(String.fromCharCode(...new Uint8Array(bytes))).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
    const buffer = (bytes) => new Uint8Array(bytes).buffer;
    const passkey = ({ id, ...response }) => {
      for (const name of Object.keys(response)) response[name] = buffer(response[name]);
      return { id: text(id), rawId: buffer(id), type: 'public-key', response };
    };
    const refused = () => new DOMException('No passkey', 'NotAllowedError');
    window.PublicKeyCredential = class { static isUserVerifyingPlatformAuthenticatorAvailable = async () => true; };
    const credentials = {
      async create({ publicKey: asked }) {
        return passkey(await window.pretendCreate({
          challenge: text(asked.challenge), origin: location.origin, site: asked.rp.id ?? location.hostname, user: [...new Uint8Array(asked.user.id)],
        }));
      },
      async get({ publicKey: asked }) {
        const answer = await window.pretendGet({
          challenge: text(asked.challenge), origin: location.origin, site: asked.rpId ?? location.hostname,
          allowed: (asked.allowCredentials ?? []).map(({ id }) => text(id)),
        });
        if (!answer) throw refused();
        return passkey(answer);
      },
    };
    Object.defineProperty(navigator, 'credentials', { value: credentials, configurable: true });
  });
}

/** A browser that knows nothing of passkeys. */
export const withoutPasskeys = (page) => page.addInitScript(() => {
  Object.defineProperty(window, 'PublicKeyCredential', { value: undefined });
});

export const somebody = () => `${randomBytes(8).toString('hex')}@example.com`;

/** The link of an invitation, put in the database as if the first administrator had sent it. */
export function invitation(role, email = somebody(), port = PORT) {
  const code = randomBytes(32).toString('hex');
  const database = new DatabaseSync(databaseOf(port), { timeout: 10_000 });
  const time = (days) => new Date(Date.now() + days * 86_400_000).toISOString().replace(/\.\d+Z$/, '+00:00');
  database
    .prepare(
      `insert into links (id, purpose, code_hash, person_id, email, role, created_at, expires_at)
       select ?, 'invitation', ?, people.id, ?, ?, ?, ? from people join users on users.id = people.id where users.email = ?`,
    )
    .run(crypto.randomUUID(), createHash('sha256').update(code).digest('hex'), email, role, time(0), time(7), SITE.email);
  database.close();
  return { link: `/dashboard/link#${code}`, email };
}

/** As if this person had proved who they are an hour ago, in every browser they use. */
export function anHourLater(email, port = PORT) {
  const database = new DatabaseSync(databaseOf(port), { timeout: 10_000 });
  const rows = database
    .prepare('select sessions.id, content from sessions join users on users.id = person_id where email = ?')
    .all(email);
  expect(rows).not.toHaveLength(0);
  for (const { id, content } of rows) {
    // The server encrypts what a session holds, and says in front how.
    const [, format, sealed] = content.match(/^(.*?)([A-Za-z0-9+/=]+)$/);
    const { iv, value, tag } = JSON.parse(Buffer.from(sealed, 'base64'));
    const open = createDecipheriv('aes-256-gcm', APP_KEY, Buffer.from(iv, 'base64')).setAuthTag(Buffer.from(tag, 'base64'));
    const session = JSON.parse(Buffer.concat([open.update(value, 'base64'), open.final()]));
    session.values._proof[0] -= 3600;
    const fresh = randomBytes(12);
    const close = createCipheriv('aes-256-gcm', APP_KEY, fresh);
    const text = Buffer.concat([close.update(JSON.stringify(session)), close.final()]).toString('base64');
    const again = { iv: fresh.toString('base64'), value: text, mac: '', tag: close.getAuthTag().toString('base64') };
    database
      .prepare('update sessions set content = ? where id = ?')
      .run(format + Buffer.from(JSON.stringify(again)).toString('base64'), id);
  }
  database.close();
}

/** The site has Norwegian pages too. Nobody can add a language in the dashboard yet. */
export function alsoNorwegian(port) {
  const database = new DatabaseSync(databaseOf(port), { timeout: 10_000 });
  const { id, ...main } = database.prepare('select * from languages where position = 0').get();
  const added = { ...main, id: crypto.randomUUID(), tag: 'nb', name: 'Norsk', path: 'nb', position: 1 };
  const names = Object.keys(added);
  database.prepare(`insert or ignore into languages (${names.join(', ')}) values (${names.map(() => '?').join(', ')})`).run(...Object.values(added));
  database.close();
}

/** As if this person had written as much as the site takes in an hour, so that it takes more in `seconds`. */
export function wroteEnough(email, seconds) {
  const database = new DatabaseSync(databaseOf(PORT), { timeout: 10_000 });
  const { id } = database.prepare('select id from users where email = ?').get(email);
  database.prepare('delete from amounts where person_id = ?').run(id);
  if (seconds) {
    const since = Math.floor(Date.now() / 1000) - 3780 + seconds;
    database.prepare("insert into amounts (person_id, what, since, amount) values (?, 'written', ?, ?)").run(id, since, 2 ** 31);
  }
  database.close();
}

/** Type one of the codes that are shown, which turns them on. */
export async function saveCodes(page) {
  await heading(page, 'Save your recovery codes');
  const codes = await page.getByRole('list', { name: 'Recovery codes' }).getByRole('listitem').allTextContents();
  expect(codes).toHaveLength(10);
  await page.getByLabel('Type one of them').fill(codes[9]);
  await press(page, 'I’ve saved them');
  await notice(page).toContainText('Your recovery codes are saved');
  return codes;
}

/** Become a user of the site with this role, with a passkey on this page's device. `port` is where the site is. */
export async function join(page, browserName, role, name, port) {
  await device(page, browserName);
  const { link, email } = invitation(role, undefined, port);
  await page.goto(link);
  await heading(page, `You’re invited to ${SITE.title}`);
  await page.getByLabel('Your name').fill(name);
  await press(page, 'Accept with a passkey');
  const codes = await saveCodes(page);
  return { email, codes };
}

/** A field is brought into sight and gets the focus, as when a finger presses it. It's seen in what scrolls, and the frame
 * around that stays where it is. */
export async function reach(frame, field) {
  const places = () => frame.evaluate((element) => [element.scrollTop, element.scrollLeft, scrollY]);
  const [, , page] = await places();
  for (const act of [(element) => element.scrollIntoView(), (element) => element.focus()]) {
    await field.evaluate(act);
    await expect(field).toBeInViewport();
    expect(await places(), 'the frame slides').toEqual([0, 0, page]);
  }
}

export async function signOut(page, name) {
  await page.getByRole('button', { name, exact: false }).filter({ visible: true }).click();
  await page.getByRole('menuitem', { name: 'Sign out' }).click();
  await heading(page, 'Sign in');
}

/** Do this in light and dark, on a desk and on a phone, without loading the page again. */
async function inEveryLook(page, look, widths) {
  for (const width of widths) {
    await page.setViewportSize({ width, height: 844 });
    for (const colorScheme of ['light', 'dark']) {
      await page.emulateMedia({ colorScheme, reducedMotion: 'reduce' });
      // In its new colours, and with nothing on its way to another.
      await page.waitForFunction((isDark) => matchMedia('(prefers-color-scheme: dark)').matches === isDark && document.getAnimations().every(({ playState }) => playState !== 'running'), colorScheme === 'dark');
      // A menu that is open and had to open upwards is drawn right, but Firefox goes on saying its old colours until it's laid out anew.
      await page.evaluate(() => {
        for (const open of document.querySelectorAll('.menu:popover-open')) {
          for (const fallbacks of ['none', '']) {
            open.style.positionTryFallbacks = fallbacks;
            open.getBoundingClientRect();
          }
        }
      });
      await look(`${width}-${colorScheme}`);
    }
  }
}

/** The page is easy to use for everyone and fits the window, in every look. It ends on a phone. With SHOTS, a
 * folder, it also saves what each looks like. Use that in Chromium: in WebKit, taking a picture logs errors. */
export async function check(page, name, { widths = [1440, PHONE.width] } = {}) {
  // Each look takes a second or more, and many on a busy computer. So a test with many pages gets more time.
  base.setTimeout(base.info().timeout + widths.length * 2 * 10_000);
  await inEveryLook(page, async (look) => {
    const { violations } = await new AxeBuilder({ page }).setLegacyMode().options({ resultTypes: ['violations'] }).analyze();
    // With what was measured, such as both colours: what is only so for a moment can't be looked up afterwards.
    const measured = ({ target, any }) => `${target} ${any.map(({ message, relatedNodes }) => `${message} ${relatedNodes.map(({ html }) => html).join(' ')}`).join(' ')}`.slice(0, 1000);
    expect(violations.map(({ id, nodes }) => `${id}: ${nodes.map(measured).join(', ')}`), `${name} ${look}`).toEqual([]);
    const { room, small } = await page.evaluate(() => ({
      room: document.documentElement.scrollWidth - innerWidth,
      // A link in a line of text is as tall as the line.
      small: innerWidth > 640 ? [] : [...document.querySelectorAll('a, button, input, select, summary')]
        .filter((element) => element.checkVisibility({ visibilityProperty: true }) && !element.closest('[inert]') && !element.matches('.link, .text a'))
        .map((element) => {
          const { height } = (element.closest('label, .cell-title') ?? element).getBoundingClientRect();
          return { height, element: element.outerHTML.slice(0, 120) };
        })
        .filter(({ height }) => height < 43.5),
    }));
    expect(room, `${name} ${look}: something sticks out`).toBeLessThanOrEqual(0);
    expect(small, `${name} ${look}: too small for a finger`).toEqual([]);
    if (process.env.SHOTS) await page.evaluate(() => scrollTo({ top: 0, behavior: 'instant' }));
    if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/${name}-${look}.png`, fullPage: true });
  }, widths);
}
