// The second review of record 0012, Decisions 29-34 (2026-12-26): what an unlucky owner or an unfriendly visitor meets.
//
//   npx playwright test --config updates/updates.config.js --project again
import { execFileSync, spawn } from 'node:child_process';
import { once } from 'node:events';
import { cpSync, existsSync, statSync } from 'node:fs';
import { Agent, request } from 'node:http';
import { connect as open } from 'node:net';
import { join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { photo } from '../pictures.js';
import { device, expect, heading, press, saveCodes, test as base } from '../support.js';
import { DATABASE, empty, NAME, PORTS, serve, sign, work } from './places.js';
import { answers, download, startedBy, up } from './site.js';
import { Visitors } from './visitors.js';

const test = base.extend({
  world: async ({}, use, { parallelIndex }) => {
    const port = PORTS + 800 + parallelIndex * 10;
    const folder = empty(join(work, `again-${parallelIndex}`));
    const github = await serve(folder, port + 5);
    const site = download('0.7.0', { from: github.address, port });
    const release = (version, more) => {
      cpSync(join(work, 'files', `v${version}`), join(folder, `v${version}`), { recursive: true });
      sign(folder, version, { database: version === '0.8.0' ? '0.8.0' : DATABASE, ...more });
    };
    await use({ github, site, port, folder, release });
    await site.clean();
    await github.close();
  },
});
test.describe.configure({ mode: 'parallel' });
test.setTimeout(1_200_000);

const LINK = /http\S+\/dashboard\/link#[0-9a-f]{64}/;
const pause = (ms) => new Promise((done) => { setTimeout(done, ms); });
const programs = (pid) => {
  return startedBy(pid).map((line) => ({ pid: Number(line.split(' ')[0]), line }));
};
const kill = (pid) => { try { process.kill(pid, 'SIGKILL'); return true; } catch { return false; } };
const databaseOf = (site) => join(site.home, 'Componentor/storage/app/database.sqlite');

async function signedIn({ site, port }, browser, browserName) {
  const context = await browser.newContext({ baseURL: `http://localhost:${port}` });
  const page = await context.newPage();
  await device(page, browserName);
  await page.goto(site.command('setup').text.match(LINK)[0]);
  await page.getByRole('button', { name: 'English' }).click();
  await heading(page, 'Your site');
  await page.getByLabel('Name of the site').fill('Harbour');
  await page.getByLabel('Your name').fill('Ann');
  await page.getByLabel('Your email address').fill('ann@example.com');
  await press(page, 'Create the site with a passkey');
  await saveCodes(page);
  const cookie = (await context.cookies()).map(({ name, value }) => `${name}=${value}`).join('; ');
  await context.close();
  return cookie;
}

function ask(port, method, path, { cookie, body, agent, headers = {}, within = 200_000 } = {}) {
  const since = performance.now();
  return new Promise((done) => {
    const over = (answer) => { clearTimeout(late); done({ ...answer, ms: Math.round(performance.now() - since) }); };
    const asked = request({ host: '127.0.0.1', port, method, path, agent, headers: { host: `localhost:${port}`, ...(cookie && { cookie, origin: `http://localhost:${port}`, 'sec-fetch-site': 'same-origin' }), ...(body && { 'content-type': 'application/json', 'content-length': Buffer.byteLength(body) }), ...headers } }, (answer) => {
      const pieces = [];
      answer.on('data', (piece) => pieces.push(piece)).on('error', (error) => over({ status: 0, text: String(error) })).on('end', () => over({ status: answer.statusCode, text: Buffer.concat(pieces).toString(), headers: answer.headers }));
    });
    const late = setTimeout(() => asked.destroy(new Error('late')), within);
    asked.on('error', (error) => over({ status: 0, text: String(error) })).end(body);
  });
}
const save = (port, cookie, title) => ask(port, 'POST', '/api/v1/content/post', { cookie, body: JSON.stringify({ title }) });

async function upload(port, cookie, note) {
  // Notes of more than some megabytes aren't read, so a larger one is a real photo.
  const { buffer } = photo('large.png', note > 8_000_000 ? { width: 3600, height: 2700, noise: true } : { note });
  const answer = await new Promise((done, fail) => {
    const asked = request({ host: '127.0.0.1', port, method: 'POST', path: '/api/v1/media?name=large.png', headers: { host: `localhost:${port}`, cookie, origin: `http://localhost:${port}`, 'sec-fetch-site': 'same-origin', 'content-type': 'image/png', 'content-length': buffer.length } }, (said) => {
      let text = '';
      said.on('data', (piece) => { text += piece; }).on('end', () => done({ status: said.statusCode, text }));
    });
    asked.on('error', fail).end(buffer);
  });
  expect(answer.status, answer.text).toBe(201);
  const said = JSON.parse(answer.text);
  return { id: (said.picture ?? said.media ?? said.entry ?? said).id, size: buffer.length };
}

async function deaf(port) {
  const socket = open(port, '127.0.0.1');
  await once(socket, 'connect');
  socket.on('error', () => {});
  socket.pause();
  socket.write(`GET / HTTP/1.1\r\nHost: localhost:${port}\r\n\r\n`.repeat(5000));
  await pause(5000);
  return socket;
}

async function begin({ site, port }) {
  const running = site.start();
  await answers(port, running);
  const said = site.command('setup', '--title', 'Harbour', '--name', 'Ann', '--email', 'ann@example.com');
  expect(said.ok, said.text).toBe(true);
  return running;
}

/** Bytes that are only in the log beside the database. */
const beside = (site) => (existsSync(`${databaseOf(site)}-wal`) ? statSync(`${databaseOf(site)}-wal`).size : 0);

test('a site that stops leaves its database in one file, also right after a change and with somebody who does not read', async ({ world }) => {
  const { site, port, release } = world;
  release('0.7.1');
  let running = await begin(world);
  const left = [];
  let to = 'update';
  for (let round = 0; round < 40; round += 1) {
    // Somebody whose browser keeps a line, so that the version before is still there at the stop.
    const agent = new Agent({ keepAlive: true, maxSockets: 4 });
    await Promise.all([0, 1, 2, 3].map(() => ask(port, 'GET', '/', { agent })));
    const stuck = round % 5 === 4 ? await deaf(port) : null;
    const said = await site.commandMeanwhile(to);
    expect(said.ok, said.text).toBe(true);
    to = to === 'update' ? 'rollback' : 'update';
    const versions = programs(running.child.pid).length;
    const since = performance.now();
    running.child.kill('SIGTERM');
    expect(await running.ended).toBe(0);
    left.push([versions, Boolean(stuck), Math.round(performance.now() - since), beside(site)]);
    agent.destroy();
    stuck?.destroy();
    running = site.start();
    await answers(port, running);
  }
  console.log('versions, deaf, ms, bytes beside', JSON.stringify(left));
  expect(left.filter(([, , , bytes]) => bytes > 0)).toEqual([]);
});

test('while the database changes, every page answers, whatever others try to write', async ({ world, browser, browserName }) => {
  const { site, port } = world;
  const running = site.start();
  await answers(port, running);
  const cookie = await signedIn(world, browser, browserName);
  const picture = await upload(port, cookie, 1000);
  const made = JSON.parse((await save(port, cookie, 'Hours')).text);
  const open = ['/', '/up', '/nothing-here', '/sitemap.xml', '/robots.txt', '/feed', '/dashboard/sign-in', '/dashboard/sign-in/code', '/dashboard/invitation', '/start.css', '/fonts/instrument-sans.woff2', '/.well-known/oauth-authorization-server'];
  const inside = ['/dashboard', '/dashboard/content/post', `/dashboard/entries/${made.id}`, `/dashboard/entries/${made.id}/history`, `/dashboard/entries/${made.id}/preview`, '/dashboard/content/media', `/dashboard/media/${picture.id}`, '/dashboard/settings', '/dashboard/settings/updates', '/dashboard/log', '/dashboard/users', '/dashboard/profile', '/dashboard/menus', '/dashboard/confirm', `/api/v1/entries/${made.id}`, '/api/v1/content/post', '/api/v1/media', `/api/v1/media/${picture.id}`];
  const all = [...open.map((path) => [path, {}]), ...inside.map((path) => [path, { cookie }])];
  const before = new Map();
  for (const [path, who] of all) before.set(path, (await ask(port, 'GET', path, who)).status);
  const database = new DatabaseSync(databaseOf(site), { timeout: 10_000 });
  database.exec('begin immediate');
  const others = [];
  // Strangers and tools who make the site write.
  for (let one = 0; one < 60; one += 1) {
    others.push(ask(port, 'POST', '/oauth/register', { body: JSON.stringify({ client_name: `T${one}`, redirect_uris: ['http://127.0.0.1:1/callback'] }) }));
    others.push(ask(port, 'POST', '/mcp', { headers: { authorization: 'Bearer nothing' }, body: '{"jsonrpc":"2.0","id":1,"method":"tools/list"}' }));
    others.push(save(port, cookie, `Many ${one}`));
  }
  await pause(3000);
  const slow = [];
  for (let round = 0; round < 3; round += 1) {
    await Promise.all(all.map(async ([path, who]) => {
      const answer = await ask(port, 'GET', path, { ...who, within: 15_000 });
      if (answer.status !== before.get(path) || answer.ms > 5000) slow.push([path, before.get(path), answer.status, answer.ms, answer.text.slice(0, 80)]);
    }));
  }
  database.exec('commit');
  database.close();
  const said = await Promise.all(others);
  console.log('before', JSON.stringify([...before]), 'different', JSON.stringify(slow), 'others', JSON.stringify(said.reduce((sum, { status }) => ({ ...sum, [status]: (sum[status] ?? 0) + 1 }), {})));
  expect(slow).toEqual([]);
  const kept = site.query("select count(*) as many from posts where title like 'Many %'")[0].many;
  expect(kept).toBe(said.filter((one, index) => index % 3 === 2 && one.status === 201).length);
});

test('a site that is killed again while it starts, during a change that waits, is there again', async ({ world }) => {
  const { site, port, release } = world;
  release('0.8.0');
  const running = await begin(world);
  const holder = spawn('python3', ['-Ic', 'import fcntl, sys; f = open(sys.argv[1], "a"); fcntl.flock(f, fcntl.LOCK_EX); print("held", flush=True); sys.stdin.read()', join(site.programs, '.leading')], { stdio: ['pipe', 'pipe', 'inherit'] });
  await once(holder.stdout, 'data');
  site.commandMeanwhile('update');
  try {
    await expect.poll(() => site.state()?.switch?.to, { timeout: 60_000 }).toBe('0.8.0');
    await pause(10_000);
    // As the system does that has too little memory: some of these come before it has said that it listens.
    let killed = 0;
    for (const until = performance.now() + 4000; performance.now() < until;) {
      for (const { pid } of programs(running.child.pid)) killed += Number(kill(pid));
    }
    const since = performance.now();
    const there = async () => running.child.exitCode !== null || await Promise.race([up(port), pause(1000).then(() => 0)]) === 200;
    await expect.poll(there, { timeout: 90_000 }).toBe(true);
    console.log('killed', killed, 'nobody answered for', Math.round(performance.now() - since), 'ms, starter', running.child.exitCode);
  } finally {
    console.log(running.text.slice(-800));
    holder.stdin.end();
  }
});

test('two updates close to each other cut off no upload, no slow download and no save', async ({ world, browser, browserName }) => {
  const { site, port, release } = world;
  release('0.7.1');
  const running = site.start();
  await answers(port, running);
  const cookie = await signedIn(world, browser, browserName);
  const picture = await upload(port, cookie, 8_000_000);
  const visitors = new Visitors({ port });
  visitors.look();
  visitors.cookie = cookie;
  let isOver = false;
  let go;
  const until = new Promise((done) => { go = done; });
  const sending = visitors.upload(until);
  // Somebody who takes 100 KB a second.
  const taken = new Promise((done) => {
    let size = 0;
    const asked = request({ host: '127.0.0.1', port, path: `/api/v1/media/${picture.id}/original`, headers: { host: `localhost:${port}`, cookie } }, (answer) => {
      answer.on('data', async (piece) => { size += piece.length; answer.pause(); await pause(piece.length / 100); answer.resume(); }).on('end', () => done([answer.statusCode, size])).on('error', (error) => done([String(error), size]));
    });
    asked.on('error', (error) => done([String(error), 0])).end();
  });
  let saves = 0;
  const bad = [];
  const saver = (async () => {
    while (!isOver) {
      const answer = await save(port, cookie, `Close ${saves}`);
      saves += 1;
      if (answer.status !== 201) bad.push(answer);
      await pause(50);
    }
  })();
  await pause(1500);
  const at = performance.now();
  const steps = [];
  for (const [word, more] of [['update', '0.7.1'], ['rollback', null], ['update', '0.7.1']]) {
    const said = await site.commandMeanwhile(...[word, more].filter(Boolean));
    steps.push([word, said.ok, site.state().current, programs(running.child.pid).length, Math.round(performance.now() - at)]);
    expect(said.ok, said.text).toBe(true);
  }
  release('0.8.0');
  const last = site.commandMeanwhile('update');
  await pause(15_000);
  steps.push(['0.8.0 after 15 s', site.state().current, programs(running.child.pid).length]);
  go();
  const sent = await sending;
  const down = await taken;
  const said = await last;
  steps.push(['0.8.0', said.ok, site.state().current, Math.round(performance.now() - at)]);
  isOver = true;
  await Promise.all([saver, visitors.end()]);
  console.log(JSON.stringify(steps), 'upload', sent?.status, 'download', JSON.stringify(down), 'of', picture.size, 'saves', saves, 'visitors', JSON.stringify([visitors.counts, visitors.longest]));
  expect([visitors.failed, bad]).toEqual([[], []]);
  expect(sent.status).toBe(201);
  expect(site.query("select count(*) as many from posts where title like 'Close %'")[0].many).toBe(saves);
  expect(down).toEqual([200, picture.size]);
});

test('whatever is killed at whatever moment, the site comes back and keeps what it said is saved', async ({ world, browser, browserName }) => {
  const { site, port, release } = world;
  release('0.7.1');
  release('0.8.0');
  let running = site.start();
  await answers(port, running);
  const cookie = await signedIn(world, browser, browserName);
  const kept = [];
  const unsure = new Set();
  let isOver = false;
  let number = 0;
  const saver = async () => {
    while (!isOver) {
      const title = `Safe ${number}`;
      number += 1;
      const answer = await save(port, cookie, title);
      if (answer.status === 201) kept.push(title);
      else unsure.add(title);
      await pause(20);
    }
  };
  const savers = [saver(), saver()];
  const log = [];
  const rounds = Number(process.env.ROUNDS ?? 32);
  // Every second round goes back, so each step comes up on the other way too.

  try {
    for (let round = 0; round < rounds; round += 1) {
      const from = site.state()?.current ?? '0.7.0';
      const words = from === '0.8.0' ? ['rollback'] : ['update'];
      const command = site.commandMeanwhile(...words);
      const shift = Math.floor(round / 16);
      const step = ['planned', 'migrating', 'trying', 'done'][(round + shift) % 4];
      const who = ['starter', 'old', 'new', 'all'][Math.floor(round / 4) % 4];
      const until = performance.now() + 40_000;
      const children = programs(running.child.pid);
      const is = () => { const state = site.state(); return state?.switch?.step ?? (state?.current === from ? null : 'done'); };
      const order = ['planned', 'migrating', 'trying', 'done'];
      let seen = null;
      while (performance.now() < until) {
        try { seen = is(); } catch { seen = null; }
        if (seen && order.indexOf(seen) >= order.indexOf(step)) break;
        await pause(3);
      }
      await pause(Math.random() * (step === 'done' ? 300 : 150));
      const now = programs(running.child.pid);
      const news = now.filter(({ pid }) => !children.some((old) => old.pid === pid));
      const hit = { starter: [running.child.pid], old: children.map(({ pid }) => pid), new: news.map(({ pid }) => pid), all: [running.child.pid, ...now.map(({ pid }) => pid)] }[who];
      hit.forEach(kill);
      const since = performance.now();
      if (hit.includes(running.child.pid)) await running.ended;
      // As systemd does.
      for (;;) {
        if (running.child.exitCode !== null || running.child.signalCode) {
          running = site.start();
          log.push(`started again after ${Math.round(performance.now() - since)}`);
          await pause(300);
        }
        if (await Promise.race([up(port), pause(2000).then(() => 0)]) === 200) break;
        if (performance.now() - since > 90_000) throw new Error(`gone after ${JSON.stringify([step, who, seen, site.state()])} ${running.text.slice(-1500)}`);
        await pause(100);
      }
      const gone = Math.round(performance.now() - since);
      await command;
      const deadline = performance.now() + 150_000;
      while (site.state()?.switch && performance.now() < deadline) {
        if (running.child.exitCode !== null) running = site.start();
        await pause(200);
      }
      const state = site.state() ?? { current: '0.7.0' };
      log.push([round, step, seen, who, hit.length, `${gone} ms`, from, state.current, state.switch?.step ?? null, state.last?.worked, state.last?.why?.what]);
      expect(state.switch ?? null).toBeNull();
      // One that ends when it isn't on trial takes its starter with it, as after any crash.
      await pause(1000);
      if (running.child.exitCode !== null) running = site.start();
      await answers(port, running);
    }
  } finally {
    isOver = true;
    await Promise.all(savers);
    console.log(log.map((one) => JSON.stringify(one)).join('\n'));
  }
  await answers(port, running);
  const found = new Map();
  for (const { title } of site.query("select title from posts where title like 'Safe %'")) found.set(title, (found.get(title) ?? 0) + 1);
  console.log('saved', kept.length, 'not answered', unsure.size, 'of which kept', [...unsure].filter((title) => found.has(title)).length);
  expect(kept.filter((title) => !found.has(title)), 'lost').toEqual([]);
  expect([...found].filter(([, times]) => times > 1), 'twice').toEqual([]);
  expect(site.query('pragma integrity_check')[0].integrity_check).toBe('ok');
});

/** A client on Linux, where a program hears that there is room again only when a third of what waits has gone. */
const SLOW = `use strict; use IO::Socket::INET;
my ($path, $cookie, $rate, $fast) = @ARGV; $| = 1;
my $s = IO::Socket::INET->new(PeerAddr => '127.0.0.1', PeerPort => 8000) or die;
print $s "GET $path HTTP/1.1\\r\\nHost: localhost\\r\\nCookie: $cookie\\r\\nConnection: close\\r\\n\\r\\n"; $s->flush;
my ($all, $since) = (0, time);
while (1) { my $n = sysread($s, my $b, $all < $fast ? 65536 : int($rate / 10)); last if !$n; $all += $n; select(undef, undef, undef, $n / $rate) if $all >= $fast; }
printf "%d %d\\n", $all, time - $since;`;
for (const [rate, fast, size, delay, patience] of [
  [20_000, 0, 6_000_000, 0, 60], [60_000, 0, 6_000_000, 0, 60], [10_000, 2_000_000, 6_000_000, 0, 60], [4_000, 3_000_000, 6_000_000, 0, 60],
  // The same without the limit, to see that nothing else ends it.
  [4_000, 3_000_000, 6_000_000, 0, 0],
  // A phone far away, which leaves its good network: the system keeps more on its way then.
  [20_000, 6_000_000, 14_000_000, 100, 60], [20_000, 6_000_000, 14_000_000, 100, 0],
]) {
  test(`on Linux, somebody who takes ${rate / 1000} KB a second${fast ? ` after ${fast / 1e6} MB at full speed` : ''}${delay ? ' from far away' : ''} gets a whole file${patience ? '' : ', without the limit'}`, async ({ browser, browserName }, { parallelIndex }) => {
    const port = PORTS + 850 + parallelIndex;
    const id = `${NAME}-slow-${port}`;
    const docker = (...words) => execFileSync('docker', words, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] });
    const clean = () => { try { docker('rm', '-f', '-v', id); } catch { /* None. */ } };
    clean();
    const program = '/download/componentor-0.7.0/componentor-server';
    docker('run', '-d', '--name', id, '--platform', 'linux/arm64', '--cap-add', 'NET_ADMIN', '--publish', `127.0.0.1:${port}:8000`, '--init', '--volume', `${work}:/work:ro`, '--env', `SERVER_BODY_TIMEOUT=${patience}`, '--env', 'COMPONENTOR_CONTACT=off', '--env', 'SERVER_HOST=0.0.0.0', '--env', `APP_URL=http://localhost:${port}`, 'debian:trixie-slim', 'sh', '-c', `mkdir /download && tar -xzf /work/files/v0.7.0/componentor-0.7.0-linux-arm64.tar.gz -C /download; exec ${program} serve`);
    try {
      await answers(port);
      const site = { command: (...words) => ({ text: execFileSync('docker', ['exec', id, program, ...words], { encoding: 'utf8' }) }) };
      const cookie = await signedIn({ site, port }, browser, browserName);
      const picture = await upload(port, cookie, size);
      if (delay) docker('exec', id, 'sh', '-c', `apt-get update -qq && apt-get install -y -qq iproute2 >/dev/null 2>&1 && tc qdisc add dev lo root netem delay ${delay}ms limit 100000`);
      const child = spawn('docker', ['exec', id, 'perl', '-e', SLOW, `/api/v1/media/${picture.id}/original`, cookie, String(rate), String(fast)]);
      let text = '';
      for (const from of [child.stdout, child.stderr]) from.on('data', (piece) => { text += piece; });
      await once(child, 'close');
      console.log(rate, fast, delay, patience, 'got', text.trim(), 'of', picture.size, docker('logs', id).slice(-300));
      expect(Number(text.split(' ')[0])).toBeGreaterThanOrEqual(picture.size);
    } finally {
      clean();
    }
  });
}

