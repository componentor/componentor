// The files that people download, from an empty folder to a published page with a picture, then backup, restore and
// upgrade (record 0008, Decision 23). Build them with release/build.sh first. From this folder's parent:
//
//   npx playwright test --config program/program.config.js                    all that this computer can run
//   npx playwright test --config program/program.config.js --project mac      one of them
//
// The Linux programs run in containers of an old and a new system with nothing else installed, so Docker is needed.
// Nothing here contacts componentor.com.
import { devices } from '@playwright/test';
import { ways } from './ways.js';

export default {
  testDir: '.',
  testMatch: '*.program.js',
  outputDir: '../test-results/program',
  forbidOnly: Boolean(process.env.CI),
  retries: 0,
  // Those for another processor are slow.
  timeout: 10 * 60_000,
  expect: { timeout: 60_000 },
  workers: 2,
  reporter: 'list',
  projects: Object.keys(ways).map((name, index) => ({ name, use: { ...devices['Desktop Chrome'], actionTimeout: 60_000, navigationTimeout: 60_000, way: name, port: 18920 + index * 4 } })),
};
