// Review of record 0012, Decisions 29-34: what an independent review found on 2026-12-26.
//
//   REAL=<folder with what was released, each in a folder with its version> npx playwright test --config updates/updates.config.js --project no-gap
import { execFileSync, spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { once } from 'node:events';
import { chmodSync, copyFileSync, cpSync, existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { Agent, createServer, request } from 'node:http';
import { connect as open } from 'node:net';
import { dirname, join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { device, expect, heading, press, saveCodes, signOut, test as base } from '../support.js';
import { go } from '../building.js';
import { pack } from '../plugin.js';
import { connect } from '../tool.js';
import { DATABASE, empty, PORTS, serve, sign, system, work } from './places.js';
import { answers, download, startedBy, up } from './site.js';
import { Visitors } from './visitors.js';

const test = base.extend({
  world: async ({}, use, { parallelIndex }) => {
    const port = PORTS + 900 + parallelIndex * 10;
    const folder = empty(join(work, `no-gap-${parallelIndex}`));
    const github = await serve(folder, port + 5);
    const site = download('0.10.0', { from: github.address, port });
    const release = (version, more) => {
      cpSync(join(work, 'files', `v${version}`), join(folder, `v${version}`), { recursive: true });
      sign(folder, version, { database: version === '0.11.0' ? '0.11.0' : DATABASE, ...more });
    };
    await use({ github, site, port, folder, release });
    await site.clean();
    await github.close();
  },
});
test.describe.configure({ mode: 'parallel' });
test.setTimeout(420_000);

const LINK = /http\S+\/dashboard\/link#[0-9a-f]{64}/;
const pause = (ms) => new Promise((done) => { setTimeout(done, ms); });
const programs = (running) => startedBy(running.child.pid);
const children = (running) => programs(running).map((line) => Number(line.split(' ')[0]));

async function begin({ site, port }, options) {
  const running = site.start(options);
  await answers(port, running);
  const said = site.command('setup', '--title', 'Harbour', '--name', 'Ann', '--email', 'ann@example.com');
  expect(said.ok, said.text).toBe(true);
  return running;
}

async function updated(site) {
  const said = await site.commandMeanwhile('update');
  expect(said.ok, said.text).toBe(true);
}

/** Hold the lock of whoever changes the version, as another starter does whose migration takes its time. */
async function lead(site) {
  const child = spawn('python3', ['-Ic', 'import fcntl, sys; f = open(sys.argv[1], "a"); fcntl.flock(f, fcntl.LOCK_EX); print("held", flush=True); sys.stdin.read()', join(site.programs, '.leading')], { stdio: ['pipe', 'pipe', 'inherit'] });
  await once(child.stdout, 'data');
  return () => child.stdin.end();
}

/** One who asks for a page many times on one connection and never reads an answer. */
async function deaf(port) {
  const socket = open(port, '127.0.0.1');
  await once(socket, 'connect');
  socket.on('error', () => {});
  socket.pause();
  socket.write(`GET / HTTP/1.1\r\nHost: localhost:${port}\r\n\r\n`.repeat(5000));
  await pause(5000);
  return socket;
}

test('a site stops while another starter changes the version', async ({ world }) => {
  const { site, release } = world;
  release('0.10.1');
  const running = await begin(world);
  const letGo = await lead(site);
  const asked = site.commandMeanwhile('update');
  try {
    await site.changesTo('0.10.1', asked);
    // It has asked for its turn by now.
    await pause(10_000);
    running.child.kill('SIGTERM');
    const since = performance.now();
    const ended = await Promise.race([running.ended, pause(60_000).then(() => 'still there after a minute')]);
    console.log('stopping took', Math.round(performance.now() - since), 'ms');
    expect(ended).toBe(0);
  } finally {
    letGo();
  }
});

test('a site that ends while another starter changes the version is started again', async ({ world }) => {
  const { site, port, release } = world;
  release('0.10.1');
  const running = await begin(world);
  const letGo = await lead(site);
  const asked = site.commandMeanwhile('update');
  try {
    await site.changesTo('0.10.1', asked);
    await pause(10_000);
    process.kill(children(running)[0], 'SIGKILL');
    // Either its starter starts it again, or it ends so that systemd does.
    const what = await Promise.race([
      running.ended.then(() => 'ended'),
      expect.poll(() => Promise.race([up(port), pause(1000).then(() => 0)]), { timeout: 60_000 }).toBe(200).then(() => 'answers', () => 'nobody answers after a minute, and the starter hasn’t noticed'),
    ]);
    expect(['ended', 'answers']).toContain(what);
  } finally {
    letGo();
  }
});

test('a site that ends while its own starter tries a slow version is started again', async ({ world }) => {
  const { site, port } = world;
  const running = await begin(world);
  const version = '0.11.9';
  const program = join(site.programs, version, 'componentor-server');
  mkdirSync(join(site.programs, version), { recursive: true });
  writeFileSync(program, '#!/bin/sh\nexec sleep 300\n');
  chmodSync(program, 0o755);
  const state = site.state() ?? { launched: '0.10.0', current: '0.10.0', versions: [] };
  state.versions.push({ version, sha256: createHash('sha256').update(readFileSync(program)).digest('hex') });
  state.switch = { id: crypto.randomUUID(), from: '0.10.0', to: version, step: 'planned', by_hand: true, migrates: false, undo: false, beside: true };
  const [old] = children(running);
  writeFileSync(join(site.programs, 'state.json'), JSON.stringify(state));
  await expect.poll(() => programs(running).some((line) => line.includes('sleep')), { timeout: 60_000 }).toBe(true);
  process.kill(old, 'SIGKILL');
  const since = performance.now();
  // Its starter starts it again, or ends so that systemd does.
  await expect.poll(async () => running.child.exitCode !== null || await Promise.race([up(port), pause(1000).then(() => 0)]) === 200, { timeout: 200_000 }).toBe(true);
  const gone = Math.round((performance.now() - since) / 1000);
  console.log('nobody answered for', gone, 's, and the starter ended with', running.child.exitCode);
  expect(gone).toBeLessThan(30);
});

test('a site that ends during a long change of its database is started again before the change is done', async ({ world }) => {
  const { site, port, release } = world;
  release('0.11.0');
  const running = await begin(world);
  const letGo = await lead(site);
  const asked = site.commandMeanwhile('update');
  await site.changesTo('0.11.0', asked);
  // The change can't end before this does.
  const database = new DatabaseSync(join(site.home, 'Componentor/storage/app/database.sqlite'), { timeout: 10_000 });
  database.exec('begin immediate');
  try {
    letGo();
    const changing = () => programs(running).filter((line) => line.includes('migrate'));
    await expect.poll(() => changing().length, { timeout: 60_000 }).toBe(1);
    const [old] = children(running).filter((id) => !changing().some((line) => line.startsWith(`${id} `)));
    process.kill(old, 'SIGKILL');
    const since = performance.now();
    await expect.poll(() => Promise.race([up(port), pause(1000).then(() => 0)]), { timeout: 60_000 }).toBe(200);
    console.log('nobody answered for', Math.round(performance.now() - since), 'ms');
    expect(changing(), 'the change goes on').toHaveLength(1);
    expect(site.state().current).toBe('0.10.0');
  } finally {
    database.exec('commit');
    database.close();
  }
  await expect.poll(() => site.state().current, { timeout: 120_000 }).toBe('0.11.0');
  expect(await up(port)).toBe(200);
});

/** Install one that writes something on every page, and Forms, which comes with the program. */
async function plugins({ site, folder }) {
  const about = { slug: 'mark', name: 'Mark', description: 'Says that it was here.', version: '1.0.0', hooks: { head_tags: { function: 'title' } } };
  const file = join(folder, 'mark.tar.gz');
  // One answer for each page that it's asked about, and here that's always one.
  writeFileSync(file, pack(about, [[{ tag: 'meta', name: 'mark', content: 'here' }]]).buffer);
  for (const words of [[file, '--trust-key'], ['forms']]) {
    const said = await site.commandMeanwhile('plugins:install', ...words, '--yes');
    expect(said.ok, said.text).toBe(true);
  }
}

/** A page with a form, and somebody who fills it in. */
async function withForm({ port }, cookie) {
  const send = (path, body) => ask(port, 'POST', `/api/v1${path}`, { cookie, body: JSON.stringify(body) });
  const question = { type: 'forms/question', props: { label: 'Your name', required: true } };
  const form = { type: 'forms/form', props: { name: 'Contact', button: 'Send', thanks: 'We call you.' }, slots: { default: [question] } };
  const content = { root: [{ type: 'core/section', slots: { default: [form] } }] };
  // A command installed it. The server that runs sees that when it next looks, which is every other second.
  let made;
  await expect.poll(async () => (made = await send('/content/page', { title: 'Ask us', slug: 'ask-us', content })).text, { timeout: 60_000 }).toContain('"version"');
  const page = JSON.parse(made.text);
  const published = await send(`/entries/${page.id}/publish`, { version: page.version });
  expect(published.status, published.text).toBe(200);
  const html = async () => (await ask(port, 'GET', '/ask-us')).text;
  // From the other plugin, which is there too.
  await expect.poll(html, { timeout: 60_000 }).toContain('name="mark" content="here"');
  return {
    html,
    async answer(name) {
      const text = await html();
      const from = text.match(/name="_from" value="([^"]+)"/)[1];
      const field = [...text.matchAll(/<input type="text"[^>]* name="(.{10})"/g)][0][1];
      const answer = await fetch(`http://localhost:${port}/p/forms/send`, { method: 'POST', headers: { 'sec-fetch-site': 'same-origin' }, body: new URLSearchParams({ _from: from, [field]: name }) });
      expect([answer.status, await answer.text()]).toEqual([200, expect.stringContaining('We call you.')]);
    },
  };
}

/** Which version of Forms the site uses, and how many answers it has kept. */
const forms = (site) => {
  const [{ version }] = site.query("select v.version from installed_packages i join package_versions v on v.id = i.version_id where i.slug = 'forms' and i.status = 'on'");
  const [{ real_name: table }] = site.query("select real_name from package_tables where slug = 'forms' and name = 'answers'");
  return [version, site.query(`select count(*) as many from "${table}"`)[0].many];
};

test('plugins are on every page while the site is updated and goes back, and ours go along', async ({ world, browser, browserName }) => {
  const { site, port, release } = world;
  // Nobody has signed the first one. That's enough on a developer's own computer.
  site.settings({ APP_ENV: 'local' });
  const running = site.start();
  await answers(port, running);
  const { context, cookie } = await signedIn(world, browser, browserName);
  await context.close();
  await plugins(world);
  const form = await withForm(world, cookie);
  await form.answer('Ann');
  expect(forms(site)).toEqual(['0.10.0', 1]);
  const page = () => ask(port, 'GET', '/ask-us');
  const without = [];
  let isOver = false;
  let looks = 0;
  const looking = (async () => {
    while (!isOver) {
      const { status, text } = await page();
      if (status !== 200 || !text.includes('name="mark"') || !text.includes('action="/p/forms/send"')) without.push([status, site.state()?.current, text.slice(0, 200)]);
      looks += 1;
      await pause(20);
    }
  })();
  try {
    release('0.11.0');
    await updated(site);
    await expect.poll(() => site.state().current, { timeout: 120_000 }).toBe('0.11.0');
    await expect.poll(() => forms(site), { timeout: 60_000 }).toEqual(['0.11.0', 1]);
    await form.answer('Bo');
    await pause(2000);
    const back = await site.commandMeanwhile('rollback');
    expect(back.ok, back.text).toBe(true);
    expect(site.state().current).toBe('0.10.0');
    await expect.poll(() => forms(site), { timeout: 60_000 }).toEqual(['0.10.0', 2]);
    await form.answer('Cy');
    expect(forms(site)).toEqual(['0.10.0', 3]);
    await pause(2000);
  } finally {
    isOver = true;
    await looking;
  }
  console.log('with a plugin', looks, 'pages');
  expect(without).toEqual([]);
  expect(running.child.exitCode).toBeNull();
});

test('one visitor who never reads an answer doesn’t keep an old version, nor the next update away', async ({ world }) => {
  const { site, port, release } = world;
  release('0.10.1');
  const running = await begin(world, { more: { SERVER_BODY_TIMEOUT: '12' } });
  const visitor = await deaf(port);
  try {
    await updated(site);
    expect(site.state().current).toBe('0.10.1');
    release('0.11.0');
    let is = null;
    site.commandMeanwhile('update').then((said) => { is = said; });
    await expect.poll(() => site.state().current, { timeout: 180_000, message: `the old version is still there: ${programs(running).join(' | ')}` }).toBe('0.11.0');
    await expect.poll(() => is?.ok).toBe(true);
  } finally {
    console.log('at the end:', programs(running), JSON.stringify(site.state().switch), running.text.slice(-600));
    visitor.destroy();
  }
});

test('a site with a visitor who never reads an answer stops when it’s asked to', async ({ world }) => {
  const { site, port, release } = world;
  release('0.10.1');
  const running = await begin(world);
  const visitor = await deaf(port);
  try {
    await updated(site);
    const since = performance.now();
    running.child.kill('SIGTERM');
    const ended = await Promise.race([running.ended, pause(85_000).then(() => 'later than systemd waits')]);
    console.log('stopping took', Math.round(performance.now() - since), 'ms');
    expect(ended).toBe(0);
  } finally {
    visitor.destroy();
  }
});

test('a server that couldn’t follow once follows later', async ({ world }) => {
  const { site, port } = world;
  const one = await begin(world);
  const two = site.start({ at: port + 1 });
  await answers(port + 1);
  // It works, but the second time that it starts, its database can't be reached just then.
  const version = '0.11.9';
  const program = join(site.programs, version, 'componentor-server');
  mkdirSync(join(site.programs, version), { recursive: true });
  writeFileSync(program, `#!/bin/sh
if ! mkdir "$HOME/first" 2>/dev/null && mkdir "$HOME/second" 2>/dev/null; then exit 75; fi
exec python3 -c '
import http.server, os, signal, threading
class Yes(http.server.BaseHTTPRequestHandler):
  protocol_version = "HTTP/1.1"
  def do_GET(self): self.send_response(200); self.send_header("content-length", "0"); self.end_headers()
server = http.server.HTTPServer(("127.0.0.1", 0), Yes)
os.write(0, ("listening 127.0.0.1:%d localhost\\n" % server.server_port).encode())
def hear():
  while True:
    said = os.read(0, 100)
    if not said or b"stop" in said or b"leave" in said: os._exit(0)
threading.Thread(target=hear, daemon=True).start()
server.serve_forever()'
`);
  chmodSync(program, 0o755);
  const state = site.state() ?? { launched: '0.10.0', current: '0.10.0', versions: [] };
  state.versions.push({ version, sha256: createHash('sha256').update(readFileSync(program)).digest('hex') });
  state.switch = { id: crypto.randomUUID(), from: '0.10.0', to: version, step: 'planned', by_hand: true, migrates: false, undo: false, beside: true };
  writeFileSync(join(site.programs, 'state.json'), JSON.stringify(state));
  await expect.poll(() => site.state().current, { timeout: 90_000 }).toBe(version);
  const both = () => [one, two].map((server) => programs(server).some((line) => line.includes('http.server')));
  try {
    await expect.poll(both, { timeout: 150_000 }).toEqual([true, true]);
  } finally {
    console.log(both(), one.text.slice(-500), two.text.slice(-500));
  }
});

/** Somebody signed in, as a program that has their cookie. `real` is the program that runs, when it isn't the one of the site. */
async function signedIn({ site, port }, browser, browserName, real = site.program) {
  const baseURL = `http://localhost:${port}`;
  const context = await browser.newContext({ baseURL });
  const page = await context.newPage();
  await device(page, browserName);
  await page.goto(site.commandOf(real, 'setup').text.match(LINK)[0]);
  await page.getByRole('button', { name: 'English' }).click();
  await heading(page, 'Your site');
  await page.getByLabel('Name of the site').fill('Harbour');
  await page.getByLabel('Your name').fill('Ann');
  await page.getByLabel('Your email address').fill('ann@example.com');
  await press(page, 'Create the site with a passkey');
  await saveCodes(page);
  await page.goto('/dashboard');
  const made = await page.evaluate(async () => (await fetch('/api/v1/content/post', {
    method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ title: 'Hours', content: { root: [{ type: 'core/paragraph', props: { text: 'Written' } }] } }),
  })).json());
  const cookie = (await context.cookies()).map(({ name, value }) => `${name}=${value}`).join('; ');
  return { context, cookie, made };
}

