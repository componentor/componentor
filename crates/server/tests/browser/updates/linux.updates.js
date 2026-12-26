// The same on Linux, in a container of a new system with nothing else installed. The program doesn't know that it is in
// one, because only our own image says so.
import { execFileSync, spawn, spawnSync } from 'node:child_process';
import { cpSync, existsSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { expect, test as base } from '@playwright/test';
import { empty, sign, work } from './places.js';
import { answers } from './site.js';

const test = base.extend({ port: [0, { option: true }] });
const docker = (...words) => execFileSync('docker', words, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] });
// What the package `ca-certificates` has. Every program needs them for HTTPS.
const CERTIFICATES = ['/etc/ssl/cert.pem', '/etc/ssl/certs/ca-certificates.crt'].find(existsSync);
const FOLDER = '/root/Componentor';

/** A site with 0.2.2, and a release server that only it can reach. `more` is for `docker run`. */
function linux(name, port, more = [], { certificates = true } = {}) {
  const id = `componentor-updates-${name}`;
  const folder = empty(join(work, `linux-${name}`));
  const program = `/download/componentor-0.2.2/componentor-server`;
  // Copied and not shared: a shared folder can show the old length of a file that has changed.
  const send = () => docker('cp', `${folder}/.`, `${id}-github:/files`);
  const clean = () => { for (const one of [`${id}-github`, id]) spawnSync('docker', ['rm', '-f', '-v', one]); };
  const site = {
    release(version, options) {
      cpSync(join(work, 'files', `v${version}`), join(folder, `v${version}`), { recursive: true });
      sign(folder, version, options);
      send();
    },
    command(...words) {
      const { status, stdout, stderr } = spawnSync('docker', ['exec', id, program, ...words], { encoding: 'utf8' });
      return { ok: status === 0, text: stdout + stderr };
    },
    state: () => JSON.parse(spawnSync('docker', ['exec', id, 'cat', `${FOLDER}/storage/programs/state.json`], { encoding: 'utf8' }).stdout || 'null'),
    /** While it's stopped: as if nobody had changed anything for an hour, and it were time to ask. */
    quiet() {
      const here = mkdtempSync(join(tmpdir(), 'componentor-database-'));
      const file = join(here, 'database.sqlite');
      docker('cp', `${id}:${FOLDER}/storage/app/database.sqlite`, file);
      const database = new DatabaseSync(file);
      const before = new Date(Date.now() - 3_600_000).toISOString().replace(/\.\d+Z$/, '+00:00');
      database.prepare('update changes set created_at = ?').run(before);
      database.prepare('update updates set next_at = ?').run(before);
      database.exec('pragma wal_checkpoint(truncate); pragma journal_mode = delete;');
      database.close();
      docker('cp', file, `${id}:${FOLDER}/storage/app/database.sqlite`);
      rmSync(here, { recursive: true });
    },
    stop: () => docker('stop', '--time', '40', id),
    exitCode: () => Number(docker('inspect', '--format', '{{.State.ExitCode}}', id)),
    restart() {
      docker('start', id);
      spawnSync('docker', ['rm', '-f', `${id}-github`]);
      docker('create', '--name', `${id}-github`, '--network', `container:${id}`, 'busybox:1.37-musl', 'httpd', '-f', '-p', '127.0.0.1:9000', '-h', '/files');
      send();
      docker('start', `${id}-github`);
    },
    version: () => site.command('--version').text.match(/\d+\.\d+\.\d+/)[0],
    clean,
  };
  clean();
  docker(
    'run', '-d', '--name', id, '--platform', 'linux/arm64', '--publish', `127.0.0.1:${port}:8000`, '--init', '--volume', `${work}:/work:ro`,
    '--env', 'COMPONENTOR_CONTACT=off', '--env', 'UPDATES_FROM=http://127.0.0.1:9000', '--env', 'SERVER_HOST=0.0.0.0', '--env', `APP_URL=http://localhost:${port}`,
    ...(certificates ? ['--volume', `${CERTIFICATES}:/etc/ssl/certs/ca-certificates.crt:ro`] : []), ...more, 'debian:trixie-slim', 'sh', '-c',
    `[ -d /download ] || { mkdir /download && tar -xzf /work/files/v0.2.2/componentor-0.2.2-linux-arm64.tar.gz -C /download; }; exec ${program} serve`,
  );
  site.restart();
  return site;
}

