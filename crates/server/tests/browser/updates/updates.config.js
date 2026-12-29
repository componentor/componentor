// New versions with real programs and a release server on this computer (record 0012). From this folder's parent:
//
//   npx playwright test --config updates/updates.config.js
//
// It builds three versions of the program from the last commit: 0.4.1, 0.4.2 and 0.5.0, which changes the database. They
// trust a key that is made here and thrown away. `OLD=<commit of 0.2.2>` also builds that one, for the way to and from a
// version that can't leave its visitors to another one. `REAL=<folder>` has the released 0.2.0, 0.2.1, 0.2.2, 0.3.0 and 0.4.0, each
// in a folder with its name, and uses them as they are. `UPDATES_KEEP=1` uses the programs of the last time. The Linux programs
// run in a container, so Docker is needed for them. `UPDATES_NAME` is what their volumes and the image are called, for two
// copies of this repository at once, and `UPDATES_PORTS` is where their ports begin. Nothing here contacts GitHub or
// componentor.com.
import { devices } from '@playwright/test';
import { PORTS } from './places.js';

const real = { testMatch: 'page.updates.js' };
export default {
  testDir: '.',
  outputDir: '../test-results/updates',
  globalSetup: './programs.js',
  forbidOnly: Boolean(process.env.CI),
  retries: 0,
  // A patch installs itself on the minute.
  timeout: 10 * 60_000,
  expect: { timeout: 30_000 },
  use: { actionTimeout: 60_000, navigationTimeout: 60_000 },
  workers: 3,
  reporter: 'list',
  projects: [
    { name: 'starter', testMatch: 'starter.updates.js' },
    { name: 'review', testMatch: 'review.updates.js' },
    { name: 'no-gap', testMatch: 'no-gap.updates.js', use: { ...devices['Desktop Chrome'] } },
    { name: 'again', testMatch: 'again.updates.js', use: { ...devices['Desktop Chrome'] } },
    { name: 'visitors', testMatch: 'visitors.updates.js', use: { ...devices['Desktop Chrome'] } },
    { name: 'chromium', ...real, use: { ...devices['Desktop Chrome'], port: PORTS + 10 } },
    { name: 'firefox', ...real, use: { ...devices['Desktop Firefox'], port: PORTS + 20 } },
    { name: 'webkit', ...real, use: { ...devices['Desktop Safari'], port: PORTS + 30 } },
    { name: 'linux', testMatch: 'linux.updates.js', use: { ...devices['Desktop Chrome'], port: PORTS + 40 } },
  ],
};