function ask(port, method, path, { cookie, body, agent, token } = {}) {
  const since = performance.now();
  return new Promise((done) => {
    const asked = request({ host: '127.0.0.1', port, method, path, agent, headers: { host: `localhost:${port}`, ...(token && { authorization: `Bearer ${token}`, 'mcp-protocol-version': '2025-11-25', accept: 'application/json, text/event-stream' }), ...(cookie && { cookie, origin: `http://localhost:${port}`, 'sec-fetch-site': 'same-origin' }), ...(body && { 'content-type': 'application/json', 'content-length': Buffer.byteLength(body) }) } }, (answer) => {
      let text = '';
      answer.setEncoding('utf8').on('data', (piece) => { text += piece; }).on('end', () => done({ status: answer.statusCode, text, headers: answer.headers, ms: Math.round(performance.now() - since) }));
    });
    asked.on('error', (error) => done({ status: 0, text: String(error), ms: Math.round(performance.now() - since) })).end(body);
  });
}

for (const [seconds, many] of [[10, 25], [45, 3]]) {
  test(`while the database changes for ${seconds} seconds, ${many} who save wait, and visitors don’t`, async ({ world, browser, browserName }) => {
    const { site, port } = world;
    site.start();
    await answers(port);
    const { context, cookie } = await signedIn(world, browser, browserName);
    await context.close();
    // As the migration of a large site does.
    const database = new DatabaseSync(join(site.home, 'Componentor/storage/app/database.sqlite'), { timeout: 10_000 });
    database.exec('begin immediate');
    const ended = pause(seconds * 1000).then(() => { database.exec('commit'); database.close(); });
    const saves = Array.from({ length: many }, (_, index) => ask(port, 'POST', '/api/v1/content/post', { cookie, body: JSON.stringify({ title: `Kept ${index}` }) }));
    await pause(1000);
    const pages = [];
    for (const until = performance.now() + (seconds - 3) * 1000; performance.now() < until;) {
      // Whoever reads never waits for those who save, also when signed in.
      for (const path of ['/', '/dashboard', '/dashboard/content/post', '/api/v1/content/post']) pages.push({ path, ...await ask(port, 'GET', path, path === '/' ? {} : { cookie }) });
      await pause(100);
    }
    await ended;
    const saved = await Promise.all(saves);
    await pause(5000);
    const kept = site.query("select count(*) as many from posts where title like 'Kept %'")[0].many;
    const answered = saved.filter(({ status }) => status > 0 && status < 400).length;
    console.log(seconds, 'saves', JSON.stringify(saved.map(({ status, ms }) => [status, ms])), 'kept', kept, 'pages', pages.length, 'slow', JSON.stringify(pages.filter(({ ms }) => ms > 500).map(({ path, ms }) => [path, ms])), 'not 200:', pages.filter(({ status }) => status !== 200).length, saved.find(({ status }) => status >= 400)?.text.slice(0, 200));
    expect(kept, 'what was said to be saved is there once, and nothing else').toBe(answered);
    expect(pages.filter(({ status }) => status !== 200).length).toBe(0);
    expect(Math.max(...pages.map(({ ms }) => ms))).toBeLessThan(3000);
    expect(answered).toBe(many);
  });
}