test('two servers with one folder change one after another, and visitors of neither notice', async ({ world, browser, browserName }) => {
  const { site, port, release } = world;
  release('0.7.1');
  const one = site.start();
  await answers(port, one);
  const cookie = await signedIn(world, browser, browserName);
  const two = site.start({ at: port + 1 });
  await answers(port + 1, two);
  const visitors = [new Visitors({ port }), new Visitors({ port: port + 1 })];
  visitors.forEach((all) => all.look());
  let isOver = false;
  const bad = [];
  let saves = 0;
  const savers = [port, port + 1].map(async (at) => {
    while (!isOver) {
      const answer = await save(at, cookie, `Both ${at} ${saves}`);
      saves += 1;
      if (answer.status !== 201) bad.push([at, answer.status, answer.text.slice(0, 200), answer.ms]);
      await pause(60);
    }
  });
  const versions = () => [one, two].map(({ child }) => [...new Set(programs(child.pid).map(({ line }) => line.match(/programs\/(\d\.\d\.\d)/)?.[1] ?? '0.7.0'))].join('+'));
  const steps = [];
  try {
    for (const [word, to] of [['update', '0.7.1'], ['update', '0.8.0'], ['rollback', '0.7.1'], ['update', '0.8.0']]) {
      if (to === '0.8.0' && !steps.some((step) => step[1] === to)) release(to);
      const since = performance.now();
      const said = await site.commandMeanwhile(word);
      expect(said.ok, said.text).toBe(true);
      const first = Math.round(performance.now() - since);
      await expect.poll(versions, { timeout: 200_000 }).toEqual([to, to]);
      steps.push([word, to, first, Math.round(performance.now() - since)]);
      await pause(5000);
    }
  } finally {
    isOver = true;
    await Promise.all([...savers, ...visitors.map((all) => all.end())]);
    console.log(JSON.stringify(steps), 'saves', saves, JSON.stringify(bad.slice(0, 5)), JSON.stringify(visitors.map(({ counts, longest, failed }) => [counts, longest, failed.slice(0, 5)])));
  }
  expect([bad, ...visitors.map(({ failed }) => failed)]).toEqual([[], [], []]);
  expect(site.query("select count(*) as many from posts where title like 'Both %'")[0].many).toBe(saves);
  // Both stop at the same moment, as with the computer.
  one.child.kill('SIGTERM');
  two.child.kill('SIGTERM');
  expect([await one.ended, await two.ended]).toEqual([0, 0]);
  console.log('beside the database', beside(site));
});

