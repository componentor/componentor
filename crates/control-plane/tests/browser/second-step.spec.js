// Passkeys, an authenticator app and recovery codes. Chromium can pretend to have a device with passkeys.
import { DatabaseSync } from 'node:sqlite';
import {
  ACCOUNTS,
  anOldAccount,
  approve,
  check,
  code,
  comeIn,
  DATABASE,
  heading,
  longProtected,
  goTo,
  newAccount,
  OVERVIEW,
  PHONE,
  press,
  saveCodes,
  SECURITY,
  send,
  signIn,
  signOut,
  somebody,
  status,
  turnOn,
  type,
} from './accounts.js';
import { expect, inEveryLook, test } from './support.js';

test.use(ACCOUNTS);

// Playwright doesn't look for text in here.
const noJavaScript = (page) => expect(page.locator('noscript p').filter({ visible: true }));
/** For pages whose wide version another test looks at. */
const ON_A_PHONE = { widths: [PHONE.width] };

/** A device that checks its owner, and says yes to everything. */
async function device(page, options = {}) {
  const chrome = await page.context().newCDPSession(page);
  await chrome.send('WebAuthn.enable');
  const { authenticatorId } = await chrome.send('WebAuthn.addVirtualAuthenticator', {
    options: {
      protocol: 'ctap2',
      transport: 'internal',
      hasResidentKey: true,
      hasUserVerification: true,
      isUserVerified: true,
      automaticPresenceSimulation: true,
      ...options,
    },
  });
  return { chrome, authenticatorId };
}

async function addPasskey(page, name) {
  await page.getByRole('link', { name: 'Add a passkey' }).click();
  await heading(page, 'Add a passkey');
  await page.getByLabel('A name for it').fill(name);
  await press(page, 'Add a passkey');
  await status(page).toContainText('Your passkey is ready');
}

/** The first passkey, and the recovery codes that come with it. */
async function addFirstPasskey(page, name) {
  await addPasskey(page, name);
  return saveCodes(page);
}

for (const javaScriptEnabled of [true, false]) {
  test.describe(javaScriptEnabled ? 'with JavaScript' : 'without JavaScript', () => {
    test.use({ javaScriptEnabled });

    test('an app and recovery codes from beginning to end', async ({ page, outside }) => {
      const email = await newAccount(page);
      const { key, codes } = await turnOn(page);
      await signOut(page);

      await signIn(page, 'Google', email);
      await heading(page, 'One more step');
      await page.goto('/account');
      await heading(page, 'Sign in');
      await page.goto('/sign-in/second-step');
      await type(page, 'The 6 digits', '000000');
      await status(page).toContainText('That code isn’t right');
      await type(page, 'The 6 digits', code(key, 1));
      await heading(page, OVERVIEW);
      await signOut(page);

      await comeIn(page, 'Google', email);
      await page.getByText('Use a recovery code').click();
      await type(page, /^Recovery code/, codes[0].toUpperCase());
      await heading(page, OVERVIEW);
      await status(page).toContainText('You have 9 left');
      await goTo(page, SECURITY);
      await press(page, 'Turn it off');
      await status(page).toContainText('Two-factor sign-in is off');
      await signOut(page);
      await comeIn(page, 'Google', email);
      await heading(page, OVERVIEW);
      expect(outside).toEqual([]);
    });
  });
}

test.describe('without JavaScript', () => {
  test.use({ javaScriptEnabled: false });

  test('every page says that a passkey can’t be used', async ({ page }) => {
    await page.goto('/sign-in');
    await noJavaScript(page).toHaveText(/^Passkeys need JavaScript/);
    await expect(page.getByRole('button', { name: 'Use a passkey' })).toBeDisabled();
    await newAccount(page);
    await page.goto('/account/passkeys/new');
    await noJavaScript(page).toHaveText(/^Passkeys need JavaScript/);
    await expect(page.getByRole('button', { name: 'Add a passkey' })).toBeDisabled();
  });
});

test('a browser that can’t use passkeys says so', async ({ page }) => {
  await page.addInitScript(() => delete window.PublicKeyCredential);
  await page.goto('/sign-in');
  await expect(page.getByRole('alert')).toHaveText('This browser can’t use passkeys. Please use another way.');
  await expect(page.getByRole('button', { name: 'Use a passkey' })).toBeDisabled();
});

