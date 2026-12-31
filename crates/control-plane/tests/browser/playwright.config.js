// The website in Chromium, Firefox and WebKit. From this folder:
//
//   npm ci
//   npx playwright install      (once, to get the browsers)
//   npm test
//
// It builds and starts the control plane by itself, on ports and databases of its own, so it
// can run next to `componentor dev --control-plane`. It starts it three times: as on the live site today,
// where nobody can sign in, with an ID for Google Analytics, with stand-ins for Google, GitHub and
// Apple, without that ID, and like that with sites that we run.
import { randomBytes } from 'node:crypto';
import { availableParallelism, tmpdir } from 'node:os';
import { join } from 'node:path';
import { defineConfig, devices } from '@playwright/test';

// The site, the site where people can sign in, its stand-ins, the site with hosting, and its stand-ins.
const port = Number(process.env.BROWSER_TEST_PORT ?? 18400);
// A new one each time, because the app's key is new too. The tests find it here.
process.env.DELETED_ACCOUNTS_DIR ??= join(tmpdir(), `componentor-deleted-${randomBytes(8).toString('hex')}`);
const inCi = Boolean(process.env.CI);

const serve = (command, port, env) => ({
  command,
  cwd: '../..',
  url: `http://localhost:${port}`,
  // The first build takes a while.
  timeout: 20 * 60_000,
  reuseExistingServer: false,
  env: {
    APP_ENV: 'local',
    APP_KEY: `base64:${randomBytes(32).toString('base64')}`,
    APP_URL: `http://localhost:${port}`,
    SERVER_HOST: '127.0.0.1',
    SERVER_PORT: String(port),
    LOG_LEVEL: 'warn',
    DB_CONNECTION: 'default',
    // The app also reads a developer's own .env, and these settings may be in it.
    APPLE_TEAM_ID: '',
    APPLE_CLIENT_ID: '',
    APPLE_KEY_ID: '',
    APPLE_PRIVATE_KEY: '',
    GITHUB_CLIENT_ID: '',
    GITHUB_CLIENT_SECRET: '',
    GOOGLE_CLIENT_ID: '',
    GOOGLE_CLIENT_SECRET: '',
    TRUSTED_PROXIES: '',
    DELETED_ACCOUNTS_DIR: process.env.DELETED_ACCOUNTS_DIR,
    EMAIL_SUPPLIER: '',
    COUNTING_WORDS_FROM: '',
    UPDATE_WORDS_FROM: '',
    APPLE_WORDS_FROM: '',
    HOSTING_WORDS_FROM: '',
    GUIDE_OPEN: 'false',
    GOOGLE_ANALYTICS_ID: '',
    HOSTING_KEY: '',
    HOSTING_PEOPLE: '',
    ...env,
  },
});

export default defineConfig({
  testDir: '.',
  fullyParallel: true,
  forbidOnly: inCi,
  // A test that only passes sometimes is a bug, in the site or in the test. So no second chances.
  retries: 0,
  // Playwright counts every core of the machine, also those that a container may not use. More
  // browsers than cores only makes tests time out.
  workers: inCi ? Math.min(availableParallelism(), 4) : '50%',
  timeout: 60_000,
  expect: { timeout: 15_000 },
  reporter: 'list',
  // Without a graphics card, drawing the motion is most of the work. Only tests of the motion, and of
  // what it could break, ask for it.
  use: { baseURL: `http://localhost:${port}`, contextOptions: { reducedMotion: 'reduce' } },
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'firefox', use: { ...devices['Desktop Firefox'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
  webServer: [
    // The public pages don't use the database.
    serve('cargo run --package componentor-control-plane', port, { DATABASE_URL: 'sqlite::memory:', GOOGLE_ANALYTICS_ID: 'G-TEST123456' }),
    serve('cargo run --example stand_in -- migrate:fresh --force && cargo run --example stand_in', port + 1, {
      DATABASE_URL: `sqlite://storage/app/browser-${port}.sqlite?mode=rwc`,
      // Nothing leaves the computer.
      EMAIL_SUPPLIER: 'log',
      STAND_IN_PORT: String(port + 2),
      // Every test says it's another visitor, or they would use up each other's tries.
      TRUSTED_PROXIES: '127.0.0.1,::1',
      COUNTING_WORDS_FROM: '2026-12-24',
      UPDATE_WORDS_FROM: '2026-12-25',
      APPLE_WORDS_FROM: '2026-12-26',
      INSTALLATIONS_OPEN: 'true',
      NEWEST_VERSION: '0.3.0',
      GUIDE_OPEN: 'true',
      DOWNLOADS_FROM: 'https://downloads.example/files',
      IMAGE_FROM: 'images.example/componentor',
    }),
    serve('cargo run --example stand_in -- migrate:fresh --force && cargo run --example stand_in', port + 3, {
      DATABASE_URL: `sqlite://storage/app/browser-${port + 3}.sqlite?mode=rwc`,
      STAND_IN_PORT: String(port + 4),
      TRUSTED_PROXIES: '127.0.0.1,::1',
      HOSTING_KEY: Buffer.from('only for tests, nowhere else at.').toString('hex'),
      // Everyone can make sites. hosting.spec.js has a stand-in for the program that makes them.
      HOSTING_PEOPLE: '*',
      HOSTING_MOST_SITES: '1000',
      HOSTING_NEW_A_DAY: '1000',
    }),
  ],
});
