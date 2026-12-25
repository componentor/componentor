// A site that somebody started from what they downloaded, in an empty home folder.
import { execFileSync, spawn, spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { expect } from '@playwright/test';
import { archiveOf, system } from './places.js';

export const up = (port) => fetch(`http://localhost:${port}/up`).then(({ status }) => status, () => 0);

export function download(version, { from = '', port }) {
  const folder = realpathSync(mkdtempSync(join(tmpdir(), 'componentor-updates-')));
  const home = join(folder, 'home');
  mkdirSync(home);
  const unpack = (one) => {
    execFileSync('tar', ['-xzf', archiveOf(one, system), '-C', folder]);
    return join(folder, `componentor-${one}`, 'componentor-server');
  };
  const program = unpack(version);
  const env = { HOME: home, PATH: process.env.PATH, COMPONENTOR_CONTACT: 'off', UPDATES_FROM: from };
  const programs = join(home, 'Componentor/storage/programs');
  const running = new Set();
  return {
    folder, home, program, programs, unpack,
    state: () => (existsSync(join(programs, 'state.json')) ? JSON.parse(readFileSync(join(programs, 'state.json'), 'utf8')) : null),
    start({ at = port, with: which = program, more = {}, words = [] } = {}) {
      const child = spawn(which, ['serve', '--port', String(at), ...words], { cwd: home, env: { ...env, ...more }, stdio: ['ignore', 'pipe', 'pipe'] });
      const one = { child, text: '', ended: new Promise((done) => { child.once('exit', (code, signal) => { running.delete(one); done(code ?? signal); }); }) };
      for (const stream of [child.stdout, child.stderr]) stream.on('data', (piece) => { one.text += piece; });
      running.add(one);
      return one;
    },
    command(...words) {
      const { status, stdout, stderr } = spawnSync(program, words, { cwd: home, env, encoding: 'utf8' });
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

export const answers = (port) => expect.poll(() => up(port), { timeout: 60_000 }).toBe(200);