test('when the server doesn’t answer, the button works again', async ({ page }) => {
  await page.route('**/sign-in/passkey', (route) => route.fulfill({ status: 200, body: 'nonsense' }));
  // WebKit on Linux has no passkeys, and only part of what a script looks for.
  await page.addInitScript(() => {
    window.PublicKeyCredential ??= class {};
    if (!navigator.credentials) Object.defineProperty(navigator, 'credentials', { value: {} });
  });
  await page.goto('/sign-in');
  await press(page, 'Use a passkey');
  await expect(page.getByRole('alert')).toContainText('That didn’t work');
  await expect(page.getByRole('button', { name: 'Use a passkey' })).toBeEnabled();
});

test.describe('with a passkey', () => {
  test.skip(({ browserName }) => browserName !== 'chromium', 'only Chromium has a pretend device');

  test('it signs in without a name, confirms, and is the second step', async ({ page, outside }) => {
    await device(page);
    const email = await newAccount(page);
    await addFirstPasskey(page, 'Laptop');
    await signOut(page);
    await press(page, 'Use a passkey');
    await heading(page, OVERVIEW);
    await goTo(page, SECURITY);
    await expect(page.getByText(email).first()).toBeVisible();

    await page.goto('/account/confirm?next=/account/two-factor/codes');
    await heading(page, 'Is it still you?');
    await press(page, 'Use a passkey');
    const codes = await saveCodes(page);
    await signOut(page);

    await comeIn(page, 'Google', email);
    await heading(page, 'One more step');
    await press(page, 'Use a passkey');
    await heading(page, OVERVIEW);
    await goTo(page, SECURITY);
    await expect(page.getByText('10 of 10 left')).toBeVisible();
    expect(codes).toHaveLength(10);

    // It's the only second step, so it stays until two-factor sign-in is off.
    await press(page, 'Remove Laptop');
    await status(page).toContainText('you’d have no second step');
    await press(page, 'Turn it off');
    await press(page, 'Remove Laptop');
    await status(page).toContainText('“Laptop” is removed');
    await signOut(page);
    await press(page, 'Use a passkey');
    await heading(page, 'Sign in');
    await status(page).toContainText('That passkey didn’t work here');
    expect(outside).toEqual([]);
  });

  test('it connects a login that waits', async ({ page }) => {
    await device(page);
    const email = await newAccount(page);
    await addFirstPasskey(page, 'Laptop');
    await signOut(page);
    await comeIn(page, 'GitHub', email);
    await heading(page, 'You already have an account');
    await press(page, 'Use a passkey');
    await heading(page, 'Connect this login?');
    await press(page, 'Connect GitHub');
    await status(page).toContainText('GitHub is connected');
  });

  test('whoever loses their only passkey can still change how they sign in', async ({ page }) => {
    const { chrome, authenticatorId } = await device(page);
    const email = await newAccount(page);
    const codes = await addFirstPasskey(page, 'Lost phone');
    await status(page).toContainText('Your recovery codes are ready');
    await signOut(page);
    await chrome.send('WebAuthn.clearCredentials', { authenticatorId });

    // Two-factor sign-in is off, so the login is enough to get in, but not to change anything.
    await comeIn(page, 'Google', email);
    await heading(page, OVERVIEW);
    await goTo(page, SECURITY);
    await press(page, 'Remove Lost phone');
    await heading(page, 'Is it still you?');
    await page.getByText('Use a recovery code').click();
    await type(page, /^Recovery code/, codes[0]);
    await status(page).toContainText('You have 9 left');
    await press(page, 'Remove Lost phone');
    await status(page).toContainText('Your recovery codes went with it');
    await addFirstPasskey(page, 'New phone');
    await expect(page.getByText('10 of 10 left')).toBeVisible();
  });

  test('a device makes only one, and says why', async ({ page }) => {
    await device(page);
    await newAccount(page);
    await addFirstPasskey(page, 'Laptop');
    await page.goto('/account/passkeys/new');
    await press(page, 'Add a passkey');
    await expect(page.getByRole('alert')).toHaveText('This device already has a passkey for your account.');
    await expect(page.getByRole('button', { name: 'Add a passkey' })).toBeEnabled();
  });

  test('a device that can’t check who holds it adds nothing', async ({ page }) => {
    const { chrome, authenticatorId } = await device(page);
    await newAccount(page);
    await chrome.send('WebAuthn.setUserVerified', { authenticatorId, isUserVerified: false });
    await page.goto('/account/passkeys/new');
    await press(page, 'Add a passkey');
    await expect(page.getByRole('alert')).toHaveText('Nothing was chosen, or it took too long. Please try again.');
    await page.goto('/account/security');
    await expect(page.getByText('Sign in with your face')).toBeVisible();
  });

  test('the pages with a passkey are easy to use, in light and dark', async ({ page }) => {
    await page.setViewportSize(PHONE);
    await device(page);
    const email = await newAccount(page);
    await addPasskey(page, 'A long name for a passkey that nobody would ever choose, yes');
    await check(page, 'Save your recovery codes', ON_A_PHONE);
    await page.getByRole('link', { name: 'Not now' }).click();
    await expect(page.getByText('You have no recovery codes.')).toBeVisible();
    await check(page, SECURITY, ON_A_PHONE);
    await turnOn(page);
    await check(page, SECURITY, ON_A_PHONE);
    await page.goto('/account/confirm');
    await check(page, 'Is it still you?', ON_A_PHONE);
    await press(page, 'Use a passkey');
    await heading(page, OVERVIEW);
    await signOut(page);
    await comeIn(page, 'Google', email);
    await check(page, 'One more step', ON_A_PHONE);
  });
});

