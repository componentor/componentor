// The guide on componentor.com, followed as somebody reads it: every command in docs/guide is run with the files that
// people download, and every name of a button in it is looked for on the screen. Build the files with release/build.sh
// first. From this folder's parent:
//
//   npx playwright test --config guide/guide.config.js                    all that this computer can run
//   npx playwright test --config guide/guide.config.js --project mac      one of them
//
// - RELEASE_FILES is another folder with the files.
// - The commands for Claude Code need it installed. They get a home folder and a keychain of their own, and never see
//   yours. GUIDE_WITHOUT_CLAUDE=1 leaves them out.
// - The Linux program and the image need Docker. Nothing here contacts componentor.com.
import { devices } from '@playwright/test';
import { computers } from './computers.js';

export default {
  testDir: '.',
  testMatch: '*.guide.js',
  outputDir: '../test-results/guide',
  forbidOnly: Boolean(process.env.CI),
  retries: 0,
  timeout: 15 * 60_000,
  expect: { timeout: 60_000 },
  workers: 1,
  reporter: 'list',
  projects: [
    { name: 'texts', testMatch: 'texts.guide.js' },
    ...Object.keys(computers).map((name, index) => ({
      name,
      testMatch: 'commands.guide.js',
      use: { ...devices['Desktop Chrome'], actionTimeout: 60_000, navigationTimeout: 60_000, computer: name, port: 18960 + index * 4 },
    })),
  ],
};
