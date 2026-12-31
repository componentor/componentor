// The dashboard and its parts in Chromium, Firefox and WebKit. From this folder:
//
//   npm ci
//   npx playwright install      (once, to get the browsers)
//   npm test
//
// It builds and starts the server by itself, on ports and databases of its own: once with a site that is
// set up, and six times for each browser: three with a new site, of which one is set up with a passkey, one from an account at
// componentor.com and one with a password, and three that are set up: one gets other designs, one gets a front page, and one
// gets templates. BROWSER_TEST_URL uses a server that already runs instead, and then only the parts can be tested.
import { availableParallelism } from 'node:os';
import { defineConfig, devices } from '@playwright/test';
import { PORT, serverEnv, SITE, thereEnv } from './servers.js';

const port = PORT;
const baseURL = process.env.BROWSER_TEST_URL ?? `http://localhost:${port}`;
const inCi = Boolean(process.env.CI);

const projects = [
  { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
  { name: 'firefox', use: { ...devices['Desktop Firefox'] } },
  { name: 'webkit', use: { ...devices['Desktop Safari'] } },
];

const setUp = `setup --title "${SITE.title}" --name "${SITE.name}" --email ${SITE.email}`;

/** A server with an empty database, or with what the commands in `first` put in it. */
const serve = (port, first = [], more = {}) => ({
  command: ['migrate:fresh --force', ...first, 'serve'].map((command) => `cargo run --package componentor-server -- ${command}`).join(' && '),
  cwd: '../..',
  url: `http://localhost:${port}/dev/design`,
  // The first build takes a while.
  timeout: 20 * 60_000,
  reuseExistingServer: false,
  env: { ...serverEnv(port), ...more },
});

export default defineConfig({
  testDir: '.',
  globalSetup: './recipes.js',
  fullyParallel: true,
  forbidOnly: inCi,
  // A test that only passes sometimes is a bug, in the parts or in the test. So no second chances.
  retries: 0,
  workers: inCi ? Math.min(availableParallelism(), 4) : '50%',
  // For a whole test, which can open five windows. What each step may take is below, and is the same everywhere. A machine that others
  // use too can need twice as long as the day before, and that says nothing about the parts.
  timeout: inCi ? 180_000 : 60_000,
  expect: { timeout: 15_000 },
  reporter: 'list',
  // Only the tests of the motion ask for it.
  use: { baseURL, contextOptions: { reducedMotion: 'reduce' } },
  projects,
  webServer: process.env.BROWSER_TEST_URL ? undefined : [
    serve(port, [setUp]),
    ...projects.map((_, index) => serve(port + 1 + index)),
    ...projects.map((_, index) => serve(port + 4 + index, [], thereEnv(index))),
    ...projects.map((_, index) => serve(port + 10 + index)),
    ...projects.map((_, index) => serve(port + 13 + index, [setUp])),
    ...projects.map((_, index) => serve(port + 16 + index, [setUp])),
    ...projects.map((_, index) => serve(port + 19 + index, [setUp])),
  ],
});