test('the pages fit and are easy to use, in light and dark, on a phone and a desk', async ({ page }) => {
  test.slow();
  const email = await newAccount(page);
  await page.goto('/account/passkeys/new');
  await check(page, 'Add a passkey');
  await page.goto('/account/two-factor/app');
  await page.getByText('Type a key instead').click();
  await check(page, 'Set up an authenticator app');
  // Phones only read a code that is dark on light, with room around it.
  await inEveryLook(page, async (look) => {
    const qr = await page.locator('.qr').evaluate((code) => {
      const { fill, backgroundColor } = getComputedStyle(code);
      return { fill, backgroundColor, wide: code.getBoundingClientRect().width };
    });
    expect(qr, look).toMatchObject({ fill: 'rgb(0, 0, 0)', backgroundColor: 'rgb(255, 255, 255)' });
    expect(qr.wide, look).toBeGreaterThan(160);
  });
  const key = (await page.locator('.key').textContent()).replaceAll(' ', '');
  await type(page, 'The 6 digits', code(key));
  await check(page, 'Save your recovery codes');
  await saveCodes(page);
  await check(page, SECURITY);
  await page.goto('/account/confirm');
  await page.getByText('Use a recovery code').click();
  await check(page, 'Is it still you?');
  await page.goto('/account');
  await signOut(page);
  await comeIn(page, 'Google', email);
  await page.getByText('Use a recovery code').click();
  await check(page, 'One more step');
});

/** As if ten minutes had passed since the last tries. Tests that run now only get more tries by it. */
function waitForMoreTries() {
  const database = new DatabaseSync(DATABASE, { timeout: 10_000 });
  database.exec("update rate_limits set tried_at = strftime('%Y-%m-%dT%H:%M:%S+00:00', tried_at, '-11 minutes')");
  database.close();
}

test('too many wrong codes pause only the app, and the owner sees it, in light and dark', async ({ page }) => {
  await page.setViewportSize(PHONE);
  const email = await newAccount(page);
  const { key, codes } = await turnOn(page);
  await signOut(page);
  await comeIn(page, 'Google', email);
  const near = [-2, -1, 0, 1, 2, 3, 4].map((later) => code(key, later));
  const wrong = ['000000', '111111', '222222', '333333', '444444', '555555', '666666', '777777'].find(
    (guess) => !near.includes(guess),
  );
  // The first is typed. The others are only sent, because the page after them is the same 30 times.
  waitForMoreTries();
  await type(page, 'The 6 digits', wrong);
  await status(page).toContainText('That code isn’t right');
  for (let number = 1; number < 30; number += 1) {
    if (number % 5 === 0) waitForMoreTries();
    const answer = await send(page, '/sign-in/second-step', { code: wrong });
    expect(await answer.text()).toContain('That code isn’t right');
  }
  waitForMoreTries();
  await page.reload();
  await expect(page.getByRole('heading', { name: 'Codes from your app are paused' })).toBeVisible();
  await expect(page.getByText('Your recovery codes still work.')).toBeVisible();
  await expect(page.getByLabel('The 6 digits')).toHaveCount(0);
  await check(page, 'One more step', ON_A_PHONE);
  await type(page, /^Recovery code/, codes[0]);
  const failure = page.getByText('Someone got past your Google login, but not past the second step');
  for (const title of [OVERVIEW, SECURITY]) {
    if (title === SECURITY) await page.getByRole('link', { name: 'see what to do' }).click();
    await check(page, title, ON_A_PHONE);
    await expect(failure).toHaveCount(1);
    await expect(failure).toBeVisible();
  }
});

