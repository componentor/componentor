// The ways to run what people download, each on a computer with nothing of ours on it.
import { execFileSync, spawn, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { chmodSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, realpathSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const releases = fileURLToPath(new URL('../../../../../target/release-files/', import.meta.url));
const files = process.env.RELEASE_FILES ?? join(releases, readdirSync(releases).sort().at(-1));
const named = (end) => join(files, readdirSync(files).find((name) => name.endsWith(end)) ?? `(no file ends with ${end})`);

/** It never tells us that it's there. Everything else is as somebody has it who has set up nothing. */
const QUIET = { COMPONENTOR_CONTACT: 'off' };
const run = (program, words, options = {}) => execFileSync(program, words, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'], ...options });

/** As whoever downloads it should: first the checksum. */
function checked(file) {
  const sum = createHash('sha256').update(readFileSync(file)).digest('hex');
  const known = readFileSync(join(files, 'SHA256SUMS'), 'utf8');
  if (!known.includes(`${sum}  ${basename(file)}\n`)) throw new Error(`${file} isn't what SHA256SUMS says`);
  return file;
}

/** Unpacked in an empty folder: where the program is. */
function unpacked(file) {
  const folder = realpathSync(mkdtempSync(join(tmpdir(), 'componentor-program-')));
  run('tar', ['-xzf', checked(file), '-C', folder]);
  return { folder, inside: join(folder, readdirSync(folder)[0]) };
}

const collect = (child) => {
  const seen = { text: '', code: undefined };
  for (const stream of [child.stdout, child.stderr]) stream.on('data', (piece) => { seen.text += piece; });
  child.on('exit', (code) => { seen.code = code; });
  return seen;
};

/** The program on this computer, for someone whose home folder is empty. */
const here = (file, before = []) => (port) => {
  const { folder, inside } = unpacked(named(file));
  const home = join(folder, 'home');
  mkdirSync(home);
  // Only what every program gets. Another folder's settings must not count either.
  const options = { cwd: home, env: { HOME: home, PATH: '/usr/bin:/bin', ...QUIET } };
  const [program, ...first] = [...before, join(inside, 'componentor-server')];
  let server;
  return {
    data: join(home, 'Componentor/storage'),
    outside: join(home, 'site.tar'),
    /** Run a command, and give what it says and whether it worked. */
    command: (...words) => {
      const { status, stdout, stderr } = spawnSync(program, [...first, ...words], { ...options, encoding: 'utf8' });
      return { ok: status === 0, text: stdout + stderr };
    },
    start() {
      server = spawn(program, [...first, '--port', String(port)], options);
      return collect(server);
    },
    async stop() {
      if (!server || server.exitCode !== null) return;
      const gone = new Promise((done) => { server.once('exit', done); });
      server.kill('SIGTERM');
      await gone;
    },
    /** While it's stopped. */
    offline(...words) { return this.command(...words); },
    clean: () => rmSync(folder, { recursive: true, force: true }),
  };
};

const docker = (...words) => run('docker', words);
const tryDocker = (...words) => {
  const { status, stdout, stderr } = spawnSync('docker', words, { encoding: 'utf8' });
  return { ok: status === 0, text: stdout + stderr };
};

/** A container for each start, with only the site's folder kept between them. */
const container = ({ image, platform, args, program, storage, more = [] }) => (port) => {
  const id = `componentor-program-${port}`;
  tryDocker('rm', '-f', id);
  tryDocker('volume', 'rm', '-f', id);
  const what = image();
  docker('volume', 'create', id);
  const base = ['--platform', platform, '--volume', `${id}:${storage}`, '--env', 'COMPONENTOR_CONTACT=off', ...more, ...what.more];
  return {
    outside: `${storage}/${args.length ? 'site.tar' : 'backups/site.tar'}`,
    volume: id,
    command: (...words) => tryDocker('exec', id, program, ...words),
    start({ lasting = true } = {}) {
      tryDocker('rm', '-f', id);
      // Without a volume the program needs the container's own disk.
      const kept = lasting ? base : base.filter((word, index) => index !== 2 && index !== 3 && word !== '--read-only');
      docker('run', '--detach', '--name', id, '--publish', `127.0.0.1:${port}:8000`, '--env', `APP_URL=http://localhost:${port}`, ...kept, what.name, ...args);
      return collect(spawn('docker', ['logs', '--follow', id], { stdio: ['ignore', 'pipe', 'pipe'] }));
    },
    async stop() { tryDocker('stop', '--time', '30', id); },
    /** With the same folder, and nothing else that runs. */
    offline: (...words) => tryDocker('run', '--rm', ...base, what.name, ...(args.length ? [program] : []), ...words),
    /** The same, with a file of this computer sent to it. */
    send(file, ...words) {
      const input = readFileSync(file);
      const { status, stdout, stderr } = spawnSync('docker', ['run', '-i', '--rm', ...base, what.name, ...(args.length ? [program] : []), ...words], { input, encoding: 'utf8', maxBuffer: 1e8 });
      return { ok: status === 0, text: stdout + stderr };
    },
    /** What is in the container, as a file of this computer. */
    fetch: (inside, to) => docker('cp', `${id}:${inside}`, to),
    /** The server is gone, and somebody begins on a new one. */
    lose() {
      tryDocker('rm', '-f', id);
      docker('volume', 'rm', id);
      docker('volume', 'create', id);
    },
    clean() {
      tryDocker('rm', '-f', id);
      tryDocker('volume', 'rm', '-f', id);
      what.clean();
    },
  };
};

/** The Linux program in a system that has nothing else. */
const linux = (file, platform, system) => container({
  image() {
    const { folder, inside } = unpacked(named(file));
    chmodSync(folder, 0o755);
    return { name: system, more: ['--volume', `${inside}:/download:ro`, '--env', 'SERVER_HOST=0.0.0.0'], clean: () => rmSync(folder, { recursive: true, force: true }) };
  },
  platform,
  program: '/download/componentor-server',
  args: ['/download/componentor-server'],
  storage: '/root/Componentor',
});

/** With nothing but the site's folder to write in, and the least memory that a site needs. */
const image = (processor) => container({
  image() {
    const loaded = run('docker', ['load', '--input', checked(named(`image-${processor}.tar.gz`))]);
    return { name: loaded.match(/Loaded image: (\S+)/)[1], more: ['--read-only', '--memory', '512m', '--memory-swap', '512m'], clean() {} };
  },
  platform: `linux/${processor}`,
  program: '/app/componentor-server',
  args: [],
  storage: '/app/storage',
});

const isMac = process.platform === 'darwin';
export const ways = {
  ...(isMac && {
    mac: here('-mac.tar.gz'),
    // On a Mac with Apple's processor, this is what Rosetta makes of it.
    'mac-intel': here('-mac.tar.gz', ['/usr/bin/arch', '-x86_64']),
  }),
  // On a Linux computer, the program as it is, without a container around it.
  ...(process.platform === 'linux' && { linux: here(process.arch === 'x64' ? 'linux-x86_64.tar.gz' : 'linux-arm64.tar.gz') }),
  // The oldest system that it should work on, and a new one.
  'linux-arm64-old': linux('linux-arm64.tar.gz', 'linux/arm64', 'debian:buster-slim'),
  'linux-arm64-new': linux('linux-arm64.tar.gz', 'linux/arm64', 'debian:trixie-slim'),
  'linux-x86_64-old': linux('linux-x86_64.tar.gz', 'linux/amd64', 'debian:buster-slim'),
  'linux-x86_64-new': linux('linux-x86_64.tar.gz', 'linux/amd64', 'debian:trixie-slim'),
  'image-arm64': image('arm64'),
  'image-x86_64': image('amd64'),
};
