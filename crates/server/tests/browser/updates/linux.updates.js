// The same on Linux, in a container of a new system with nothing else installed. The program doesn't know that it is in
// one, because only our own image says so.
import { execFileSync, spawn, spawnSync } from 'node:child_process';
import { cpSync, existsSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { expect, test as base } from '@playwright/test';
import { empty, NAME, sign, work } from './places.js';
import { answers } from './site.js';
import { Visitors } from './visitors.js';

const test = base.extend({ port: [0, { option: true }] });
const docker = (...words) => execFileSync('docker', words, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] });
// What the package `ca-certificates` has. Every program needs them for HTTPS.
const CERTIFICATES = ['/etc/ssl/cert.pem', '/etc/ssl/certs/ca-certificates.crt'].find(existsSync);
const FOLDER = '/root/Componentor';

/** A site with 0.11.0, and a release server that only it can reach. `more` is for `docker run`. */
function linux(name, port, more = [], { certificates = true } = {}) {
  const id = `${NAME}-${name}`;
  const folder = empty(join(work, `linux-${name}`));
  const program = `/download/componentor-0.11.0/componentor-server`;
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
    /** The same, while visitors go on. */
    commandMeanwhile: (...words) => new Promise((done) => {
      const child = spawn('docker', ['exec', id, program, ...words]);
      let text = '';
      for (const from of [child.stdout, child.stderr]) from.setEncoding('utf8').on('data', (piece) => { text += piece; });
      child.on('close', (status) => done({ ok: status === 0, text }));
    }),
    state: () => JSON.parse(spawnSync('docker', ['exec', id, 'cat', `${FOLDER}/storage/programs/state.json`], { encoding: 'utf8' }).stdout || 'null'),
    /** While it's stopped: as if nobody had changed anything for an hour, and it were time to ask. */
    quiet() {
      const here = mkdtempSync(join(tmpdir(), 'componentor-database-'));
      const file = join(here, 'database.sqlite');
      docker('cp', `${id}:${FOLDER}/storage/app/database.sqlite`, file);
      // The last that was written can still be in this one, which is as good for SQLite.
      const { status } = spawnSync('docker', ['cp', `${id}:${FOLDER}/storage/app/database.sqlite-wal`, `${file}-wal`]);
      const database = new DatabaseSync(file);
      const before = new Date(Date.now() - 3_600_000).toISOString().replace(/\.\d+Z$/, '+00:00');
      database.prepare('update changes set created_at = ?').run(before);
      database.prepare('update updates set next_at = ?').run(before);
      database.exec('pragma wal_checkpoint(truncate); pragma journal_mode = delete;');
      database.close();
      docker('cp', file, `${id}:${FOLDER}/storage/app/database.sqlite`);
      if (status === 0) {
        writeFileSync(`${file}-wal`, '');
        docker('cp', `${file}-wal`, `${id}:${FOLDER}/storage/app/database.sqlite-wal`);
      }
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
    `[ -d /download ] || { mkdir /download && tar -xzf /work/files/v0.11.0/componentor-0.11.0-linux-arm64.tar.gz -C /download; }; exec ${program} serve`,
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
    site.release('0.11.1');
    expect(site.command('update', '--check').text).toContain('0.11.1 is out');
    site.stop();
    expect(site.exitCode()).toBe(0);
    site.quiet();
    site.restart();
    await finished(site, '0.11.1');
    await answers(port);
    expect(site.version()).toBe('0.11.1');
    site.release('0.12.0', { database: '0.12.0' });
    const visitors = new Visitors({ port });
    visitors.look();
    const change = async (word, version) => {
      const { ok, text } = await site.commandMeanwhile(word);
      expect(ok, text).toBe(true);
      const { pages } = visitors.counts;
      await expect.poll(() => visitors.counts.pages, { timeout: 60_000 }).toBeGreaterThan(pages + 200);
      expect(site.version()).toBe(version);
    };
    try {
      await change('update', '0.12.0');
      await change('rollback', '0.11.1');
    } finally {
      await visitors.end();
    }
    console.log('linux', JSON.stringify({ requests: visitors.counts, longest: visitors.longest }));
    expect(visitors.failed).toEqual([]);
    // Whoever may write there could have root run anything.
    docker('exec', `${NAME}-all`, 'chown', '1000', `${FOLDER}/storage/programs`);
    const refused = site.command('update');
    expect(refused.ok).toBe(false);
    expect(refused.text).toContain('belongs to the user #1000, so root doesn\'t run the programs there');
    site.stop();
    docker('start', `${NAME}-all`);
    await expect.poll(() => docker('inspect', '--format', '{{.State.Running}}', `${NAME}-all`).trim()).toBe('false');
    expect(site.exitCode()).toBe(1);
  } finally {
    site.clean();
  }
});