for (const javaScriptEnabled of [true, false]) {
  test.describe(`a stolen login, with JavaScript ${javaScriptEnabled ? 'on, in light and dark' : 'off'}`, () => {
    test.use({ javaScriptEnabled });

    test('its owner undoes what the thief set up', async ({ page, browser, extraHTTPHeaders, baseURL, outside }) => {
      await page.setViewportSize(PHONE);
      // Looking for problems takes a script in the page.
      const look = javaScriptEnabled ? (page, name) => check(page, name, ON_A_PHONE) : heading;
      const email = await newAccount(page);
      anOldAccount(email);
      await signOut(page);

      // The thief connects a login of their own, can't take away the owner's, and locks them out.
      const elsewhere = await browser.newContext({ extraHTTPHeaders, baseURL });
      const thief = await elsewhere.newPage();
      await comeIn(thief, 'Google', email);
      await goTo(thief, SECURITY);
      await press(thief, 'Connect GitHub');
      await approve(thief, 'GitHub', somebody());
      await status(thief).toContainText('GitHub is connected');
      await press(thief, `Disconnect Google ${email}`);
      await status(thief).toContainText('Google can’t be disconnected yet');
      await thief.goto('/account/two-factor/app');
      await expect(thief.getByText('For the first 7 days')).toBeVisible();
      await turnOn(thief);
      await thief.goto('/account/delete');
      await press(thief, 'Delete my account in 7 days');
      await heading(thief, OVERVIEW);

      // The owner is stuck at the second step, where the page shows the way out.
      await comeIn(page, 'Google', email);
      await look(page, 'One more step');
      await expect(page.getByText('This account will be deleted on')).toBeVisible();
      await expect(page.getByRole('button', { name: 'Keep my account' })).toHaveCount(0);
      await page.getByRole('link', { name: 'undo it' }).click();
      await look(page, 'Undo your new protection?');
      await expect(page.getByText('Two-factor sign-in, with its authenticator app')).toBeVisible();
      await expect(page.getByText('10 recovery codes')).toBeVisible();
      // Leaving it changes nothing.
      await page.getByRole('link', { name: 'Leave it as it is' }).click();
      await heading(page, 'One more step');
      await page.getByRole('link', { name: 'undo it' }).click();
      await press(page, 'Undo it all');
      await status(page).toContainText('It’s undone');
      await status(page).toContainText('Your account won’t be deleted');
      await look(page, SECURITY);
      await expect(page.getByRole('link', { name: 'Turn on with an app' })).toBeVisible();

      await thief.reload();
      await heading(thief, 'Sign in');
      await page.getByRole('button', { name: /^Disconnect GitHub/ }).click();
      await status(page).toContainText('GitHub is disconnected');
      await turnOn(page);
      for (const title of [SECURITY, OVERVIEW]) {
        if (title === OVERVIEW) await goTo(page, OVERVIEW);
        await expect(page.getByText('Your account has new protection.')).toBeVisible();
        await expect(page.getByRole('link', { name: 'undo it' })).toBeVisible();
        await look(page, title);
      }
      await page.goto('/account/confirm');
      await expect(page.getByRole('link', { name: 'undo it' })).toBeVisible();
      await look(page, 'Is it still you?');
      await elsewhere.close();
      expect(outside).toEqual([]);
    });
  });
}