/** Something in front that has a few lines to the site and uses them for everybody, each answer a little late. */
async function front(port, to) {
  const agent = new Agent({ keepAlive: true, maxSockets: 8 });
  const server = createServer((from, answer) => {
    setTimeout(() => {
      const asked = request({ host: '127.0.0.1', port: to, method: from.method, path: from.url, headers: from.headers, agent }, (said) => {
        const { connection, 'keep-alive': _, ...headers } = said.headers;
        answer.writeHead(said.statusCode, headers);
        said.pipe(answer);
      });
      asked.on('error', () => { if (!answer.headersSent) answer.writeHead(502); answer.end('front'); });
      from.pipe(asked);
    }, 60);
  });
  // This test stands still at times. Then a line that the visitors use would be five seconds old, and be closed under them.
  server.keepAliveTimeout = 0;
  await new Promise((done) => { server.listen(port, '127.0.0.1', done); });
  return () => { server.close(); server.closeAllConnections(); agent.destroy(); };
}

test('steady visitors, directly and through something slow in front, notice nothing', async ({ world, browser, browserName }) => {
  const { site, port, release } = world;
  release('0.10.1');
  const running = site.start();
  await answers(port, running);
  const { context, cookie, made } = await signedIn(world, browser, browserName);
  await context.close();
  const close = await front(port + 3, port);
  const direct = new Visitors({ port });
  const slow = new Visitors({ port: port + 3 });
  direct.look();
  slow.look();
  slow.look();
  let saves = 0;
  let isOver = false;
  const said = [];
  const saver = (async () => {
    while (!isOver) {
      const answer = await ask(port, 'POST', '/api/v1/content/post', { cookie, body: JSON.stringify({ title: `Steady ${saves}` }) });
      if (answer.status >= 400 || !answer.status) said.push(answer);
      saves += 1;
      await pause(150);
    }
  })();
  // What a worker or another program of the site has open.
  const held = new Set();
  const look = setInterval(() => {
    for (const version of children(running)) {
      let grand = [];
      try { grand = execFileSync('pgrep', ['-P', String(version)], { encoding: 'utf8' }).trim().split('\n'); } catch { /* None. */ }
      for (const pid of grand) {
        try {
          for (const line of execFileSync('lsof', ['-nP', '-a', '-p', pid, '-iTCP'], { encoding: 'utf8' }).trim().split('\n').slice(1)) held.add(line);
        } catch { /* It has none. */ }
      }
    }
  }, 300);
  try {
    await pause(3000);
    await updated(site);
    await pause(10_000);
    release('0.11.0');
    await updated(site);
    await pause(10_000);
    expect((await site.commandMeanwhile('rollback')).ok).toBe(true);
    await pause(10_000);
  } finally {
    clearInterval(look);
    isOver = true;
    await Promise.all([direct.end(), slow.end(), saver]);
    close();
  }
  console.log('direct', JSON.stringify([direct.counts, direct.longest]), 'in front', JSON.stringify([slow.counts, slow.longest]), 'saves', saves, 'held', [...held], made.id);
  expect([direct.failed, slow.failed, said]).toEqual([[], [], []]);
  expect(site.query("select count(*) as many from posts where title like 'Steady %'")[0].many).toBe(saves);
  expect([...held]).toEqual([]);
});

