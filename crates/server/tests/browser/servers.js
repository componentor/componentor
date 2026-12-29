// The servers that the tests start, and what the tests need to know about them.
import { fileURLToPath } from 'node:url';

export const PORT = Number(process.env.BROWSER_TEST_PORT ?? 18600);

/** The site that is set up already, and its first administrator. */
export const SITE = { title: 'Harbour Workshop', name: 'Ann Example', email: 'ann@example.com' };

const crate = new URL('../../', import.meta.url);
export const CRATE = fileURLToPath(crate);
export const databaseOf = (port) => fileURLToPath(new URL(`storage/app/browser-${port}.sqlite`, crate));

// The same in every process, so that a test can run a command for a server that runs already.
export const APP_KEY = Buffer.alloc(32, 'only for tests');

/** Every setting that a result could depend on, because the server also reads a developer's own .env. */
export const serverEnv = (port) => ({
  APP_ENV: 'local',
  APP_KEY: `base64:${APP_KEY.toString('base64')}`,
  APP_URL: `http://localhost:${port}`,
  SERVER_HOST: '127.0.0.1',
  SERVER_PORT: String(port),
  LOG_LEVEL: 'warn',
  DB_CONNECTION: 'default',
  DATABASE_URL: `sqlite://${databaseOf(port)}?mode=rwc`,
  // Less than usual, so that a test can choose a picture that is too large without making 50 million pixels.
  PICTURE_MAX_MEGABYTES: '2',
  PICTURE_MAX_MEGAPIXELS: '2',
  // Every test says it's another visitor, or they would use up each other's tries.
  TRUSTED_PROXIES: '127.0.0.1,::1',
  SIGN_IN_FROM: '',
  SIGN_IN_ASKS: '',
  SIGN_IN_SITE: '',
});

/** Where each browser has a site of its own, for the tests that change the design of all of it. */
export const designPort = ({ config, project }) => (process.env.BROWSER_TEST_URL ? PORT : PORT + 13 + config.projects.findIndex(({ name }) => name === project.name));

/** The same for the tests that choose a front page, which begin with a site without any page. */
export const frontPort = ({ config, project }) => (process.env.BROWSER_TEST_URL ? PORT : PORT + 16 + config.projects.findIndex(({ name }) => name === project.name));
/** And for those that change what is around every page. */
export const templatesPort = (info) => (process.env.BROWSER_TEST_URL ? PORT : designPort(info) + 6);

/** For a site that is signed in to from componentor.com, which from-there.spec.js plays. */
export const SITE_THERE = '018f0000-0000-7000-8000-00000000000a';
export const thereEnv = (index) => ({ SIGN_IN_FROM: `http://127.0.0.1:${PORT + 7 + index}`, SIGN_IN_SITE: SITE_THERE });
