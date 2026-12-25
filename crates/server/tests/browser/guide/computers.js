// Computers to follow the guide on, each with nothing of ours on it. What is written there goes into a real terminal.
import { execFileSync, spawn, spawnSync } from 'node:child_process';
import { chmodSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const releases = fileURLToPath(new URL('../../../../../target/release-files/', import.meta.url));
const newest = () => join(releases, readdirSync(releases).sort().at(-1));
export const files = () => process.env.RELEASE_FILES ?? newest();
const named = (end) => {
  const name = readdirSync(files()).find((one) => one.endsWith(end));
  if (!name) throw new Error(`No file in ${files()} ends with ${end}`);
  return name;
};
export const version = () => readdirSync(files()).join().match(/componentor-(\d+\.\d+\.\d+)-/)[1];

/** The files that people download, from this computer. Linux in a container reaches it too. */
export async function downloads() {
  const server = createServer((request, answer) => {
    try {
      answer.end(readFileSync(join(files(), decodeURIComponent(request.url).replaceAll('/', ''))));
    } catch {
      answer.writeHead(404).end();
    }
  });
  await new Promise((ready) => server.listen(0, ready));
  return { port: server.address().port, stop: () => server.close() };
}

/** A program in a terminal. What it writes is without colors, and `type` presses keys. */
function terminal(program, words, options) {
  const child = spawn(program, words, { ...options, stdio: ['pipe', 'pipe', 'pipe'] });
  const seen = {
    text: '',
    code: undefined,
    type: (keys) => child.stdin.write(keys),
    done: undefined,
  };
  // eslint-disable-next-line no-control-regex
  const plain = (text) => text.replace(/\x1b\][^\x07\x1b]*(\x07|\x1b\\)|\x1b\[[0-9;?]*[ -/]*[@-~]/g, '').replaceAll('\r', '');
  let raw = '';
  for (const stream of [child.stdout, child.stderr]) {
    stream.setEncoding('utf8').on('data', (piece) => {
      raw += piece;
      seen.text = plain(raw);
    });
  }
  child.stdin.on('error', () => {});
  seen.done = new Promise((done) => {
    child.on('close', (code) => {
      seen.code = code;
      done(seen);
    });
  });
  return seen;
}

const TERMINAL = fileURLToPath(new URL('./terminal.py', import.meta.url));
const here = (shell, text, options) => terminal('python3', ['-I', TERMINAL, ...shell, `set -e\n${text}`], options);

/** It never tells us that it's there. */
const QUIET = { COMPONENTOR_CONTACT: 'off' };

/** This Mac, for someone whose home folder is empty. */
function mac(port) {
  const home = realpathSync(mkdtempSync(join(tmpdir(), 'componentor-guide-')));
  const env = { HOME: home, PATH: '/usr/bin:/bin', TERM: 'xterm-256color', LANG: 'en_US.UTF-8', SERVER_PORT: String(port), ...QUIET };
  return {
    places: ['mac'],
    address: `http://localhost:${port}`,
    reach: `http://localhost:${port}`,
    downloads: 'http://127.0.0.1',
    fit: (text) => text.replaceAll('localhost:8000', `localhost:${port}`).replaceAll('8001', String(port + 1)),
    open: (text) => here(['/bin/zsh', '-f', '-c'], text, { cwd: home, env }),
    claude: () => claude(home),
    clean: () => rmSync(home, { recursive: true, force: true }),
  };
}

/** Claude Code with a home folder and a keychain of its own. Without the second, it would write in the one of whoever
 * runs the test. */
function claude(home) {
  const program = spawnSync('which', ['claude'], { encoding: 'utf8' }).stdout.trim();
  if (!program) throw new Error('Claude Code isn\'t installed. GUIDE_WITHOUT_CLAUDE=1 leaves out its commands.');
  const bin = join(home, 'bin');
  const opened = join(home, 'opened');
  mkdirSync(bin);
  writeFileSync(join(bin, 'security'), `#!/usr/bin/env python3
import json, os, shlex, sys
file = ${JSON.stringify(join(home, 'keychain.json'))}
kept = json.load(open(file)) if os.path.exists(file) else {}
words = sys.argv[1:]
if words[:1] == ['-i']:
    words = shlex.split(sys.stdin.read())
after = lambda name: words[words.index(name) + 1] if name in words else ''
name = after('-s')
if words[0] == 'add-generic-password':
    kept[name] = after('-w') or bytes.fromhex(after('-X')).decode()
    json.dump(kept, open(file, 'w'))
elif words[0] == 'find-generic-password' and name in kept:
    print(kept[name])
elif words[0] != 'show-keychain-info':
    sys.exit(44)
`);
  // The browser is the one of the test.
  for (const name of ['open', 'xdg-open']) writeFileSync(join(bin, name), `#!/bin/sh\necho "$1" > '${opened}'\n`);
  for (const name of readdirSync(bin)) chmodSync(join(bin, name), 0o755);
  const env = {
    HOME: home, CLAUDE_CONFIG_DIR: join(home, '.claude'), USER: 'ann', TERM: 'xterm-256color', LANG: 'en_US.UTF-8',
    PATH: [bin, dirname(program), dirname(process.execPath), '/usr/bin', '/bin'].join(':'),
  };
  return {
    open: (text) => here(['/bin/sh', '-c'], text, { cwd: home, env }),
    /** Without a terminal, where it moves the cursor about instead of writing spaces. */
    plainly: (text) => terminal('/bin/sh', ['-c', `set -e\n${text}`], { cwd: home, env }),
    /** The address that it opened in the browser. */
    opened: () => readFileSync(opened, 'utf8').trim(),
  };
}

const docker = (...words) => execFileSync('docker', words, { encoding: 'utf8' });

/** A Linux with nothing but what it needs to download. */
const linux = (platform, own) => (port) => {
  const name = `componentor-guide-${port}`;
  spawnSync('docker', ['rm', '-f', name]);
  const system = `componentor-guide-linux:${own}`;
  execFileSync('docker', ['build', '--quiet', '--platform', platform, '--tag', system, '-'], {
    input: 'FROM debian:trixie-slim\nRUN apt-get update && apt-get install -y --no-install-recommends curl\nRUN useradd --create-home ann\nUSER ann\nWORKDIR /home/ann\n',
  });
  docker(
    'run', '--detach', '--init', '--platform', platform, '--name', name, '--publish', `127.0.0.1:${port}:8000`, '--add-host', 'host.docker.internal:host-gateway',
    // From outside the container, only this reaches it.
    '--env', 'SERVER_HOST=0.0.0.0', '--env', 'COMPONENTOR_CONTACT=off', '--env', 'TERM=xterm-256color', system, 'sleep', 'infinity',
  );
  return {
    places: ['linux', own],
    address: 'http://localhost:8000',
    reach: `http://127.0.0.1:${port}`,
    downloads: 'http://host.docker.internal',
    fit: (text) => text,
    open: (text) => terminal('docker', ['exec', '--interactive', name, 'script', '--quiet', '--return', '--command', `set -e\n${text}`, '/dev/null']),
    clean: () => spawnSync('docker', ['rm', '-f', name]),
  };
};

/** The image, with Docker on this computer. Only the names are others than in the guide, or a site that is here would
 * be replaced. */
function image(port) {
  const name = `componentor-guide-${port}`;
  const processor = process.arch === 'arm64' ? 'arm64' : 'amd64';
  const loaded = docker('load', '--input', join(files(), named(`image-${processor}.tar.gz`))).match(/Loaded image: (\S+)/)[1];
  docker('tag', loaded, `${name}:${version()}`);
  const clean = () => {
    spawnSync('docker', ['rm', '-f', name]);
    spawnSync('docker', ['volume', 'rm', '-f', name]);
  };
  clean();
  const folder = realpathSync(mkdtempSync(join(tmpdir(), 'componentor-guide-')));
  return {
    places: ['docker', 'server'],
    address: 'http://localhost:8000',
    reach: `http://127.0.0.1:${port}`,
    image: name,
    fit: (text) => text
      .replaceAll(/(--name |-v |docker (?:exec|stop|start|rm|logs) )componentor\b/g, `$1${name}`)
      .replaceAll('docker cp componentor:', `docker cp ${name}:`)
      .replaceAll('127.0.0.1:8000:', `127.0.0.1:${port}:`)
      .replaceAll(' -e APP_URL', ' -e COMPONENTOR_CONTACT=off -e APP_URL'),
    open: (text) => here(['/bin/sh', '-c'], text, { cwd: folder }),
    folder,
    empty: clean,
    clean() {
      clean();
      spawnSync('docker', ['rmi', `${name}:${version()}`]);
      rmSync(folder, { recursive: true, force: true });
    },
  };
}

export const computers = {
  ...(process.platform === 'darwin' && { mac }),
  'linux-arm64': linux('linux/arm64', 'linux-arm64'),
  'linux-x86_64': linux('linux/amd64', 'linux-x86_64'),
  image,
};
export const places = ['mac', 'linux', 'linux-arm64', 'linux-x86_64', 'docker', 'server', 'claude'];