/** A Mac looks through each new program before its first start, one after another. With others ahead, that takes longer than a
 * starter waits. An update has done it before it asks for the change, and so does what these tests write down themselves. */
const startOnce = (program) => execFileSync(program, ['about-this-program'], { env: { HOME: dirname(program), PATH: process.env.PATH } });

/** A released version, if `REAL` has it. */
const released = (version) => {
  const file = join(process.env.REAL ?? '', version, `componentor-${version}-${system}.tar.gz`);
  test.skip(!process.env.REAL || !existsSync(file), `REAL has no ${version}`);
  return file;
};

for (const old of ['0.2.0', '0.2.1', '0.2.2', '0.3.1', '0.4.0', '0.4.1', '0.5.0', '0.6.0', '0.7.0', '0.8.0', '0.9.0']) test(`the released ${old} starts 0.10.1 and 0.11.0, and goes back to itself`, async ({ world }) => {
  const file = released(old);
  const { site, port, folder } = world;
  const own = join(site.folder, 'real');
  mkdirSync(own);
  execFileSync('tar', ['-xzf', file, '-C', own]);
  const real = join(own, `componentor-${old}`, 'componentor-server');
  startOnce(real);
  const command = (...words) => execFileSync(real, words, { cwd: site.home, env: { HOME: site.home, PATH: process.env.PATH, COMPONENTOR_CONTACT: 'off', UPDATES_FROM: `http://127.0.0.1:${port + 5}` }, encoding: 'utf8' });
  expect(folder).toBeTruthy();
  /** Keep a version as an update does, and ask for it. Our keys aren't in the released one, so no list can. */
  const to = async (from, version, more) => {
    const state = site.state() ?? { launched: old, current: old, versions: [] };
    // An update keeps the one before too.
    for (const kept of [old, version].filter((one) => !state.versions.some((has) => has.version === one))) {
      const program = join(site.programs, kept, 'componentor-server');
      mkdirSync(join(site.programs, kept), { recursive: true });
      copyFileSync(kept === old ? real : site.unpack(kept), program);
      chmodSync(program, 0o755);
      startOnce(program);
      state.versions.push({ version: kept, sha256: createHash('sha256').update(readFileSync(program)).digest('hex') });
    }
    state.switch = { id: crypto.randomUUID(), from, to: version, step: 'planned', by_hand: true, migrates: true, undo: true, copies: true, ...more };
    writeFileSync(join(site.programs, 'state.json'), JSON.stringify(state));
    await expect.poll(() => { const { current, last, switch: now } = site.state(); return now ? now.step : [current, last?.why ?? null]; }, { timeout: 150_000 }).toEqual([version, null]);
    await answers(port);
  };
  const tables = () => site.query("select name from sqlite_master where name in ('menus', 'saves', 'old_addresses', 'installed_packages', 'only_in_two') order by name").map(({ name }) => name);
  const first = site.start({ with: real });
  try {
    await answers(port);
    command('setup', '--title', 'Harbour', '--name', 'Ann', '--email', 'ann@example.com');
    const before = tables();
    await to(old, '0.10.1');
    const with3 = tables();
    await to('0.10.1', '0.11.0');
    expect(tables()).toContain('only_in_two');
    await to('0.11.0', '0.10.1');
    expect(tables()).toEqual(with3);
    await to('0.10.1', old);
    expect(tables()).toEqual(before);
    expect(first.child.exitCode).toBeNull();
    expect(command('--version')).toContain(old);
    first.child.kill('SIGTERM');
    await first.ended;
    // And a new starter, with the site at 0.11.0 in a database that 0.10.1 leaves as it is, then the old starter again.
    const now = site.start({ with: site.unpack('0.11.0') });
    await answers(port);
    await expect.poll(() => tables()).toContain('only_in_two');
    const { current } = site.state();
    expect(current).toBe('0.11.0');
    const back = await site.commandMeanwhile('rollback', '0.10.1');
    console.log('rollback', back.text.slice(-500));
    expect(site.state().current).toBe('0.10.1');
    now.child.kill('SIGTERM');
    await now.ended;
    const again = site.start({ with: real });
    await answers(port);
    expect(site.state().current).toBe('0.10.1');
    // The way that 0.10.1 writes down, for a starter that doesn't know all of it.
    const last = await new Promise((done) => {
      const child = spawn(real, ['rollback', old], { cwd: site.home, env: { HOME: site.home, PATH: process.env.PATH, COMPONENTOR_CONTACT: 'off', UPDATES_FROM: `http://127.0.0.1:${port + 5}` } });
      let text = '';
      for (const from of [child.stdout, child.stderr]) from.on('data', (piece) => { text += piece; });
      child.on('close', (code) => done([code, text]));
    });
    console.log('rollback to', old, last, again.text.slice(-800), JSON.stringify(site.state()));
    await answers(port);
    expect(site.state().current).toBe(old);
    expect(tables()).toEqual(before);
  } catch (error) {
    console.log(first.text, JSON.stringify(site.state()));
    throw error;
  }
});