test('a change of the database ends with its starter, also when that is killed', async ({ port }) => {
  const site = linux('killed', port + 4);
  const sh = (words) => docker('exec', '--env', 'HOME=/other', `${NAME}-killed`, 'sh', '-c', words).trim();
  try {
    await answers(port + 4);
    // Another site beside the first one, because the container ends with that.
    const program = 'programs/0.12.0/componentor-server';
    sh(`umask 077 && mkdir -p /other/Componentor/storage/programs/0.12.0 && cd /other/Componentor/storage && printf '#!/bin/sh\\necho $$ $PPID > /other/new && mv /other/new /other/pids && exec sleep 600\\n' > ${program} && chmod 755 ${program}`);
    const sha256 = sh(`sha256sum /other/Componentor/storage/${program}`).split(' ')[0];
    const change = { id: crypto.randomUUID(), from: '0.11.0', to: '0.12.0', step: 'planned', by_hand: true, migrates: true, undo: true };
    const state = JSON.stringify({ launched: '0.11.0', current: '0.11.0', versions: [{ version: '0.12.0', sha256 }], switch: change });
    sh(`echo '${state}' > /other/Componentor/storage/programs/state.json`);
    docker('exec', '-d', '--env', 'HOME=/other', `${NAME}-killed`, 'sh', '-c', 'exec /download/componentor-0.11.0/componentor-server serve --port 8100 > /other/said 2>&1');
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

// The way beside takes the first step within a few milliseconds, so looking for `planned` in the file mostly comes too late.
for (const [index, [when, until, where]] of [
  ['when the new version is there', '[ -e 0.11.1/componentor-server ]', '/storage/programs'],
  ['when the change begins', 'grep -Eq "planned|migrating|trying" state.json 2>/dev/null', '/storage/programs'],
  ['when the change begins, with its database', 'grep -Eq "planned|migrating|trying" state.json 2>/dev/null', '/storage'],
  // Not as soon as the new version is kept: then the change hasn't begun.
  ['when the site has changed', 'grep -Eq "\\"current\\": *\\"0.11.1\\"" state.json 2>/dev/null', '/storage'],
].entries()) {
  test(`on a disk that is full ${when}, the site goes on, and says what came of it later`, async ({ port }) => {
    const name = `late${index}`;
    const at = port + 5 + index;
    const site = linux(name, at, ['--tmpfs', `${FOLDER}${where}:exec,size=1g`]);
    const inside = (words) => docker('exec', `${NAME}-${name}`, 'sh', '-c', `cd ${FOLDER}/storage/programs && ${words}`);
    try {
      await answers(at);
      expect(site.command('setup', '--title', 'Harbour', '--name', 'Ann', '--email', 'ann@example.com').ok).toBe(true);
      site.release('0.11.1');
      const visitors = new Visitors({ port: at });
      visitors.look();
      docker('exec', '-d', `${NAME}-${name}`, 'sh', '-c', `cd ${FOLDER}/storage/programs && until ${until}; do :; done; dd if=/dev/zero of=filler bs=4k; date > /filled`);
      const waiting = site.commandMeanwhile('update');
      await expect.poll(() => spawnSync('docker', ['exec', `${NAME}-${name}`, 'ls', '/filled']).status, { timeout: 120_000 }).toBe(0);
      await answers(at);
      const programs = () => inside('for one in /proc/[0-9]*; do tr "\\0" " " < $one/cmdline | grep -q "server [s]erve" && echo $one; done; true');
      await expect.poll(async () => {
        const before = programs();
        await new Promise((done) => { setTimeout(done, 12_000); });
        return programs() === before;
      }, { timeout: 120_000 }).toBe(true);
      const during = site.state();
      inside('rm filler');
      // What came of it is written once there is room again, by the site itself.
      await expect.poll(() => {
        const state = site.state();
        return Boolean(state?.last) && !state.switch;
      }, { timeout: 60_000 }).toBe(true);
      const { last, current } = site.state();
      const said = await waiting;
      await visitors.end();
      console.log(when, JSON.stringify([during?.switch, during?.last?.why, last, current]), said.text.slice(-300), JSON.stringify([visitors.counts, visitors.failed]), docker('logs', `${NAME}-${name}`).slice(-600));
      expect([last.to, last.worked || last.why.what]).toEqual(['0.11.1', last.worked ? true : 'no_room']);
      expect(current).toBe(last.worked ? '0.11.1' : '0.11.0');
      expect(visitors.failed).toEqual([]);
      // And the next one works.
      if (!last.worked) {
        const again = site.command('update');
        expect(again.ok, again.text).toBe(true);
      }
      await answers(at);
      expect(site.state().current).toBe('0.11.1');
    } finally {
      site.clean();
    }
  });
}

for (const [when, room] of [['before it begins', '40m'], ['while it unpacks', '']]) {
  test(`on a full disk ${when}, the site goes on and says so`, async ({ port }) => {
    // The second one has room enough by what we expect, and then something else fills the disk.
    const site = linux('full', port + 1, ['--tmpfs', `${FOLDER}/storage/programs:exec,size=${room || '3g'}`]);
    try {
      await answers(port + 1);
      expect(site.command('setup', '--title', 'Harbour', '--name', 'Ann', '--email', 'ann@example.com').ok).toBe(true);
      site.release('0.11.1');
      if (!room) {
        // Whatever is free now goes away as soon as the download begins.
        docker('exec', '-d', `${NAME}-full`, 'sh', '-c', `cd ${FOLDER}/storage/programs && until ls -d .new-*/ 2>/dev/null; do :; done; dd if=/dev/zero of=filler bs=1M`);
      }
      const said = site.command('update');
      expect(said.ok, said.text).toBe(false);
      expect(said.text).toContain('no-room');
      await answers(port + 1);
      expect(site.version()).toBe('0.11.0');
      if (!room) docker('exec', `${NAME}-full`, 'rm', `${FOLDER}/storage/programs/filler`);
      else return;
      const again = site.command('update');
      expect(again.ok, again.text).toBe(true);
      await answers(port + 1);
      expect(site.version()).toBe('0.11.1');
    } finally {
      site.clean();
    }
  });
}
