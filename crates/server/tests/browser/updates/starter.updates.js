// The part that changes the version, without a browser: by itself, by a command, back again, and whatever goes wrong.
import { execFileSync, spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { once } from 'node:events';
import { chmodSync, cpSync, existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test as base } from '@playwright/test';
import { DATABASE, empty, PORTS, serve, sign, system, work } from './places.js';
import { answers, download, startedBy, up } from './site.js';

/** A folder for a release server, and a site with 0.10.0 that asks it. Each worker has ports of its own. */
const test = base.extend({
  world: async ({}, use, { parallelIndex }) => {
    const port = PORTS + 100 + parallelIndex * 10;
    const folder = empty(join(work, `world-${parallelIndex}`));
    const github = await serve(folder, port + 5);
    const site = download('0.10.0', { from: github.address, port });
    const release = (version, more) => {
      const from = join(work, 'files', `v${version}`);
      if (!existsSync(join(folder, `v${version}`))) cpSync(from, join(folder, `v${version}`), { recursive: true });
      sign(folder, version, { database: version === '0.11.0' ? '0.11.0' : DATABASE, ...more });
    };
    await use({ github, site, port, folder, release });
    await site.clean();
    await github.close();
  },
});

/** A site that somebody has set up, and that runs. */
async function begin({ site, port }) {
  const running = site.start();
  await answers(port, running);
  const said = site.command('setup', '--title', 'Harbour', '--name', 'Ann', '--email', 'ann@example.com');
  expect(said.ok, said.text).toBe(true);
  return running;
}

const version = (site) => site.command('--version').text.match(/\d+\.\d+\.\d+/)[0];
const steps = (site) => site.query("select count(*) as many from sqlite_master where name = 'only_in_two'")[0].many;
const logged = (site, action) => site.query('select count(*) as many from audit_log where action = ?', action)[0].many;
const finished = (site, to, worked = true) => expect
  .poll(() => { const last = site.state()?.last; return last && !site.state().switch && [last.to, last.worked]; }, { timeout: 240_000 })
  .toEqual([to, worked]);

test('a patch installs itself, and the process and its port stay', async ({ world }) => {
  const { site, port, github, release } = world;
  release('0.10.1');
  const running = await begin(world);
  await site.quiet();
  await finished(site, '0.10.1');
  await answers(port);
  expect(running.child.exitCode, 'whoever started it notices nothing').toBeNull();
  expect(version(site)).toBe('0.10.1');
  await expect.poll(() => logged(site, 'updated')).toBe(1);
  // The request says nothing about the site.
  const list = github.asked.find(({ url }) => url.endsWith('releases.json'));
  expect(Object.keys(list.headers).sort()).toEqual(['accept', 'host', 'user-agent']);
  expect(list.headers['user-agent']).toBe('Componentor');
  expect(github.asked.every(({ url }) => !url.includes('?'))).toBe(true);
  // It starts with the same one the next time.
  running.child.kill('SIGTERM');
  expect(await running.ended).toBe(0);
  site.start();
  await answers(port);
  expect(version(site)).toBe('0.10.1');
});

test('a larger version waits, and a command installs it and goes back again', async ({ world }) => {
  const { site, port, release } = world;
  release('0.10.1');
  release('0.11.0', { notes: 'New: tables.' });
  await begin(world);
  const checked = await site.commandMeanwhile('update', '--check');
  expect(checked.text).toContain('0.11.0 is out');
  expect(checked.text).toContain('New: tables.');
  expect(version(site)).toBe('0.10.0');
  const updated = await site.commandMeanwhile('update');
  expect(updated.ok, updated.text).toBe(true);
  expect([version(site), steps(site)]).toEqual(['0.11.0', 1]);
  await answers(port);
  const back = await site.commandMeanwhile('rollback');
  expect(back.ok, back.text).toBe(true);
  // The older one can use the database as it is, so nobody has to wait while it's changed.
  expect([version(site), steps(site)]).toEqual(['0.10.0', 1]);
  await answers(port);
  await expect.poll(() => logged(site, 'went_back')).toBe(1);
  // It doesn't come back by itself, and it can be chosen again.
  expect(site.state().not_by_itself).toEqual(['0.11.0']);
  expect((await site.commandMeanwhile('update')).ok).toBe(true);
  expect([version(site), steps(site)]).toEqual(['0.11.0', 1]);
});

test('when the site doesn’t run, a command prepares it and the next start changes it', async ({ world }) => {
  const { site, port, release } = world;
  release('0.11.0');
  const running = await begin(world);
  running.child.kill('SIGTERM');
  await running.ended;
  const said = await site.commandMeanwhile('update');
  expect(said.ok, said.text).toBe(true);
  expect(steps(site)).toBe(0);
  site.start();
  await finished(site, '0.11.0');
  await answers(port);
  expect(steps(site)).toBe(1);
});

/** A program that is what `script` does, signed as if it were ours. The first lines answer as every version does. */
function pretend({ folder }, version, script, { database = DATABASE } = {}) {
  const about = JSON.stringify({ version, database, usable_from: '0.0.0', keys: 1 });
  const inside = empty(join(folder, 'pretend', `componentor-${version}`));
  const program = join(inside, 'componentor-server');
  writeFileSync(program, `#!/bin/sh\nif [ "$1" = about-this-program ]; then echo '${about}'; exit; fi\n${script}\n`);
  chmodSync(program, 0o755);
  mkdirSync(join(folder, `v${version}`), { recursive: true });
  execFileSync('tar', ['--format', 'ustar', '-czf', join(folder, `v${version}`, `componentor-${version}-${system}.tar.gz`), '-C', join(folder, 'pretend'), `componentor-${version}`], { env: { ...process.env, COPYFILE_DISABLE: '1' } });
  sign(folder, version, { database });
}

/** A version that is put in the folder already, and waits for the starter: it needs no signature for the Mac there. */
function planned(site, version, script, more = {}) {
  const program = join(site.programs, version, 'componentor-server');
  mkdirSync(join(site.programs, version), { recursive: true });
  writeFileSync(program, `#!/bin/sh\n[ "$1" = about-this-program ] && exit\n${script}\n`);
  chmodSync(program, 0o755);
  // As our program does before it changes the version: a Mac looks through each new one before its first start, for minutes at
  // times, and that doesn't count for how long the version takes.
  execFileSync(program, ['about-this-program']);
  const state = site.state() ?? { launched: '0.10.0', current: '0.10.0', versions: [] };
  state.versions.push({ version, sha256: createHash('sha256').update(readFileSync(program)).digest('hex') });
  state.switch = { id: crypto.randomUUID(), from: '0.10.0', to: version, step: 'planned', by_hand: true, migrates: false, undo: false, ...more };
  writeFileSync(join(site.programs, 'state.json'), JSON.stringify(state));
}

for (const [name, script, more, what] of [
  ['ends at once', 'exit 3', {}, 'ended'],
  ['answers with an error', `exec python3 -c '
import http.server, os
class No(http.server.BaseHTTPRequestHandler):
  protocol_version = "HTTP/1.1"
  def do_GET(self): self.send_response(500); self.send_header("content-length", "0"); self.end_headers()
server = http.server.HTTPServer(("127.0.0.1", PORT_OF_TEST), No)
os.write(0, b"listening 127.0.0.1:PORT_OF_TEST localhost\\n")
server.serve_forever()'`, {}, 'bad_answer'],
  ['can’t change the database', 'echo "no such column" >&2; exit 1', { migrates: true, undo: true }, 'database'],
]) {
  test(`a version that ${name} is left, and the site goes on with the old one`, async ({ world }) => {
    const { site, port } = world;
    const running = await begin(world);
    running.child.kill('SIGTERM');
    await running.ended;
    planned(site, '0.11.0', script.replaceAll('PORT_OF_TEST', String(port + 6)), more);
    site.start();
    await finished(site, '0.11.0', false);
    await answers(port);
    expect(site.state().last.why.what).toBe(what);
    expect(version(site)).toBe('0.10.0');
    await expect.poll(() => logged(site, 'update_failed')).toBe(1);
  });
}

test('a version that somebody changed on the disk isn’t started', async ({ world }) => {
  const { site, port } = world;
  const running = await begin(world);
  running.child.kill('SIGTERM');
  await running.ended;
  planned(site, '0.11.0', 'exit 0');
  writeFileSync(join(site.programs, '0.11.0/componentor-server'), '#!/bin/sh\ntouch "$HOME/was-here"\n');
  site.start();
  await finished(site, '0.11.0', false);
  await answers(port);
  expect(site.state().last.why.what).toBe('changed');
  expect(existsSync(join(site.home, 'was-here'))).toBe(false);
});

if (system === 'mac') {
  test('a program without any signature for the Mac is refused there', async ({ world }) => {
    const { site, port, folder } = world;
    pretend({ folder }, '0.10.1', 'exit 0');
    await begin(world);
    const said = await site.commandMeanwhile('update');
    expect(said.ok).toBe(false);
    expect(said.text).toContain('signature for the Mac');
    await answers(port);
    expect(version(site)).toBe('0.10.0');
  });
}

test('a file that somebody changed is never unpacked', async ({ world }) => {
  const { site, port, folder, release } = world;
  release('0.10.1');
  await begin(world);
  const file = join(folder, 'v0.10.1', readdirSync(join(folder, 'v0.10.1')).find((name) => name.includes(system)));
  const bytes = readFileSync(file);
  bytes[bytes.length >> 1] ^= 1;
  writeFileSync(file, bytes);
  const said = await site.commandMeanwhile('update');
  expect(said.ok).toBe(false);
  expect(said.text).toContain('wrong-file');
  expect(existsSync(join(site.programs, '0.10.1'))).toBe(false);
  await answers(port);
});

/** Everything that this site has started stops at once, as when the power goes. */
function cutPower(running) {
  const all = execFileSync('ps', ['-axo', 'pid=,ppid='], { encoding: 'utf8' }).trim().split('\n').map((line) => line.trim().split(/\s+/).map(Number));
  const mine = [running.child.pid];
  for (const parent of mine) mine.push(...all.filter(([, of]) => of === parent).map(([pid]) => pid));
  // The starter first, so that it can't write down that the other one ended.
  for (const pid of mine) {
    try { process.kill(pid, 'SIGKILL'); } catch { /* It has ended by itself. */ }
  }
}

/** Hold the lock of whoever changes the version, as another starter with this folder does. Returns what lets go of it. */
async function lead(site) {
  const child = spawn('python3', ['-Ic', 'import fcntl, sys; f = open(sys.argv[1], "a"); fcntl.flock(f, fcntl.LOCK_EX); print("held", flush=True); sys.stdin.read()', join(site.programs, '.leading')], { stdio: ['pipe', 'pipe', 'inherit'] });
  await once(child.stdout, 'data');
  return () => child.stdin.end();
}

for (const step of ['planned', 'migrating', 'trying']) {
  test(`when the power goes while it is ${step}, the next start goes on from there`, async ({ world }) => {
    const { site, port, release } = world;
    release('0.11.0');
    const running = await begin(world);
    // What is planned begins at once, so it's kept from beginning. The others take long enough to be seen.
    const letGo = step === 'planned' ? await lead(site) : () => {};
    const asked = site.commandMeanwhile('update');
    let seen;
    do { seen = site.state()?.switch?.step; await new Promise((done) => { setImmediate(done); }); } while (seen !== step);
    cutPower(running);
    await running.ended;
    expect(await up(port)).toBe(0);
    letGo();
    const again = site.start();
    await finished(site, '0.11.0');
    await answers(port);
    expect([version(site), steps(site)]).toEqual(['0.11.0', 1]);
    expect(again.child.exitCode).toBeNull();
    // Whoever waited for it in another terminal hears that the site stopped, or that it went on.
    expect((await asked).text).toMatch(/The site has stopped|uses Componentor 0\.11\.0 now/);
  });
}

test('when the power goes on the way back, the next start finishes going back', async ({ world }) => {
  const { site, port, release } = world;
  release('0.11.0');
  const running = await begin(world);
  running.child.kill('SIGTERM');
  await running.ended;
  expect((await site.commandMeanwhile('update')).ok).toBe(true);
  // As it's written down when 0.11.0 has changed the database and then didn't answer.
  const state = site.state();
  expect(state.switch.undo).toBe(true);
  execFileSync(join(site.programs, '0.11.0/componentor-server'), ['migrate', '--force'], { cwd: site.home, env: { HOME: site.home, PATH: process.env.PATH, COMPONENTOR_HANDED: '1' }, stdio: 'ignore' });
  expect(steps(site)).toBe(1);
  Object.assign(state.switch, { step: 'returning', changed: true, why: { what: 'silent', detail: '' } });
  writeFileSync(join(site.programs, 'state.json'), JSON.stringify(state));
  site.start();
  await finished(site, '0.11.0', false);
  await answers(port);
  expect([version(site), steps(site)]).toEqual(['0.10.0', 0]);
});

test('three power cuts are enough, and then the old version stays', async ({ world }) => {
  const { site, port } = world;
  const first = await begin(world);
  first.child.kill('SIGTERM');
  await first.ended;
  planned(site, '0.11.0', 'exec sleep 600');
  for (let time = 1; time <= 3; time += 1) {
    const running = site.start();
    await expect.poll(() => { const { step, tries } = site.state().switch; return [step, tries]; }).toEqual(['trying', time]);
    cutPower(running);
    await running.ended;
  }
  site.start();
  await finished(site, '0.11.0', false);
  await answers(port);
  expect(site.state().last.why.what).toBe('interrupted');
});

test('two servers with one folder change together', async ({ world }) => {
  const { site, port, release } = world;
  release('0.11.0');
  const one = await begin(world);
  const two = site.start({ at: port + 1 });
  await answers(port + 1);
  expect((await site.commandMeanwhile('update')).ok).toBe(true);
  await answers(port);
  await answers(port + 1);
  expect([one.child.exitCode, two.child.exitCode]).toEqual([null, null]);
  expect(steps(site)).toBe(1);
  expect(site.state().versions.map((kept) => kept.version).sort()).toEqual(['0.10.0', '0.11.0']);
  await expect.poll(() => logged(site, 'updated')).toBe(1);
  // Both run the new one.
  const programs = ({ child }) => startedBy(child.pid);
  for (const server of [one, two]) {
    await expect.poll(() => programs(server).map((program) => program.includes('programs/0.11.0/')), { timeout: 120_000 }).toEqual([true]);
  }
});

test('systemd stops the starter and the site at once, and both end well', async ({ world }) => {
  const { site, port } = world;
  const running = await begin(world);
  const child = Number(execFileSync('pgrep', ['-P', String(running.child.pid)], { encoding: 'utf8' }));
  process.kill(child, 'SIGTERM');
  running.child.kill('SIGTERM');
  expect(await running.ended).toBe(0);
  expect(await up(port)).toBe(0);
  expect(() => process.kill(child, 0)).toThrow();
  expect(site.state()).toBeNull();
});

test('when the starter is killed, the site stops too and the port is free', async ({ world }) => {
  const { site, port } = world;
  const running = await begin(world);
  running.child.kill('SIGKILL');
  await running.ended;
  await expect.poll(() => up(port)).toBe(0);
  site.start();
  await answers(port);
});

test('a kept version that somebody starts by its path doesn’t change what the site uses', async ({ world }) => {
  const { site, release } = world;
  release('0.11.0');
  await begin(world);
  expect((await site.commandMeanwhile('update')).ok).toBe(true);
  expect((await site.commandMeanwhile('rollback')).ok).toBe(true);
  const kept = join(site.programs, '0.11.0/componentor-server');
  expect(execFileSync(kept, ['--version'], { env: { HOME: site.home, PATH: process.env.PATH }, encoding: 'utf8' })).toContain('0.10.0');
  expect(site.state().current).toBe('0.10.0');
});

test('a newer version that somebody downloads and starts is the one that runs', async ({ world }) => {
  const { site, port, release } = world;
  release('0.10.1');
  const running = await begin(world);
  expect((await site.commandMeanwhile('update')).ok).toBe(true);
  running.child.kill('SIGTERM');
  await running.ended;
  const newer = site.unpack('0.11.0');
  site.start({ with: newer });
  await answers(port);
  expect(site.state().current).toBe('0.11.0');
  expect(steps(site)).toBe(1);
});

test('a folder that can’t be written is said, and the site runs', async ({ world }) => {
  const { site, port, release } = world;
  release('0.10.1');
  const running = await begin(world);
  running.child.kill('SIGTERM');
  await running.ended;
  chmodSync(site.programs, 0o500);
  try {
    await answers(port, site.start());
    const said = await site.commandMeanwhile('update');
    expect(said.ok, said.text).toBe(false);
    expect(said.text).toContain('can\'t write');
  } finally {
    chmodSync(site.programs, 0o700);
  }
});

test('what people wrote in a larger version that then ended again and again is kept', async ({ world }) => {
  const { site, port, release } = world;
  release('0.11.0');
  const running = await begin(world);
  expect((await site.commandMeanwhile('update')).ok).toBe(true);
  await answers(port);
  site.query("update options set value = '\"Written in 0.11.0\"' where name = 'site_title'");
  const title = () => site.query("select value from options where name = 'site_title'").map(({ value }) => value);
  const written = title();
  site.query('insert into only_in_two (id) values (7)');
  // The site itself is gone, as when it crashes. While it's on trial, its starter starts it again, and visitors wait.
  for (let time = 1; time <= 3; time += 1) {
    const children = () => { try { return execFileSync('pgrep', ['-P', String(running.child.pid)], { encoding: 'utf8' }).trim().split('\n').map(Number); } catch { return []; } };
    await expect.poll(children).toHaveLength(1);
    expect(site.state().trial.ended).toBe(time - 1);
    const [child] = children();
    process.kill(child, 'SIGKILL');
    await expect.poll(() => up(port), { timeout: 60_000 }).toBe(200);
    expect(children()).not.toContain(child);
  }
  expect(running.child.exitCode).toBeNull();
  await finished(site, '0.11.0', false);
  // What only the newer version has a place for is there for the next time.
  expect([version(site), site.query('select id from only_in_two')]).toEqual(['0.10.0', [{ id: 7 }]]);
  expect(site.state().last.why.what).toBe('unsteady');
  expect(title()).toEqual(written);
  await expect.poll(() => logged(site, 'update_failed')).toBe(1);
});

test('a page that failed before the update isn’t the new version’s fault', async ({ world }) => {
  const { site, port } = world;
  const running = await begin(world);
  running.child.kill('SIGTERM');
  await running.ended;
  const failing = `exec python3 -c '
import http.server, os
class Some(http.server.BaseHTTPRequestHandler):
  protocol_version = "HTTP/1.1"
  def do_GET(self): self.send_response(500 if self.path == "/" else 200); self.send_header("content-length", "0"); self.end_headers()
server = http.server.HTTPServer(("127.0.0.1", ${port}), Some)
os.write(0, b"listening 127.0.0.1:${port} localhost\\n")
server.serve_forever()'`;
  planned(site, '0.10.1', failing, { failing: ['/'] });
  const now = site.start();
  await finished(site, '0.10.1');
  expect(site.state().trial.from).toBe('0.10.0');
  // This one doesn't know how to stop.
  now.child.kill('SIGTERM');
  process.kill(Number(execFileSync('pgrep', ['-P', String(now.child.pid)], { encoding: 'utf8' })), 'SIGKILL');
  await now.ended;
});