// A version runs beside the minor version before it, and no older one (0012, Decision 16).
for (const before of ['0.9.0']) test(`the released ${before} and 0.10.0 answer side by side from one database, there and back, and a built page stays whole`, async ({ world, browser, browserName }) => {
  const file = released(before);
  const { site, port } = world;
  const own = join(site.folder, 'real');
  mkdirSync(own);
  execFileSync('tar', ['-xzf', file, '-C', own]);
  const real = join(own, `componentor-${before}`, 'componentor-server');
  startOnce(real);
  const programOf = { [before]: real, '0.10.0': site.program };
  /** What `update` and `rollback` write down. Our keys aren't in the released one, so no list can say it. */
  const to = async (from, version, migrates) => {
    const state = site.state() ?? { launched: before, current: before, versions: [] };
    for (const kept of Object.keys(programOf).filter((one) => !state.versions.some((is) => is.version === one))) {
      const program = join(site.programs, kept, 'componentor-server');
      mkdirSync(join(site.programs, kept), { recursive: true });
      copyFileSync(programOf[kept], program);
      chmodSync(program, 0o755);
      startOnce(program);
      state.versions.push({ version: kept, sha256: createHash('sha256').update(readFileSync(program)).digest('hex') });
    }
    state.switch = { id: crypto.randomUUID(), from, to: version, step: 'planned', by_hand: true, migrates, undo: false, copies: true, beside: true };
    writeFileSync(join(site.programs, 'state.json'), JSON.stringify(state));
    await expect.poll(() => { const { current, last, switch: now } = site.state(); return now ? now.step : [current, last?.why ?? null]; }, { timeout: 150_000 }).toEqual([version, null]);
  };
  const first = site.start({ with: real });
  await answers(port, first);
  const { context, cookie, made } = await signedIn(world, browser, browserName, real);
  await context.close();
  const told = async (method, path, body) => {
    const answer = await ask(port, method, `/api/v1${path}`, { cookie, ...(body && { body: JSON.stringify(body) }) });
    expect(answer.status, `${method} ${path}: ${answer.text}`).toBeLessThan(300);
    return JSON.parse(answer.text);
  };

  const visitors = new Visitors({ port });
  visitors.look();
  let saves = 0;
  let isOver = false;
  const refused = [];
  const saver = (async () => {
    while (!isOver) {
      const answer = await ask(port, 'POST', '/api/v1/content/post', { cookie, body: JSON.stringify({ title: `Steady ${saves}` }) });
      if (answer.status >= 400 || !answer.status) refused.push(answer);
      saves += 1;
      await pause(100);
    }
  })();
  try {
    await pause(2000);
    // The new one adds a table, that the one before never asks for.
    await to(before, '0.10.0', true);
    await pause(2000);
    // Motion on a page and in the design, and a save of a window.
    const motion = { seen: 'from-below', speed: 'speed.slow' };
    await told('POST', '/design', { version: (await told('GET', '/design')).version, change: { pages: { change: 'fade' }, speed: { slow: 700 } } });
    const inside = [{ type: 'core/heading', props: { text: 'Side by side', level: 2 }, style: { motion } }, { type: 'core/button', props: { text: 'Order', link: '/order' } }, { type: 'core/rows', props: { field: 'field.stops' }, slots: { default: [{ type: 'core/paragraph', style: { from: { text: '{row.stop}' } } }] } }];
    const page = await told('POST', '/content/page', { title: 'Built', content: { root: [{ type: 'core/progress' }, { type: 'core/section', style: { base: { background: 'color.surface' } }, slots: { default: inside } }] } });
    const block = page.content.root[1].slots.default[0].id;
    const saved = await told('POST', `/entries/${page.id}/edits`, {
      version: page.version, edits: [{ do: 'replace_text', block, text: 'Side by side, saved' }], save: { window: crypto.randomUUID(), number: 1, seen: {} },
    });
    expect(site.query('select count(*) as many from saves')[0].many).toBe(1);
    const { content } = saved.entry;
    // And a footer around every page, such as this one.
    const post = await told('POST', '/content/post', { title: 'Opening hours' });
    const { slug } = await told('POST', `/entries/${post.id}/publish`, { version: post.version });
    const footer = await told('POST', '/content/_template', { title: 'Footer', fields: { part: 'footer' }, content: { root: [{ type: 'core/section', slots: { default: [{ type: 'core/paragraph', props: { text: 'Harbour Street 1' } }] } }] } });
    await told('POST', `/entries/${footer.id}/publish`, { version: footer.version });
    const seen = async () => (await ask(port, 'GET', `/post/${slug}`)).text;
    await expect.poll(seen).toContain('Harbour Street 1');
    expect(await seen()).toContain('Opening hours');

    await to('0.10.0', before, false);
    await pause(2000);
    const without = await seen();
    expect(without).toContain('Opening hours');
    const old = await told('GET', `/entries/${page.id}`);
    expect(old.content).toEqual(content);
    // The one before writes in it, and what it doesn't know stays.
    const edited = await told('POST', `/entries/${page.id}/edits`, { version: old.version, edits: [{ do: 'set_title', title: 'Built, then named' }] });
    expect(edited.entry.content).toEqual(content);
    // It changes a color in the design too.
    const accent = { light: '#224466', dark: '#aaccee' };
    await told('POST', '/design', { version: (await told('GET', '/design')).version, change: { color: { accent } } });

    await to(before, '0.10.0', false);
    await pause(2000);
    expect(await seen()).toContain('Harbour Street 1');
    const again = await told('GET', `/entries/${page.id}`);
    expect([again.title, again.content]).toEqual(['Built, then named', content]);
    const design = await seen();
    for (const kept of ['@view-transition', '#224466']) expect(design).toContain(kept);
    expect(JSON.stringify((await told('GET', '/design')).tokens.speed)).toContain('700');
    expect(first.child.exitCode, 'the starter of the one before did all of it').toBeNull();
  } catch (error) {
    error.message += `\n\nThe site said:\n${first.text.slice(-1500)}\n${JSON.stringify(site.state())}`;
    throw error;
  } finally {
    isOver = true;
    await Promise.all([visitors.end(), saver]);
  }
  console.log('beside', before, JSON.stringify([visitors.counts, visitors.longest]), 'saves', saves, made.id);
  expect([visitors.failed, refused]).toEqual([[], []]);
  expect(site.query("select count(*) as many from posts where title like 'Steady %'")[0].many).toBe(saves);
});

