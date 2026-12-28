// The commands that whoever runs a site gives, for the sites that the tests start.
import { execFileSync } from 'node:child_process';
import { resolve } from 'node:path';
import { CRATE, PORT, serverEnv } from './servers.js';

/** The program that the server runs. Not through Cargo, which waits for every other build on the computer. */
const PROGRAM = resolve(CRATE, process.env.CARGO_TARGET_DIR ?? '../../target', 'debug/componentor-server');

/** Each browser has a site of its own, `first` ports after the one that they share. */
export const portOf = (testInfo, first = 1) => PORT + first + testInfo.config.projects.findIndex(({ name }) => name === testInfo.project.name);

/** Run a command on the server, as whoever runs the site would. */
export const command = (port, ...words) => execFileSync(
  PROGRAM,
  words,
  { cwd: CRATE, env: { ...process.env, ...serverEnv(port) }, encoding: 'utf8' },
);
export const linkIn = (printed) => printed.match(/http\S+\/dashboard\/link#[0-9a-f]{64}/)[0];
