// The two trials of record 0005: dragging into a frame that is shut in, and the renderer in a browser. They need no
// server. From the folder above:
//
//   npm run test:builder
import { devices } from '@playwright/test';

export default {
  testDir: '.',
  globalSetup: './setup.js',
  testMatch: '*.trial.js',
  outputDir: '../test-results/builder',
  forbidOnly: Boolean(process.env.CI),
  retries: 0,
  timeout: 60_000,
  reporter: 'list',
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'firefox', use: { ...devices['Desktop Firefox'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
};