/** A content type of the site's own with one that is written, its design and the page that lists them, as 0.10.0 makes them. */
async function withType({ port }, cookie) {
  const send = async (path, body) => {
    const answer = await ask(port, 'POST', path, { cookie, ...(body && { body: JSON.stringify(body) }) });
    expect(answer.status, `${path}: ${answer.text.slice(0, 500)}`).toBeLessThan(400);
    return answer;
  };
  const api = async (path, body) => JSON.parse((await send(`/api/v1${path}`, body)).text);
  const fields = [
    { name: 'country', label: 'Country', type: 'text' },
    { name: 'days', label: 'Days', type: 'repeater', fields: [{ name: 'where', label: 'Where', type: 'text' }, { name: 'story', label: 'Story', type: 'rich_text' }] },
  ];
  const { name, version } = await api('/content-types', { label: 'Trips', edits: fields.map((field) => ({ do: 'add_field', field })) });
  await api(`/content-types/${name}/publish`, { version });
  const filled = { country: 'Norway', days: [{ where: 'Voss', story: '<paragraph>By <b>boat</b>.</paragraph>' }, { where: 'Bergen' }] };
  const { id } = await api(`/content/${name}`, { title: 'By the fjord', fields: filled });
  const show = async (id) => {
    const { version } = JSON.parse((await ask(port, 'GET', `/api/v1/entries/${id}`, { cookie })).text);
    return (await api(`/entries/${id}/publish`, { version })).slug;
  };
  const pages = [`/${name}/${await show(id)}`];
  for (const what of ['design', 'list']) {
    const { headers } = await send(`/dashboard/types/${name}/${what}`);
    const slug = await show(headers.location.match(/entries\/([^/]+)/)[1]);
    if (what === 'list') pages.push(`/${slug}`);
  }
  return { name, id, pages };
}