const finished = (site, to, worked = true) => expect
  .poll(() => { const state = site.state(); return state?.last && !state.switch && [state.last.to, state.last.worked]; }, { timeout: 180_000 })
  .toEqual([to, worked]);

test('on Linux: by itself, by a command, and back', async ({ port }) => {
  const site = linux('all', port);
  try {
    await answers(port);
    const said = site.command('setup', '--title', 'Harbour', '--name', 'Ann', '--email', 'ann@example.com');
    expect(said.ok, said.text).toBe(true);
    site.release('0.2.3');
    expect(site.command('update', '--check').text).toContain('0.2.3 is out');
    site.stop();
    expect(site.exitCode()).toBe(0);
    site.quiet();
    site.restart();
    await finished(site, '0.2.3');
    await answers(port);
    expect(site.version()).toBe('0.2.3');
    site.release('0.3.0', { database: '0.3.0' });
    const updated = site.command('update');
    expect(updated.ok, updated.text).toBe(true);
    await answers(port);
    expect(site.version()).toBe('0.3.0');
    const back = site.command('rollback');
    expect(back.ok, back.text).toBe(true);
    await answers(port);
    expect(site.version()).toBe('0.2.3');
    // Whoever may write there could have root run anything.
    docker('exec', 'componentor-updates-all', 'chown', '1000', `${FOLDER}/storage/programs`);
    const refused = site.command('update');
    expect(refused.ok).toBe(false);
    expect(refused.text).toContain('belongs to the user #1000, so root doesn\'t run the programs there');
    site.stop();
    docker('start', 'componentor-updates-all');
    await expect.poll(() => docker('inspect', '--format', '{{.State.Running}}', 'componentor-updates-all').trim()).toBe('false');
    expect(site.exitCode()).toBe(1);
  } finally {
    site.clean();
  }
});

test('a change of the database ends with its starter, also when that is killed', async ({ port }) => {
  const site = linux('killed', port + 4);
  const sh = (words) => docker('exec', '--env', 'HOME=/other', 'componentor-updates-killed', 'sh', '-c', words).trim();
  try {
    await answers(port + 4);
    // Another site beside the first one, because the container ends with that.
    const program = 'programs/0.3.0/componentor-server';
    sh(`umask 077 && mkdir -p /other/Componentor/storage/programs/0.3.0 && cd /other/Componentor/storage && printf '#!/bin/sh\\necho $$ $PPID > /other/new && mv /other/new /other/pids && exec sleep 600\\n' > ${program} && chmod 755 ${program}`);
    const sha256 = sh(`sha256sum /other/Componentor/storage/${program}`).split(' ')[0];
    const change = { id: crypto.randomUUID(), from: '0.2.2', to: '0.3.0', step: 'planned', by_hand: true, migrates: true, undo: true };
    const state = JSON.stringify({ launched: '0.2.2', current: '0.2.2', versions: [{ version: '0.3.0', sha256 }], switch: change });
    sh(`echo '${state}' > /other/Componentor/storage/programs/state.json`);
    docker('exec', '-d', '--env', 'HOME=/other', 'componentor-updates-killed', 'sh', '-c', 'exec /download/componentor-0.2.2/componentor-server serve --port 8100 > /other/said 2>&1');
    await expect.poll(() => sh('cat /other/pids 2>/dev/null || cat /other/said /other/Componentor/storage/programs/state.json')).toMatch(/^\d+ \d+$/);
    const [changing, starter] = sh('cat /other/pids').split(' ');
    const isThere = () => sh(`[ -d /proc/${changing} ] && echo yes || echo no`);
    expect(isThere()).toBe('yes');
    sh(`kill -9 ${starter}`);
    await expect.poll(isThere).toBe('no');
  } finally {
    site.clean();
  }
});

