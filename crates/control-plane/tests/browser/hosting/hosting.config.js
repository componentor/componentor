// The real thing on one computer (record 0011): the control plane, the program that makes sites, and real sites in Docker.
// It needs the image of the server. From this folder's parent:
//
//   docker build -t componentor-server ../../../..
//   HOSTING_TEST_IMAGE=componentor-server npx playwright test --config hosting/hosting.config.js
//
// The sites ask the control plane who came at `host.docker.internal`, which Docker Desktop and OrbStack have. Nothing
// here contacts componentor.com. The test deletes the site it makes, with its backup.
import { randomBytes } from 'node:crypto';
import { mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { devices } from '@playwright/test';

export const PORT = Number(process.env.BROWSER_TEST_PORT ?? 18450);
const image = process.env.HOSTING_TEST_IMAGE;
if (!image) throw new Error('Set HOSTING_TEST_IMAGE to an image of the server.');
// The test finds it here too. Every process reads this file.
process.env.HOSTING_FOLDER ??= mkdtempSync(join(tmpdir(), 'componentor-hosting-'));
process.env.HOSTING_KEY ??= randomBytes(32).toString('hex');

export default {
  testDir: '.',
  testMatch: '*.program.js',
  outputDir: '../test-results/hosting',
  forbidOnly: Boolean(process.env.CI),
  retries: 0,
  timeout: 5 * 60_000,
  expect: { timeout: 30_000 },
  workers: 1,
  reporter: 'list',
  use: { ...devices[process.env.HOSTING_TEST_BROWSER ?? 'Desktop Chrome'], baseURL: `http://localhost:${PORT}`, actionTimeout: 30_000 },
  webServer: [
    {
      command: 'cargo run --example stand_in -- migrate:fresh --force && cargo run --example stand_in',
      cwd: '../../..',
      url: `http://localhost:${PORT}`,
      timeout: 20 * 60_000,
      env: {
        APP_ENV: 'local',
        APP_KEY: `base64:${randomBytes(32).toString('base64')}`,
        APP_URL: `http://localhost:${PORT}`,
        SERVER_HOST: '127.0.0.1',
        SERVER_PORT: String(PORT),
        STAND_IN_PORT: String(PORT + 1),
        LOG_LEVEL: 'warn',
        DB_CONNECTION: 'default',
        DATABASE_URL: `sqlite://storage/app/browser-${PORT}.sqlite?mode=rwc`,
        DELETED_ACCOUNTS_DIR: join(process.env.HOSTING_FOLDER, 'deleted-accounts'),
        EMAIL_SUPPLIER: '',
        GOOGLE_ANALYTICS_ID: '',
        HOSTING_KEY: process.env.HOSTING_KEY,
        HOSTING_PEOPLE: '*',
        HOSTING_SITE_ADDRESS: 'http://localhost:{port}',
      },
    },
    {
      command: 'cargo run --package componentor-hosting-worker -- begin && cargo run --package componentor-hosting-worker',
      cwd: '../../..',
      // It has no address of its own. It says on its output that it has begun.
      wait: { stderr: /Asking for sites to make/ },
      stderr: 'pipe',
      timeout: 20 * 60_000,
      gracefulShutdown: { signal: 'SIGTERM', timeout: 10_000 },
      env: {
        HOSTING_WITH: 'docker',
        HOSTING_IMAGE: image,
        HOSTING_ASKS: `http://localhost:${PORT}`,
        HOSTING_KEY: process.env.HOSTING_KEY,
        HOSTING_BACKUP_KEY: randomBytes(32).toString('hex'),
        HOSTING_FOLDER: join(process.env.HOSTING_FOLDER, 'backups'),
        HOSTING_SITE_ADDRESS: 'http://localhost:{port}',
        HOSTING_SIGN_IN_FROM: `http://localhost:${PORT}`,
        HOSTING_SIGN_IN_ASKS: `http://host.docker.internal:${PORT}`,
      },
    },
  ],
};