test('a second step that is older than 7 days deletes the account at once, in light and dark', async ({ page }) => {
  await page.setViewportSize(PHONE);
  const email = await newAccount(page);
  await turnOn(page);
  longProtected(email);
  await page.goto('/account/delete');
  await expect(page.getByText('This happens at once')).toBeVisible();
  await check(page, 'Delete your account', ON_A_PHONE);
  await press(page, 'Delete my account now');
  await check(page, 'Your account is deleted', ON_A_PHONE);
  await page.goto('/account');
  await heading(page, 'Sign in');
  await comeIn(page, 'Google', email);
  await heading(page, 'Are you new here?');
});

test('undoing asks for a login that was proved a short while ago', async ({ page }) => {
  const email = await newAccount(page);
  anOldAccount(email);
  await turnOn(page);
  // This login is too new.
  await press(page, 'Connect GitHub');
  const github = somebody();
  await approve(page, 'GitHub', github);
  await status(page).toContainText('GitHub is connected');
  await signOut(page);
  await comeIn(page, 'GitHub', github);
  await heading(page, 'One more step');
  await expect(page.getByRole('link', { name: 'undo it' })).toHaveCount(0);
  await page.goto('/sign-in/undo');
  await heading(page, 'One more step');
  await status(page).toContainText('it can’t undo that');
});

test('turning it on signs out the other browser', async ({ page, browser, extraHTTPHeaders, baseURL }) => {
  const email = await newAccount(page);
  const elsewhere = await browser.newContext({ extraHTTPHeaders, baseURL });
  const other = await elsewhere.newPage();
  await comeIn(other, 'Google', email);
  await heading(other, OVERVIEW);
  await turnOn(page);
  await status(page).toContainText('Every other browser is signed out');
  await other.reload();
  await heading(other, 'Sign in');
  await page.reload();
  await heading(page, SECURITY);
  await elsewhere.close();
});

test('few recovery codes come with a warning, in light and dark', async ({ page }) => {
  await page.setViewportSize(PHONE);
  await newAccount(page);
  const { codes } = await turnOn(page);
  const link = page.getByRole('link', { name: 'Get new codes' });
  // Up to the last ones they are only sent, because nothing changes on the page but the number.
  for (let used = 1; used <= 5; used += 1) {
    if (used === 5) waitForMoreTries();
    const account = await (await send(page, '/account/confirm', { code: codes[used] })).text();
    expect(account).toContain(`You have ${10 - used} left`);
    expect(account).not.toContain('Get new codes');
  }
  await page.goto('/account');
  for (let used = 6; used <= 7; used += 1) {
    await expect(link).toHaveCount(0);
    await page.goto('/account/confirm');
    await page.getByText('Use a recovery code').click();
    await type(page, /^Recovery code/, codes[used]);
    await status(page).toContainText(`You have ${10 - used} left`);
  }
  await expect(page.getByText('Only 3 recovery codes are left.')).toBeVisible();
  await check(page, OVERVIEW, ON_A_PHONE);
  await goTo(page, SECURITY);
  await expect(page.getByText('Only 3 recovery codes are left. Get new ones before you run out.')).toBeVisible();
  await check(page, SECURITY, ON_A_PHONE);
  await link.click();
  await saveCodes(page);
  await expect(page.getByText('10 of 10 left')).toBeVisible();
  await expect(page.getByText('Get new ones')).toHaveCount(0);
});

test('the second step works with only a keyboard', async ({ page, browserName }) => {
  const email = await newAccount(page);
  const { codes } = await turnOn(page);
  await signOut(page);
  await comeIn(page, 'Google', email);
  await heading(page, 'One more step');
  // Safari on a Mac only goes to buttons with the option key, unless its owner has chosen otherwise.
  const next = browserName === 'webkit' && process.platform === 'darwin' ? 'Alt+Tab' : 'Tab';
  const reach = async (target) => {
    for (let step = 0; step < 12; step += 1) {
      await page.keyboard.press(next);
      if (await target.evaluate((element) => element === document.activeElement)) return;
    }
    await expect(target).toBeFocused();
  };
  await reach(page.locator('summary'));
  await page.keyboard.press('Enter');
  await reach(page.getByLabel(/^Recovery code/));
  await page.keyboard.type(codes[1]);
  await page.keyboard.press('Enter');
  await heading(page, OVERVIEW);
});
