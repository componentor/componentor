// New versions with real programs and a release server on this computer (record 0012). From this folder's parent:
//
//   npx playwright test --config updates/updates.config.js
//
// It builds three versions of the program from the last commit: 0.2.0, 0.2.1 and 0.3.0, which changes the database. They
// trust a key that is made here and thrown away. `UPDATES_KEEP=1` uses the programs of the last time. The Linux programs
// run in a container, so Docker is needed for them. Nothing here contacts GitHub or componentor.com.
import { devices } from '@playwright/test';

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
    { name: 'chromium', ...real, use: { ...devices['Desktop Chrome'], port: 19010 } },
    { name: 'firefox', ...real, use: { ...devices['Desktop Firefox'], port: 19020 } },
    { name: 'webkit', ...real, use: { ...devices['Desktop Safari'], port: 19030 } },
    { name: 'linux', testMatch: 'linux.updates.js', use: { ...devices['Desktop Chrome'], port: 19040 } },
  ],
};