for (const old of ['0.9.0']) test(`the released ${old} becomes 0.10.0 while somebody writes in both editors, gets plugins, goes back and comes again: every word is stored once`, async ({ world, browser, browserName }) => {
  const file = released(old);
  const { site, port } = world;
  site.settings({ APP_ENV: 'local' });
  const own = join(site.folder, 'real');
  mkdirSync(own);
  execFileSync('tar', ['-xzf', file, '-C', own]);
  const programOf = { [old]: join(own, `componentor-${old}`, 'componentor-server'), '0.10.0': site.program };
  startOnce(programOf[old]);
  /** What `update` and `rollback` write down. Our keys aren't in the released one, so no list can say it. */
  const to = async (from, version, migrates) => {
    const state = site.state() ?? { launched: old, current: old, versions: [] };
    for (const kept of Object.keys(programOf).filter((one) => !state.versions.some((is) => is.version === one))) {
      const program = join(site.programs, kept, 'componentor-server');
      mkdirSync(join(site.programs, kept), { recursive: true });
      copyFileSync(programOf[kept], program);
      chmodSync(program, 0o755);
      startOnce(program);
      state.versions.push({ version: kept, sha256: createHash('sha256').update(readFileSync(program)).digest('hex') });
    }
    state.switch = { id: crypto.randomUUID(), from, to: version, step: 'planned', by_hand: true, migrates, undo: false, copies: true, beside: true };
    writeFileSync(join(site.programs, 'state.json'), JSON.stringify(state));
    await expect.poll(() => { const { current, last, switch: now } = site.state(); return now ? now.step : [current, last?.why ?? null]; }, { timeout: 150_000 }).toEqual([version, null]);
  };
  const first = site.start({ with: programOf[old] });
  await answers(port, first);
  const { context, cookie, made } = await signedIn(world, browser, browserName, programOf[old]);
  const told = async (method, path, body) => JSON.parse((await ask(port, method, `/api/v1${path}`, { cookie, ...(body && { body: JSON.stringify(body) }) })).text);
  const built = await told('POST', '/content/page', { title: 'Built', content: { root: [{ type: 'core/section', slots: { default: [{ type: 'core/paragraph', props: { text: 'Built' } }] } }] } });

  // Two windows that stay open the whole time, with the scripts of the released one.
  const [post, page] = [await context.newPage(), await context.newPage()];
  await post.goto(`/dashboard/entries/${made.id}`);
  await expect(post.locator('c-editor[data-ready]')).toBeAttached();
  await go(page, built.id);
  const windows = [
    { window: post, id: made.id, line: post.locator('[data-text] [data-block]').first(), words: [] },
    { window: page, id: built.id, line: page.frameLocator('.build-frame').locator('p[data-block]').first(), words: [] },
  ];
  for (const { window, line } of windows) {
    await window.bringToFront();
    await line.dblclick();
    await window.keyboard.press(process.platform === 'darwin' ? 'Meta+ArrowRight' : 'End');
  }
  const visitors = new Visitors({ port });
  visitors.look();
  let isOver = false;
  const writing = Promise.all(windows.map(async ({ window, words }, at) => {
    while (!isOver) {
      const word = `w${at}n${words.length}q`;
      words.push(word);
      await window.keyboard.type(` ${word}`, { delay: 15 });
    }
  }));
  const during = [];
  let form = null;
  let type = null;
  let written;
  const without = [];
  let looks = 0;
  // The pages of the type of its own, which both versions show.
  const trips = { looks: 0, wrong: [] };
  const travelling = (async () => {
    while (!isOver) {
      for (const path of type?.pages ?? []) {
        const { status, text } = await ask(port, 'GET', path);
        trips.looks += 1;
        if (status !== 200 || !text.includes('By the fjord')) trips.wrong.push([path, status, site.state()?.current, text.slice(0, 200)]);
      }
      await pause(20);
    }
  })();
  const looking = (async () => {
    // The change is written down first. Then the new one opens, and the one before may answer until it hears of that.
    let hasOpened = false;
    while (!isOver) {
      const isNew = () => Boolean(form) && site.state().current === '0.10.0' && !site.state().switch;
      const before = isNew();
      const { text } = await ask(port, 'GET', '/ask-us');
      const isWhole = text.includes('name="mark"') && text.includes('action="/p/forms/send"');
      hasOpened = before && isNew() && (hasOpened || isWhole);
      if (hasOpened) looks += 1;
      if (hasOpened && !isWhole) without.push(text.slice(0, 300));
      await pause(20);
    }
  })();
  try {
    for (const [from, version, migrates] of [[old, '0.10.0', true], ['0.10.0', old, false], [old, '0.10.0', false]]) {
      await pause(3000);
      const before = windows.map(({ words }) => words.length);
      await to(from, version, migrates);
      during.push(windows.map(({ words }, at) => words.length - before[at]));
      if (version === '0.10.0' && !form) {
        await plugins(world);
        const made = await withForm(world, cookie);
        await made.answer('Ann');
        form = made;
        type = await withType(world, cookie);
        written = await told('GET', `/entries/${type.id}`);
        const { text } = await ask(port, 'GET', type.pages[0]);
        for (const word of ['Norway', 'Voss', '<strong>boat</strong>', 'Bergen']) expect(text).toContain(word);
      } else if (version === old) {
        // It has the plugins too, and the form of the newer one still works there.
        expect(await form.html()).toContain('Ask us');
        // Somebody goes on writing in the type of the newer one. The one before doesn't show a list with formatted text in it, and
        // it's there again below.
        const { version, fields } = await told('GET', `/entries/${type.id}`);
        expect(fields.country).toBe('Norway');
        const { entry } = await told('POST', `/entries/${type.id}/edits`, { version, edits: [{ do: 'set_title', title: 'By the fjord, twice' }] });
        expect(entry.title).toBe('By the fjord, twice');
        await told('POST', `/entries/${type.id}/publish`, { version: entry.version });
      }
    }
    await pause(3000);
    expect(first.child.exitCode, 'the starter of the released one did all of it').toBeNull();
  } catch (error) {
    error.message += `\n\nThe site said:\n${first.text.slice(-1500)}\n${JSON.stringify(site.state())}`;
    throw error;
  } finally {
    isOver = true;
    await Promise.all([visitors.end(), writing, looking, travelling]);
  }
  for (const { window, id, words } of windows) {
    await expect(window.locator('[data-save]')).toHaveAttribute('data-save', 'saved');
    const text = JSON.stringify((await told('GET', `/entries/${id}`)).content);
    expect(words.filter((word) => text.split(word).length !== 2), text).toEqual([]);
  }
  console.log('written', windows.map(({ words }) => words.length), 'while it changed', JSON.stringify(during), JSON.stringify([visitors.counts, visitors.longest]));
  expect(visitors.failed).toEqual([]);
  console.log('with plugins', looks, 'pages');
  expect(without).toEqual([]);
  expect(looks).toBeGreaterThan(20);
  await form.answer('Bo');
  expect(forms(site)).toEqual(['0.10.0', 2]);
  console.log('of the type', trips.looks, 'pages');
  expect(trips.wrong).toEqual([]);
  expect(trips.looks).toBeGreaterThan(100);
  expect((await told('GET', `/entries/${type.id}`)).fields).toEqual(written.fields);
  const { text: trip } = await ask(port, 'GET', type.pages[0]);
  for (const word of ['twice', 'Norway', 'Voss', '<strong>boat</strong>', 'Bergen']) expect(trip).toContain(word);
  // Its form is whole, and can be changed.
  const more = await told('POST', `/content-types/${type.name}/change`, { edits: [{ do: 'add_field', field: { name: 'price', label: 'Price', type: 'number' } }] });
  expect(JSON.stringify(more)).toContain('"price"');
  for (const some of during) expect(Math.min(...some), 'somebody wrote while the version changed').toBeGreaterThan(0);
  // What opens now has the scripts of 0.10.0, and goes on in the same text.
  await post.reload();
  await expect(post.locator('c-editor[data-ready]')).toBeAttached();
  await windows[0].line.click();
  await post.keyboard.type('and on');
  await expect.poll(async () => JSON.stringify((await told('GET', `/entries/${made.id}`)).content)).toContain('and on');
  await context.close();
});