test('a new version that crashes three times gives way at once, also while the one before is still busy', async ({ world, browser, browserName }) => {
  const { site, port, release } = world;
  release('0.7.1');
  const running = site.start();
  await answers(port, running);
  const cookie = await signedIn(world, browser, browserName);
  const visitors = new Visitors({ port });
  visitors.cookie = cookie;
  let go;
  const sending = visitors.upload(new Promise((done) => { go = done; }));
  await pause(1500);
  const [old] = programs(running.child.pid);
  expect((await site.commandMeanwhile('update')).ok).toBe(true);
  const gaps = [];
  for (let time = 0; time < 3; time += 1) {
    const now = programs(running.child.pid).find(({ pid }) => pid !== old.pid);
    kill(now.pid);
    const since = performance.now();
    await pause(50);
    await expect.poll(() => Promise.race([up(port), pause(1000).then(() => 0)]), { timeout: 90_000, intervals: [100] }).toBe(200);
    gaps.push(Math.round(performance.now() - since));
    await pause(500);
  }
  go();
  const sent = await sending;
  console.log('gaps', gaps, 'upload', sent?.status, JSON.stringify(visitors.failed), site.state().current, running.text.slice(-500));
  expect(site.state().current).toBe('0.7.0');
  expect([sent?.status, visitors.failed]).toEqual([201, []]);
  expect(Math.max(...gaps)).toBeLessThan(10_000);
});

test('a backup and a change of the version at the same time spoil neither', async ({ world, browser, browserName }) => {
  const { site, port, release } = world;
  release('0.8.0');
  const running = site.start();
  await answers(port, running);
  const cookie = await signedIn(world, browser, browserName);
  await upload(port, cookie, 3_000_000);
  let isOver = false;
  const copies = [];
  const copier = (async () => {
    while (!isOver) {
      const said = await site.commandMeanwhile('backup');
      copies.push([said.ok, said.text.trim().slice(-160)]);
      await pause(200);
    }
  })();
  const steps = [];
  try {
    for (const word of ['update', 'rollback', 'update', 'rollback']) {
      const said = await site.commandMeanwhile(word);
      steps.push([word, said.ok, site.state().current, said.text.slice(-200)]);
      await save(port, cookie, word);
      await pause(3000);
    }
  } finally {
    isOver = true;
    await copier;
    console.log(JSON.stringify(steps), copies.length, JSON.stringify(copies.filter(([ok]) => !ok).slice(0, 4)), JSON.stringify(copies.at(-1)));
  }
  expect(steps.filter(([, ok]) => !ok)).toEqual([]);
  expect(copies.filter(([ok]) => !ok)).toEqual([]);
});
