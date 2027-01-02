// While the version changes, visitors notice nothing (record 0001, Decision 86): no request fails, and no change is lost or
// done twice. By itself, by a command, back again, and with a new version that doesn't work, on every kind of database.
//
//   npx playwright test --config updates/updates.config.js --project visitors
//
// The databases other than SQLite run in containers. `DATABASES="sqlite mysql"` chooses.
import { execFileSync, spawnSync } from 'node:child_process';
import { createHash, randomBytes } from 'node:crypto';
import { chmodSync, cpSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { device, expect, heading, press, saveCodes, test } from '../support.js';
import { connect } from '../tool.js';
import { empty, NAME, PORTS, serve, sign, work } from './places.js';
import { answers, download } from './site.js';
import { Visitors } from './visitors.js';

const LINK = /http\S+\/dashboard\/link#[0-9a-f]{64}/;
const ALL = ['sqlite', 'postgres', 'mysql', 'mariadb'];
const docker = (...words) => execFileSync('docker', words, { encoding: 'utf8' }).trim();

/** A database in a container of its own, and its address. */
async function database(kind) {
  const name = `${NAME}-visitors-${kind}`;
  const clean = () => spawnSync('docker', ['rm', '-f', '-v', name]);
  clean();
  const [port, data, ...words] = {
    postgres: [5432, '/var/lib/postgresql', '-e', 'POSTGRES_PASSWORD=password', '-e', 'POSTGRES_DB=site', 'postgres:18-alpine'],
    mysql: [3306, '/var/lib/mysql', '-e', 'MYSQL_ROOT_PASSWORD=password', '-e', 'MYSQL_DATABASE=site', 'mysql:8.4'],
    mariadb: [3306, '/var/lib/mysql', '-e', 'MARIADB_ROOT_PASSWORD=password', '-e', 'MARIADB_DATABASE=site', 'mariadb:11.8'],
  }[kind];
  docker('run', '-d', '--name', name, '-p', `127.0.0.1::${port}`, '--tmpfs', data, ...words);
  const isThere = {
    postgres: ['pg_isready', '-q', '-h', '127.0.0.1', '-U', 'postgres'],
    mysql: ['mysqladmin', 'ping', '-h', '127.0.0.1', '-ppassword', '--silent'],
    mariadb: ['healthcheck.sh', '--connect', '--innodb_initialized'],
  }[kind];
  await expect.poll(() => spawnSync('docker', ['exec', name, ...isThere]).status, { timeout: 180_000 }).toBe(0);
  const address = docker('port', name).split('\n')[0].replace(/.* /, '');
  return { clean, url: kind === 'postgres' ? `postgres://postgres:password@${address}/site` : `mysql://root:password@${address}/site` };
}

/** The most that the starter and its versions had in memory at once, in megabytes. Copies of one page count once each. */
function watch(pid) {
  const most = { together: 0, one: 0, versions: 0 };
  const look = setInterval(() => {
    const all = execFileSync('ps', ['-axo', 'pid=,ppid=,rss='], { encoding: 'utf8' }).trim().split('\n').map((line) => line.trim().split(/\s+/).map(Number));
    const versions = all.filter(([, parent]) => parent === pid).map(([, , size]) => size / 1024);
    const starter = (all.find(([one]) => one === pid)?.[2] ?? 0) / 1024;
    most.together = Math.max(most.together, Math.round(starter + versions.reduce((sum, size) => sum + size, 0)));
    most.one = Math.max(most.one, Math.round(Math.max(0, ...versions)));
    most.versions = Math.max(most.versions, versions.length);
    most.starter = Math.round(starter);
  }, 200);
  return { most, stop: () => clearInterval(look) };
}

const NO = (port) => `exec python3 -c '
import http.server, os
class No(http.server.BaseHTTPRequestHandler):
  protocol_version = "HTTP/1.1"
  def do_GET(self): self.send_response(500); self.send_header("content-length", "0"); self.end_headers()
server = http.server.HTTPServer(("127.0.0.1", ${port}), No)
os.write(0, b"listening 127.0.0.1:${port} localhost\\n")
server.serve_forever()'`;

for (const [index, kind] of ALL.entries()) {
  test(`nobody notices that the version changes, with ${kind}`, async ({ browser, browserName }) => {
    test.skip(Boolean(process.env.DATABASES) && !process.env.DATABASES.split(' ').includes(kind), 'not asked for');
    test.slow();
    const port = PORTS + 700 + index * 10;
    const folder = empty(join(work, `visitors-${kind}`));
    const github = await serve(folder, port + 5);
    const site = download('0.11.0', { from: github.address, port });
    const release = (version, more) => {
      cpSync(join(work, 'files', `v${version}`), join(folder, `v${version}`), { recursive: true });
      sign(folder, version, more);
    };
    release('0.11.1');
    release('0.12.0', { database: '0.12.0' });
    const server = kind === 'sqlite' ? null : await database(kind);
    if (server) {
      site.settings({ DATABASE_URL: server.url, MIGRATE_ON_START: 'true', APP_KEY: `base64:${randomBytes(32).toString('base64')}`, APP_BASE_PATH: join(site.home, 'Componentor'), APP_URL: `http://localhost:${port}`, DB_CONNECTION: 'default' });
    }
    const baseURL = `http://localhost:${port}`;
    const context = await browser.newContext({ baseURL });
    const page = await context.newPage();
    const running = site.start();
    const memory = watch(running.child.pid);
    let visitors;
    try {
      await answers(port);
      await device(page, browserName);
      await page.goto(site.command('setup').text.match(LINK)[0]);
      await page.getByRole('button', { name: 'English' }).click();
      await heading(page, 'Your site');
      await page.getByLabel('Name of the site').fill('Harbour');
      await page.getByLabel('Your name').fill('Ann');
      await page.getByLabel('Your email address').fill('ann@example.com');
      await press(page, 'Create the site with a passkey');
      await saveCodes(page);
      const { token } = await connect(page, context.request, baseURL, 'Garden Helper');
      await page.goto('/dashboard');
      const made = await page.evaluate(async () => (await fetch('/api/v1/content/post', {
        method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ title: 'Hours', content: { root: [{ type: 'core/paragraph', props: { text: 'Written' } }] } }),
      })).json());
      const cookie = (await page.context().cookies()).map(({ name, value }) => `${name}=${value}`).join('; ');
      // The page itself would be one more visitor, with a live connection that nobody here counts.
      await page.goto('about:blank');

      visitors = new Visitors({ port });
      visitors.begin({ cookie, token, entry: { id: made.id, version: made.version, block: made.content.root[0].id } });
      await expect.poll(() => visitors.isListening).toBe(true);

      const said = [];
      /** Change the version while a picture is on its way, which comes in only after the new one has the visitors. */
      const change = async (to, ...words) => {
        const command = site.commandMeanwhile(...words);
        const picture = visitors.upload(command);
        const { ok, text } = await command;
        expect(ok, text).toBe(true);
        expect(site.state().current).toBe(to);
        expect((await picture)?.status).toBe(201);
        said.push(`${to}: ${visitors.failed.length} failed`);
        // For a while with only this one.
        const { pages } = visitors.counts;
        await expect.poll(() => visitors.counts.pages, { timeout: 120_000 }).toBeGreaterThan(pages + 200);
      };
      await change('0.11.1', 'update', '0.11.1');
      await change('0.12.0', 'update', '--copy-exists');
      await change('0.11.1', 'rollback', '--copy-exists');
      await change('0.12.0', 'update', '--copy-exists');

      // One that answers with errors never gets a visitor.
      const program = join(site.programs, '0.12.9/componentor-server');
      mkdirSync(join(site.programs, '0.12.9'), { recursive: true });
      writeFileSync(program, `#!/bin/sh\n${NO(port + 6)}\n`);
      chmodSync(program, 0o755);
      const state = site.state();
      state.versions.push({ version: '0.12.9', sha256: createHash('sha256').update(readFileSync(program)).digest('hex') });
      state.switch = { id: crypto.randomUUID(), from: '0.12.0', to: '0.12.9', step: 'planned', by_hand: true, migrates: false, undo: false, beside: true };
      writeFileSync(join(site.programs, 'state.json'), JSON.stringify(state));
      await expect.poll(() => { const { last, switch: now } = site.state(); return !now && [last.to, last.worked, last.why?.what]; }, { timeout: 120_000 }).toEqual(['0.12.9', false, 'bad_answer']);

      // Everything that was made is heard about, by the one who listens all the time.
      const { length } = visitors.made;
      const about = ({ id }) => [...visitors.heard.keys()].filter((news) => news.includes(id)).length;
      await expect.poll(() => visitors.made.slice(0, length).filter((one) => !about(one)).length, { timeout: 60_000 }).toBe(0);
      await visitors.end();

      console.log(kind, JSON.stringify({ requests: visitors.counts, longest: visitors.longest, memory: memory.most }));
      expect(visitors.failed, said.join(', ')).toEqual([]);
      expect(visitors.counts['live connections']).toBeGreaterThan(4);
      expect([...visitors.heard.values()].filter((times) => times > 1)).toEqual([]);
      expect(memory.most.versions).toBe(2);
      // Whoever started it notices nothing.
      expect(running.child.exitCode).toBeNull();
      const entry = JSON.parse((await visitors.ask('GET', `/api/v1/entries/${made.id}`)).text);
      expect(entry.content.root[0].props.text).toBe(visitors.written);
      const found = [];
      for (let next = ''; next !== null;) {
        const { status, text } = await visitors.ask('GET', `/api/v1/content/post?limit=100&search=Made${next && `&after=${encodeURIComponent(next)}`}`);
        expect(status, text).toBe(200);
        const list = JSON.parse(text);
        found.push(...list.entries.map(({ title }) => title));
        next = list.next ?? null;
      }
      expect(found.sort()).toEqual(visitors.made.map(({ title }) => title).sort());
    } catch (error) {
      console.log(kind, JSON.stringify(visitors?.failed.slice(0, 20)), running.text.slice(-3000));
      throw error;
    } finally {
      memory.stop();
      await context.close();
      await visitors?.end();
      await site.clean();
      server?.clean();
      await github.close();
    }
  });
}
