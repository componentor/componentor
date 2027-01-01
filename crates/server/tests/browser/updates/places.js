// Where the programs of these tests are, and how a list of them is signed.
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

export const repository = fileURLToPath(new URL('../../../../../', import.meta.url));
export const work = join(repository, 'target/updates-test');
/** What the containers, volumes and images of this copy of the repository are called. */
export const NAME = process.env.UPDATES_NAME ?? 'componentor-updates';
/** Where the ports of these tests begin. They use the 1000 from there on. */
export const PORTS = Number(process.env.UPDATES_PORTS ?? 19_000);
/** The version of the commit in `OLD`. */
export const OLD = process.env.OLD
  ? execFileSync('git', ['show', `${process.env.OLD}:Cargo.toml`], { cwd: repository, encoding: 'utf8' }).match(/^version = "(.*)"$/m)[1]
  : null;
/** The version that last changed the database, as the first two programs say it: not every version does. */
export const DATABASE = [...readFileSync(join(repository, 'crates/server/database/migrations/mod.rs'), 'utf8').matchAll(/"(\d+\.\d+\.\d+)" => \[/g)].at(-1)[1];
export const VERSIONS = [...(OLD ? [OLD] : []), '0.10.0', '0.10.1', '0.11.0'];
export const system = process.platform === 'darwin' ? 'mac' : `linux-${process.arch === 'arm64' ? 'arm64' : 'x86_64'}`;
export const archiveOf = (version, platform) => join(work, 'files', `v${version}`, `componentor-${version}-${platform}.tar.gz`);
export const signer = join(work, 'componentor-sign');

/** Put a release in the list in `folder`, as release/sign-release.sh does. */
export function sign(folder, version, { database = DATABASE, notes = `What is new in ${version}.`, security = false, from = '0.10.0' } = {}) {
  mkdirSync(join(folder, 'updates'), { recursive: true });
  // A release has a file for each kind of computer. Nobody here gets those of the others.
  for (const platform of ['mac', 'linux-arm64', 'linux-x86_64']) {
    const file = join(folder, `v${version}`, `componentor-${version}-${platform}.tar.gz`);
    if (!existsSync(file)) writeFileSync(file, 'nothing');
  }
  const [en, nb] = [join(folder, 'notes.txt'), join(folder, 'notes.nb.txt')];
  writeFileSync(en, notes);
  writeFileSync(nb, `Dette er nytt i ${version}.`);
  execFileSync(signer, [
    'release', '--key', '1', '--keys', join(work, 'keys'), '--list', join(folder, 'updates/releases.json'), '--version', version,
    '--files', join(folder, `v${version}`), '--date', '2027-01-15', '--notes', en, '--notes-nb', nb, '--from', from,
    '--database', database, ...(security ? ['--security'] : []),
  ], { input: readFileSync(join(work, 'secret')), stdio: ['pipe', 'pipe', 'inherit'] });
}

/** Withdraw a release, as release/sign-release.sh does. */
export function withdraw(folder, version, why) {
  const file = join(folder, 'why.txt');
  writeFileSync(file, why);
  execFileSync(signer, [
    'withdraw', '--key', '1', '--keys', join(work, 'keys'), '--list', join(folder, 'updates/releases.json'), '--version', version,
    '--date', '2027-01-16', '--why', file,
  ], { input: readFileSync(join(work, 'secret')), stdio: ['pipe', 'pipe', 'inherit'] });
}

/** A release server on this computer, that has what is in `folder`. It remembers what it was asked. */
export async function serve(folder, port) {
  const asked = [];
  const server = createServer((request, response) => {
    asked.push({ url: request.url, headers: request.headers });
    const file = join(folder, request.url.replaceAll('..', ''));
    if (!existsSync(file)) return void response.writeHead(404).end();
    response.writeHead(200).end(readFileSync(file));
  });
  await new Promise((done) => { server.listen(port, '127.0.0.1', done); });
  return { asked, address: `http://127.0.0.1:${port}`, close: () => new Promise((done) => { server.close(done); server.closeAllConnections(); }) };
}

export const empty = (folder) => {
  rmSync(folder, { recursive: true, force: true });
  mkdirSync(folder, { recursive: true });
  return folder;
};
