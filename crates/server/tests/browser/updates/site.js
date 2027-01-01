// A site that somebody started from what they downloaded, in an empty home folder.
import { execFileSync, spawn, spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { expect } from '@playwright/test';
import { archiveOf, system } from './places.js';

/** What a program has started, each as its number and its words. `pgrep` says less on Linux than on a Mac. */
export const startedBy = (pid) => execFileSync('ps', ['-wwaxo', 'ppid=,pid=,command='], { encoding: 'utf8' }).split('\n')
  .map((line) => line.trim().match(/^(\d+)\s+(\d+)\s+(.*)$/)).filter((found) => Number(found?.[1]) === pid)
  .map(([, , child, words]) => `${child} ${words}`);

export const up = (port) => fetch(`http://localhost:${port}/up`).then(({ status }) => status, () => 0);

export function download(version, { from = '', port }) {
  const folder = realpathSync(mkdtempSync(join(tmpdir(), 'componentor-updates-')));
  const home = join(folder, 'home');
  mkdirSync(home);
  const unpack = (one) => {
    execFileSync('tar', ['-xzf', archiveOf(one, system), '-C', folder]);
    const program = join(folder, `componentor-${one}`, 'componentor-server');
    // A Mac looks through each new program before its first start, one after another. With several tests at once, that takes
    // minutes, and it says nothing about ours.
    if (system === 'mac') execFileSync(program, ['--version'], { env: { HOME: home }, stdio: 'ignore' });
    return program;
  };
  const program = unpack(version);
  // These programs aren't optimized, and need the stack that .cargo/config.toml gives to what Cargo starts.
  const env = { HOME: home, PATH: process.env.PATH, COMPONENTOR_CONTACT: 'off', UPDATES_FROM: from, RUST_MIN_STACK: '8388608' };
  const programs = join(home, 'Componentor/storage/programs');
  const running = new Set();
  return {
    folder, home, program, programs, unpack,
    settings: (more) => Object.assign(env, more),
    state: () => (existsSync(join(programs, 'state.json')) ? JSON.parse(readFileSync(join(programs, 'state.json'), 'utf8')) : null),
    start({ at = port, with: which = program, more = {}, words = [] } = {}) {
      const child = spawn(which, ['serve', '--port', String(at), ...words], { cwd: home, env: { ...env, ...more }, stdio: ['ignore', 'pipe', 'pipe'] });
      const one = { child, text: '', ended: new Promise((done) => { child.once('exit', (code, signal) => { running.delete(one); done(code ?? signal); }); }) };
      for (const stream of [child.stdout, child.stderr]) stream.on('data', (piece) => { one.text += piece; });
      running.add(one);
      return one;
    },
    command(...words) {
      return this.commandOf(program, ...words);
    },
    /** A command of another version, such as the one that runs. */
    commandOf(which, ...words) {
      const { status, stdout, stderr } = spawnSync(which, words, { cwd: home, env, encoding: 'utf8' });
      return { ok: status === 0, text: stdout + stderr };
    },
    /** The same while this test goes on. */
    commandMeanwhile(...words) {
      const child = spawn(program, words, { cwd: home, env, stdio: ['ignore', 'pipe', 'pipe'] });
      let text = '';
      for (const stream of [child.stdout, child.stderr]) stream.on('data', (piece) => { text += piece; });
      return new Promise((done) => { child.once('exit', (code) => done({ ok: code === 0, text })); });
    },
    query(sql, ...values) {
      const database = new DatabaseSync(join(home, 'Componentor/storage/app/database.sqlite'), { timeout: 10_000 });
      try {
        return database.prepare(sql).all(...values);
      } finally {
        database.close();
      }
    },
    /** Once it changes to `version`, which `asked` is the command for. The command looks for the version, brings it and has it say
        what it is first. A Mac looks through a new program before that, in a line with those of others, which can take minutes. */
    async changesTo(version, asked) {
      let ended;
      asked.then(({ text }) => { ended = `The command ended: ${text}`; });
      await expect.poll(() => this.state()?.switch?.to ?? ended, { timeout: 480_000 }).toBe(version);
    },
    /** As if nobody had changed anything for an hour, and it were time to ask for new versions. */
    async quiet() {
      // It chooses a time of its own first.
      await expect.poll(() => this.query('select next_at from updates').length, { timeout: 90_000 }).toBe(1);
      const before = new Date(Date.now() - 3_600_000).toISOString().replace(/\.\d+Z$/, '+00:00');
      this.query('update changes set created_at = ?', before);
      this.query('update updates set next_at = ?', before);
    },
    async clean() {
      for (const one of running) {
        one.child.kill('SIGTERM');
        await one.ended;
      }
      rmSync(folder, { recursive: true, force: true });
    },
  };
}

/** Once it answers. Otherwise the error has what `running` said. */
export const answers = async (port, running) => {
  try {
    await expect.poll(() => up(port), { timeout: 60_000 }).toBe(200);
  } catch (error) {
    if (running) error.message += `\n\nThe site said:\n${running.text}`;
    throw error;
  }
};