test('without certificates, it says what is missing', async ({ port }) => {
  const site = linux('bare', port + 2, [], { certificates: false });
  try {
    await answers(port + 2);
    const said = site.command('update');
    expect(said.ok).toBe(false);
    expect(said.text).toMatch(/certificate/i);
  } finally {
    site.clean();
  }
});

test('on a disk that is full when the site changes its version, the old one goes on, once', async ({ port }) => {
  const site = linux('late', port + 3, ['--tmpfs', `${FOLDER}/storage/programs:exec,size=1g`]);
  const inside = (words) => docker('exec', 'componentor-updates-late', 'sh', '-c', `cd ${FOLDER}/storage/programs && ${words}`);
  try {
    await answers(port + 3);
    expect(site.command('setup', '--title', 'Harbour', '--name', 'Ann', '--email', 'ann@example.com').ok).toBe(true);
    site.release('0.2.3');
    // The disk is full from the moment when the switch is written down.
    docker('exec', '-d', 'componentor-updates-late', 'sh', '-c', `cd ${FOLDER}/storage/programs && until grep -q planned state.json 2>/dev/null; do :; done; dd if=/dev/zero of=filler bs=4k; date > filled`);
    const waiting = spawn('docker', ['exec', 'componentor-updates-late', '/download/componentor-0.2.2/componentor-server', 'update'], { stdio: 'ignore' });
    await expect.poll(() => spawnSync('docker', ['exec', 'componentor-updates-late', 'ls', `${FOLDER}/storage/programs/filled`]).status, { timeout: 120_000 }).toBe(0);
    await answers(port + 3);
    // The same programs run for a while: it isn't tried again and again.
    const programs = () => docker('exec', 'componentor-updates-late', 'sh', '-c', 'for one in /proc/[0-9]*; do tr "\\0" " " < $one/cmdline | grep -q "server [s]erve" && echo $one; done; true');
    await expect.poll(async () => {
      const before = programs();
      await new Promise((done) => { setTimeout(done, 12_000); });
      return programs() === before;
    }, { timeout: 60_000 }).toBe(true);
    // As soon as there is room, it says what came of it. If the disk was full too late, it has simply worked.
    inside('rm filler');
    await expect.poll(() => site.state()?.switch ?? null, { timeout: 60_000 }).toBeNull();
    const { last } = site.state();
    expect([last.to, last.worked || last.why.what]).toEqual(['0.2.3', last.worked ? true : 'no_room']);
    await new Promise((done) => { waiting.exitCode === null ? waiting.once('exit', done) : done(); });
    await answers(port + 3);
  } finally {
    site.clean();
  }
});

for (const [when, room] of [['before it begins', '40m'], ['while it unpacks', '']]) {
  test(`on a full disk ${when}, the site goes on and says so`, async ({ port }) => {
    // The second one has room enough by what we expect, and then something else fills the disk.
    const site = linux('full', port + 1, ['--tmpfs', `${FOLDER}/storage/programs:exec,size=${room || '3g'}`]);
    try {
      await answers(port + 1);
      expect(site.command('setup', '--title', 'Harbour', '--name', 'Ann', '--email', 'ann@example.com').ok).toBe(true);
      site.release('0.2.3');
      if (!room) {
        // Whatever is free now goes away as soon as the download begins.
        docker('exec', '-d', 'componentor-updates-full', 'sh', '-c', `cd ${FOLDER}/storage/programs && until ls -d .new-*/ 2>/dev/null; do :; done; dd if=/dev/zero of=filler bs=1M`);
      }
      const said = site.command('update');
      expect(said.ok, said.text).toBe(false);
      expect(said.text).toContain('no-room');
      await answers(port + 1);
      expect(site.version()).toBe('0.2.2');
      if (!room) docker('exec', 'componentor-updates-full', 'rm', `${FOLDER}/storage/programs/filler`);
      else return;
      const again = site.command('update');
      expect(again.ok, again.text).toBe(true);
      await answers(port + 1);
      expect(site.version()).toBe('0.2.3');
    } finally {
      site.clean();
    }
  });
}
