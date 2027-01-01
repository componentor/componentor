// Review of record 0012: what an independent review found on 2026-12-25. `REAL_010` is
// the program that was published as 0.1.0, for the last one.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { chmodSync, cpSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test as base } from '@playwright/test';
import { DATABASE, empty, OLD, PORTS, serve, sign, work } from './places.js';
import { answers, download, startedBy, up } from './site.js';

const test = base.extend({
  world: async ({}, use, { parallelIndex }) => {
    const port = PORTS + 400 + parallelIndex * 10;
    const folder = empty(join(work, `review-${parallelIndex}`));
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

async function begin({ site, port }, options) {
  const running = site.start(options);
  await answers(port, running);
  const said = site.command('setup', '--title', 'Harbour', '--name', 'Ann', '--email', 'ann@example.com');
  expect(said.ok, said.text).toBe(true);
  return running;
}
const stop = async (running) => { running.child.kill('SIGTERM'); await running.ended; };
const pause = (ms) => new Promise((done) => { setTimeout(done, ms); });
const runs = (running) => startedBy(running.child.pid).join('\n');

function planned(site, version, script, more = {}) {
  const program = join(site.programs, version, 'componentor-server');
  mkdirSync(join(site.programs, version), { recursive: true });
  // Not `sh`: on Linux, that one can let signals through again that whoever starts it holds back. Our program doesn't.
  writeFileSync(program, `#!/bin/bash\n[ "$1" = about-this-program ] && exit\n${script}\n`);
  chmodSync(program, 0o755);
  // As our program does before it changes the version: a Mac looks through each new one before its first start, for minutes at
  // times, and that doesn't count for how long the version takes.
  execFileSync(program, ['about-this-program']);
  const state = site.state() ?? { launched: '0.10.0', current: '0.10.0', versions: [] };
  state.versions.push({ version, sha256: createHash('sha256').update(readFileSync(program)).digest('hex') });
  state.switch = { id: crypto.randomUUID(), from: '0.10.0', to: version, step: 'planned', by_hand: true, migrates: false, undo: false, ...more };
  writeFileSync(join(site.programs, 'state.json'), JSON.stringify(state));
  return program;
}
const finished = (site) => expect.poll(() => { const s = site.state(); return Boolean(s?.last && !s.switch); }, { timeout: 120_000 }).toBe(true);

test('asking a downloaded program for its version changes nothing about the site', async ({ world }) => {
  const { site, port, release } = world;
  release('0.10.1');
  const running = await begin(world);
  const said = await site.commandMeanwhile('update');
  expect(said.ok, said.text).toBe(true);
  await answers(port);
  // Somebody downloads 0.11.0 and only looks at it. The site goes on, and the computer is restarted later.
  const newer = site.unpack('0.11.0');
  const looked = execFileSync(newer, ['--version'], { env: { HOME: site.home, PATH: process.env.PATH }, encoding: 'utf8' });
  const after = site.state().current;
  await stop(running);
  const again = site.start();
  await answers(port);
  // It answers for itself, although the site uses another one.
  expect(looked).toContain('0.11.0');
  expect(after).toBe('0.10.1');
  expect(runs(again)).toContain('programs/0.10.1/');
});

test('a version that somebody changed on the disk isn’t started for the way back either', async ({ world }) => {
  const { site, port } = world;
  await stop(await begin(world));
  const program = planned(site, '0.11.0', 'exit 0', { migrates: true, undo: true });
  writeFileSync(program, '#!/bin/sh\necho "$@" >> "$HOME/was-here"\n');
  site.start();
  await finished(site);
  await answers(port);
  expect(site.state().last.why.what).toBe('changed');
  expect(existsSync(join(site.home, 'was-here'))).toBe(false);
});

test('systemd stops everything while the database is changed: the change ends, and the next start goes on', async ({ world }) => {
  const { site } = world;
  await stop(await begin(world));
  planned(site, '0.11.0', 'echo "$1" >> "$HOME/calls"; [ "$1" = migrate ] && sleep 4 && echo ended >> "$HOME/calls"; exit 0', { migrates: true, undo: true });
  const running = site.start();
  const calls = () => (existsSync(join(site.home, 'calls')) ? readFileSync(join(site.home, 'calls'), 'utf8').trim().split('\n') : []);
  await expect.poll(calls).toContain('migrate');
  const children = execFileSync('pgrep', ['-P', String(running.child.pid)], { encoding: 'utf8' }).trim().split('\n').map(Number);
  running.child.kill('SIGTERM');
  for (const pid of children) process.kill(pid, 'SIGTERM');
  await running.ended;
  expect(calls()).toContain('ended');
  expect(site.state().switch?.step).toBe('migrating');
});

test('a version that ends soon after its three pages is left', async ({ world }) => {
  const { site, port } = world;
  await stop(await begin(world));
  planned(site, '0.10.1', `exec python3 -c '
import http.server, os, threading
class Yes(http.server.BaseHTTPRequestHandler):
  protocol_version = "HTTP/1.1"
  def do_GET(self): self.send_response(200); self.send_header("content-length", "0"); self.end_headers()
server = http.server.HTTPServer(("127.0.0.1", ${port}), Yes)
threading.Timer(5, lambda: os._exit(101)).start()
os.write(0, b"listening 127.0.0.1:${port} localhost\\n")
server.serve_forever()'`);
  // While it's on trial, the starter starts it again. After the third time, the one before.
  const running = site.start();
  await expect.poll(() => site.state().last?.worked, { timeout: 120_000 }).toBe(false);
  expect(running.text.match(/has ended with an error \(101\)/g)).toHaveLength(3);
  expect(site.state().current).toBe('0.10.0');
  expect(site.state().last.why.what).toBe('unsteady');
  expect(site.state().not_by_itself).toEqual(['0.10.1']);
  await answers(port);
  expect(running.child.exitCode).toBeNull();
});

test('the program that is out as 0.1.0 is followed by a newer one by hand', async ({ world }) => {
  test.skip(!process.env.REAL_010, 'REAL_010 names no program');
  const { site, port } = world;
  const real = process.env.REAL_010;
  const first = site.start({ with: real });
  await answers(port);
  const made = execFileSync(real, ['setup', '--title', 'Harbour', '--name', 'Ann', '--email', 'ann@example.com'], { env: { HOME: site.home, PATH: process.env.PATH, COMPONENTOR_CONTACT: 'off' }, encoding: 'utf8' });
  expect(made).toBeTruthy();
  const tables = () => site.query("select count(*) as many from sqlite_master where name = 'updates'")[0].many;
  expect(tables()).toBe(0);
  await stop(first);
  const patch = site.unpack('0.10.1');
  const about = JSON.parse(execFileSync(patch, ['about-this-program'], { encoding: 'utf8' }));
  const second = site.start({ with: patch });
  await answers(port);
  await stop(second);
  // The database is of a version that is too new for it by now, and it says so instead of using it.
  expect(await site.start({ with: real }).ended).toBe(1);
  const larger = site.start({ with: site.unpack('0.11.0') });
  await answers(port);
  expect(site.query("select count(*) as many from people where email = 'ann@example.com'".replace('people', 'users'))[0].many).toBe(1);
  await stop(larger);
  // A patch may not change the database.
  expect(about.database, '0.10.1 changed the database of 0.1.0, and says that it does not').not.toBe('0.1.0');
});

// Round 2, on f725ab43: the trial, a change of the database that hangs, and two servers.

/** A site that went to 0.10.1 by itself or by a command just now, so that 0.10.1 is on trial. It's stopped. */
async function onTrial(world) {
  world.release('0.10.1');
  const running = await begin(world);
  expect((await world.site.commandMeanwhile('update')).ok).toBe(true);
  await answers(world.port);
  await stop(running);
  expect(world.site.state().trial).toBeTruthy();
}

for (const [what, words, more] of [
  // As the README has it, for somebody whose database starts later than the site when the computer does.
  ['a database that is down', [], (site) => ({ DATABASE_URL: 'postgres://site:site@127.0.0.1:1/site', MIGRATE_ON_START: 'true', APP_KEY: `base64:${'A'.repeat(43)}=`, APP_BASE_PATH: join(site.home, 'Componentor') })],
  ['an address that this computer doesn’t have', ['--host', '192.0.2.1'], () => ({})],
]) {
  test(`${what} at three starts doesn’t give up a good patch for good`, async ({ world }) => {
    const { site } = world;
    await onTrial(world);
    const ends = [];
    for (let time = 0; time < 3; time += 1) {
      const one = site.start({ more: more(site), words });
      ends.push(await Promise.race([one.ended, pause(30_000).then(() => 'still running')]));
      if (ends.at(-1) === 'still running') break;
    }
    // Whoever started it hears that it didn't start.
    expect(ends).toEqual([75, 75, 75]);
    // Not an error of this version, and no proof for it either.
    expect(site.state().trial.ended).toBe(0);
    expect(site.state().not_by_itself).toEqual([]);
    expect(site.state().current).toBe('0.10.1');
  });
}

test('when a version is left after its trial, the other server with the same folder follows', async ({ world }) => {
  const { site, port } = world;
  await onTrial(world);
  const state = site.state();
  state.trial.ended = 2;
  writeFileSync(join(site.programs, 'state.json'), JSON.stringify(state));
  const [one, two] = [site.start(), site.start({ at: port + 1 })];
  await answers(port);
  await answers(port + 1);
  let ended = null;
  two.ended.then((code) => { ended = code; });
  const [child] = execFileSync('pgrep', ['-P', String(one.child.pid)], { encoding: 'utf8' }).trim().split('\n').map(Number);
  process.kill(child, 'SIGKILL');
  await expect.poll(() => site.state().current, { timeout: 120_000 }).toBe('0.10.0');
  for (const server of [one, two]) {
    await expect.poll(() => runs(server).trim().split('\n').map((program) => program.includes('programs/0.10.1/')), { timeout: 120_000 }).toEqual([false]);
  }
  await answers(port);
  expect(ended, 'the other server ended, with a code that systemd takes for a wish').toBe(null);
  await answers(port + 1);
});

test('a change of the database that hangs can be stopped from the terminal', async ({ world }) => {
  const { site } = world;
  await stop(await begin(world));
  planned(site, '0.11.0', 'echo "$$" > "$HOME/pid"; [ "$1" = migrate ] && exec sleep 90; exit 0', { migrates: true, undo: true });
  const running = site.start();
  await expect.poll(() => existsSync(join(site.home, 'pid'))).toBe(true);
  await pause(500);
  let ended = false;
  running.ended.then(() => { ended = true; });
  for (const signal of ['SIGINT', 'SIGINT', 'SIGINT', 'SIGTERM', 'SIGTERM']) { running.child.kill(signal); await pause(1500); }
  const after = ended;
  const { switch: written } = site.state();
  // What is left then is this.
  running.child.kill('SIGKILL');
  await running.ended;
  const pid = Number(readFileSync(join(site.home, 'pid'), 'utf8'));
  let isLeft = true;
  try { process.kill(pid, 0); } catch { isLeft = false; }
  if (isLeft) process.kill(pid, 'SIGKILL');
  expect(after, 'Ctrl+C again and again does nothing').toBe(true);
  expect(isLeft, 'the change goes on without the starter').toBe(false);
  expect(running.text).toContain('Press Ctrl+C again to end it now');
  // It counts, or it would hang at each start for ever.
  expect([written.step, written.tries]).toEqual(['migrating', 1]);
});

/** The site as it is when `version` is on trial after 0.10.0, with a program that is only this script. It's stopped. */
async function scriptOnTrial(world, version, script, more = {}) {
  const { site } = world;
  await stop(await begin(world));
  planned(site, version, script);
  const { switch: { id }, ...state } = site.state();
  writeFileSync(join(site.programs, 'state.json'), JSON.stringify({ ...state, switch: null, current: version, trial: { id, from: '0.10.0', by_hand: false, undo: false, copies: true, ...more } }));
}

test('a version that broke its own way to the database is left, and may try again a day later', async ({ world }) => {
  const { site, port } = world;
  await scriptOnTrial(world, '0.10.1', 'echo "$1" >> "$HOME/calls"; exit 75');
  const running = site.start();
  await expect.poll(() => site.state().current, { timeout: 120_000 }).toBe('0.10.0');
  await answers(port);
  // The same starter goes on, because the older version was seen to work.
  expect(running.child.exitCode).toBe(null);
  const { not_by_itself: never, later, last, trial } = site.state();
  expect([never, later.map(({ version }) => version), last.why.what, trial]).toEqual([[], ['0.10.1'], 'elsewhere', null]);
  // Once, and once more after the older version had started.
  expect(readFileSync(join(site.home, 'calls'), 'utf8')).toBe('serve\nserve\n');
});

test('a database that comes back while the starter looks for the reason costs no version', async ({ world }) => {
  const { site, port } = world;
  const real = site.unpack('0.10.1');
  await scriptOnTrial(world, '0.10.1', `[ -e "$HOME/was-here" ] && exec "${real}" "$@"; touch "$HOME/was-here"; exit 75`);
  const running = site.start();
  // Between two programs there is none.
  const now = () => { try { return runs(running); } catch { return ''; } };
  await expect.poll(now, { timeout: 120_000 }).toContain('componentor-0.10.1');
  await answers(port);
  const { current, trial, later = [] } = site.state();
  expect([current, trial.ended ?? 0, later]).toEqual(['0.10.1', 0, []]);
});

test('a version that can’t change the database back, because it broke the way there, is left after three tries', async ({ world }) => {
  const { site, port } = world;
  await scriptOnTrial(world, '0.11.0', 'echo "$1" >> "$HOME/calls"; exit 75', { undo: true });
  for (let time = 1; time <= 3; time += 1) {
    expect(await site.start().ended).toBe(75);
    expect([site.state().switch.step, site.state().switch.tries]).toEqual(['returning', time]);
  }
  site.start();
  await expect.poll(() => site.state().current, { timeout: 120_000 }).toBe('0.10.0');
  await answers(port);
  expect(readFileSync(join(site.home, 'calls'), 'utf8')).toBe('serve\nserve\n' + 'migrate:back\n'.repeat(3));
  await finished(site);
  expect(site.state().last.why.detail).toContain('The database couldn\'t be changed back');
  expect(site.state().not_by_itself).toEqual([]);
});

test('the way back waits for a database that nobody can reach, however often the site starts', async ({ world }) => {
  const { site, port, release } = world;
  release('0.11.0');
  const running = await begin(world);
  expect((await site.commandMeanwhile('update')).ok).toBe(true);
  await answers(port);
  await stop(running);
  const { trial: { id }, ...state } = site.state();
  const back = { id, from: '0.10.0', to: '0.11.0', step: 'returning', by_hand: true, migrates: false, undo: true, changed: true, copies: true, after_trial: true, why: { what: 'unsteady', detail: '' } };
  writeFileSync(join(site.programs, 'state.json'), JSON.stringify({ ...state, trial: null, switch: back }));
  // Nobody can open that file.
  const database = join(site.home, 'Componentor/storage/app/database.sqlite');
  chmodSync(database, 0o000);
  for (let time = 0; time < 4; time += 1) expect(await site.start().ended).toBe(75);
  chmodSync(database, 0o600);
  expect([site.state().switch.step, site.state().switch.tries]).toEqual(['returning', 0]);
  site.start();
  await finished(site);
  await answers(port);
  expect(site.state().current).toBe('0.10.0');
  expect(site.query("select count(*) as many from sqlite_master where name = 'only_in_two'")[0].many).toBe(0);
});

// Round 3, on 56e9dd6e.

test('a version that worked again after the look is looked at again the next time', async ({ world }) => {
  const { site, port } = world;
  const real = site.unpack('0.10.1');
  await scriptOnTrial(world, '0.10.1', `echo x >> "$HOME/calls"
case $(wc -l < "$HOME/calls" | tr -d ' ') in
1) exit 75;;
2) exec python3 -c '
import os, time
os.write(0, b"listening 127.0.0.1:${port} localhost\\n")
time.sleep(4)
os._exit(75)';;
esac
exec "${real}" "$@"`);
  const running = site.start();
  await expect.poll(() => `${running.text}`.includes('goes back to it') || (existsSync(join(site.home, 'calls')) && readFileSync(join(site.home, 'calls'), 'utf8').length > 4), { timeout: 120_000 }).toBe(true);
  await answers(port);
  expect(running.text.match(/Looking whether/g)?.length).toBe(2);
  expect(site.state().current).toBe('0.10.1');
});

test('the version that was tried on the way back doesn’t outlive its starter', async ({ world }) => {
  const { site, port } = world;
  await scriptOnTrial(world, '0.11.0', '[ "$1" = serve ] && exit 101; exit 75', { undo: true, ended: 2 });
  // As systemd or launchd does, at once. The database can't be changed back, so that is tried three times.
  const ends = [];
  for (let time = 1; time <= 3; time += 1) ends.push(await site.start().ended, await up(port));
  expect(ends).toEqual([75, 0, 75, 0, 75, 0]);
  const last = site.start();
  await answers(port);
  expect([last.child.exitCode, site.state().current]).toEqual([null, '0.10.0']);
});

/** The disk that TMPDIR is on is small (`SMALL_DISK=1`), and this takes all of it. */
const fill = (site) => {
  const file = join(site.folder, 'fills');
  for (const size of ['1m', '16k', '1k']) { try { execFileSync('sh', ['-c', `dd if=/dev/zero bs=${size} >> "$1" 2>/dev/null`, 'sh', file]); } catch { /* full */ } }
  return () => rmSync(file);
};
for (const kind of ['full disk', 'folder that can’t be written', 'site that can’t be written at all']) {
  for (const version of ['0.10.1', '0.11.0']) {
    test(`a ${kind} costs ${version} nothing`, async ({ world }) => {
      test.skip(!process.env.SMALL_DISK, 'SMALL_DISK isn’t set');
      const { site, port } = world;
      world.release(version);
      const first = await begin(world);
      expect((await site.commandMeanwhile('update')).ok).toBe(true);
      await answers(port);
      await stop(first);
      const storage = join(site.home, 'Componentor/storage');
      const rights = (add) => execFileSync('chmod', kind.startsWith('site') ? ['-R', `u${add}w`, storage] : [`u${add}w`, site.programs]);
      const undo = kind === 'full disk' ? fill(site) : (rights('-'), () => rights('+'));
      const ends = [];
      try {
        for (let time = 0; time < 4; time += 1) {
          const one = site.start();
          const end = await Promise.race([one.ended, pause(15_000).then(() => 'running')]);
          ends.push([end, await up(port), one.text.slice(-250)]);
          if (end === 'running') {
            const child = Number(execFileSync('pgrep', ['-P', String(one.child.pid)], { encoding: 'utf8' }));
            process.kill(child, 'SIGKILL');
            ends.push(['killed', await one.ended]);
          }
        }
      } finally { undo(); }
      site.start();
      await answers(port);
      await finished(site);
      expect(site.query("select count(*) as many from users where email = 'ann@example.com'")[0].many).toBe(1);
      expect(site.state().not_by_itself.filter((one) => one === version), JSON.stringify(ends)).toEqual([]);
    });
  }
}

// Versions from before 0.3.0 take visitors as soon as they start, and can't leave them to another one.

test('to and from a version from before 0.3.0, the site changes as it did then', async ({ world }) => {
  test.skip(!OLD, 'OLD names no commit');
  const { port, github, release } = world;
  for (const version of ['0.10.1', '0.11.0']) release(version, { from: '0.2.0' });
  const site = download(OLD, { from: github.address, port });
  const to = async (version, ...words) => {
    const said = await site.commandMeanwhile(...words);
    expect(said.ok, said.text).toBe(true);
    expect(site.state().current).toBe(version);
    await answers(port);
  };
  const tables = () => site.query("select count(*) as many from sqlite_master where name in ('menus', 'only_in_two')")[0].many;
  try {
    // First with the starter from then.
    const old = await begin({ site, port });
    const before = tables();
    await to('0.10.1', 'update', '0.10.1');
    const with3 = tables();
    expect(with3).toBe(before + 1);
    await to('0.11.0', 'update');
    await to('0.10.1', 'rollback');
    // Only a new starter can leave the database as it is.
    expect(tables()).toBe(with3);
    await to(OLD, 'rollback');
    expect(tables()).toBe(before);
    expect(old.child.exitCode).toBeNull();
    await stop(old);
    // Then with one from now, which somebody has downloaded.
    const now = site.start({ with: site.unpack('0.10.1') });
    await answers(port);
    expect(site.state().current).toBe('0.10.1');
    await to(OLD, 'rollback', OLD);
    expect(tables()).toBe(before);
    await to('0.10.1', 'update', '0.10.1');
    expect(tables()).toBe(with3);
    await to('0.11.0', 'update');
    // The way back over a version that the site has gone back from: only 0.11.0 knows its own changes.
    await to('0.10.1', 'rollback');
    expect(tables()).toBe(with3 + 1);
    await to(OLD, 'rollback', OLD);
    expect(tables()).toBe(before);
    expect(now.child.exitCode).toBeNull();
  } finally {
    await site.clean();
  }
});

// A request that is just arriving when the site stops can be lost, as at any stop: its connection is there, and nothing of it
// has been read yet. That is one for each visitor at most, and at that moment only.
test('when a change needs the site to stop, whoever comes meanwhile waits, and nobody is refused', async ({ world }) => {
  const { site, port, release } = world;
  release('0.11.0');
  const running = await begin(world);
  expect((await site.commandMeanwhile('update')).ok).toBe(true);
  let isOver = false;
  const came = [];
  const visitors = [0, 1, 2, 3].map(async () => {
    while (!isOver) {
      const since = performance.now();
      const status = await fetch(`http://localhost:${port}/`, { headers: { connection: 'close' } }).then((answer) => answer.text().then(() => answer.status), ({ cause }) => String(cause?.code ?? cause));
      came.push([status, Math.round(performance.now() - since)]);
      await pause(10);
    }
  });
  await expect.poll(() => came.length).toBeGreaterThan(100);
  const state = site.state();
  state.switch = { id: crypto.randomUUID(), from: '0.11.0', to: '0.10.0', step: 'planned', by_hand: true, migrates: true, undo: true, copies: true };
  writeFileSync(join(site.programs, 'state.json'), JSON.stringify(state));
  await expect.poll(() => { const { current, switch: now } = site.state(); return !now && current; }, { timeout: 120_000 }).toBe('0.10.0');
  const { length } = came;
  await expect.poll(() => came.length).toBeGreaterThan(length + 100);
  isOver = true;
  await Promise.all(visitors);
  console.log('the old way', came.length, 'came, and the longest wait was', Math.max(...came.map(([, wait]) => wait)), 'ms');
  const lost = came.filter(([status]) => status !== 200);
  expect(lost.filter(([status, wait]) => !['ECONNRESET', 'UND_ERR_SOCKET'].includes(status) || wait > 1000)).toEqual([]);
  expect(lost.length).toBeLessThanOrEqual(visitors.length);
  expect(site.query("select count(*) as many from sqlite_master where name = 'only_in_two'")[0].many).toBe(0);
  expect(running.child.exitCode).toBeNull();
});