/** Somebody who has asked for a page and keeps the connection. The version before answers once more there, and says that it is the last time. */
async function line(port) {
  const agent = new Agent({ keepAlive: true, maxSockets: 1 });
  expect((await ask(port, 'GET', '/', { agent })).headers.connection).not.toBe('close');
  return async (method, path, options) => {
    const answer = await ask(port, method, path, { ...options, agent });
    agent.destroy();
    expect(answer.headers?.connection, `the version before answers: ${JSON.stringify(answer)}`).toBe('close');
    return answer.status;
  };
}

test('what is taken away in the new version is gone at once in the one before, and they count together', async ({ world, browser, browserName }) => {
  const { site, port, release } = world;
  release('0.10.1');
  // The connections below wait until the version has changed. It closes them after 75 seconds without a request otherwise,
  // and then the new version gets what they ask for.
  site.start({ more: { SERVER_IDLE_TIMEOUT: '900' } });
  await answers(port);
  const { context, cookie } = await signedIn(world, browser, browserName);
  const page = await context.newPage();
  const { token } = await connect(page, context.request, `http://localhost:${port}`, 'Garden Helper');
  const tool = ['POST', '/mcp', { token, body: JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name: 'get_site', arguments: {} } }) }];
  const save = ['POST', '/api/v1/content/post', { cookie, body: JSON.stringify({ title: 'Opening hours' }) }];
  const agent = new Agent({ keepAlive: true, maxSockets: 1 });
  let calls = 0;
  for (; calls < 200; calls += 1) expect((await ask(port, ...tool.slice(0, 2), { ...tool[2], agent })).status).toBe(200);
  agent.destroy();
  const before = [];
  for (let one = 0; one < 5; one += 1) before.push(await line(port));

  await updated(site);
  expect(await before[0](...save), 'nothing is taken away yet').toBe(201);
  let status = 200;
  while (status === 200) {
    ({ status } = await ask(port, ...tool));
    if (status === 200) calls += 1;
  }
  expect(status).toBe(429);
  expect(calls, 'the limit is for both together').toBeLessThanOrEqual(300);
  expect(await before[1](...tool)).toBe(429);

  await page.goto('/dashboard/settings');
  await page.locator('form[action$="/end"] button').first().click();
  await expect(page.getByText('Garden Helper is disconnected')).toBeVisible();
  expect(await before[2](...tool), 'the tool is disconnected').toBe(401);

  site.query('delete from user_roles');
  expect(await before[3](...save), 'nothing may be done any more').toBe(403);

  await signOut(page, 'Ann');
  expect(await before[4]('GET', '/api/v1/content/post?status=draft', { cookie }), 'signed out').toBe(401);
  await context.close();
});
