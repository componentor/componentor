// Builds the programs of these tests: three versions from the last commit, which trust a key of their own.
import { execFileSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { archiveOf, empty, NAME, OLD, repository, signer, system, VERSIONS, work } from './places.js';

const run = (program, words, options = {}) => execFileSync(program, words, { stdio: ['ignore', 'inherit', 'inherit'], ...options });
const JOBS = process.env.CARGO_BUILD_JOBS ?? '6';
/** As what people download, but quick to build. It must not be one for developers, because those never update. */
const PROFILE = { CARGO_PROFILE_DEV_DEBUG_ASSERTIONS: 'false', CARGO_PROFILE_DEV_DEBUG: '0', CARGO_PROFILE_DEV_STRIP: 'debuginfo' };
const MIGRATION = `use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("only_in_two", |table| {
        table.integer("id").primary();
    });
  // On a table that everybody uses, so that a version that goes on meanwhile meets it.
  step.add_column("posts", "only_in_two", |table| {
    table.string("only_in_two").nullable();
  });
  step.add_index("posts", "only_in_two");
}
`;

/** Write only what differs, or Cargo builds everything again. */
function put(file, text) {
  if (!existsSync(file) || !readFileSync(file).equals(Buffer.from(text))) {
    mkdirSync(dirname(file), { recursive: true });
    writeFileSync(file, text);
  }
}

/** A commit, in the same folder each time. */
function extract(folder, commit = 'HEAD') {
  const fresh = empty(`${folder}-new`);
  const archive = execFileSync('git', ['archive', commit], { cwd: repository, maxBuffer: 1e9 });
  execFileSync('tar', ['-x', '-C', fresh], { input: archive });
  // By what is in the files, and not by their times.
  mkdirSync(folder, { recursive: true });
  run('rsync', ['--recursive', '--links', '--perms', '--checksum', '--delete', `${fresh}/`, `${folder}/`]);
  rmSync(fresh, { recursive: true });
}

/** The same as another version. */
function become(folder, version) {
  const cargo = readFileSync(join(folder, 'Cargo.toml'), 'utf8');
  put(join(folder, 'Cargo.toml'), cargo.replace(/^version = ".*"$/m, `version = "${version}"`));
  if (version === OLD) return;
  // The plugins inside it have the version of their program.
  for (const slug of ['email', 'forms', 'shop', 'stripe']) {
    const about = readFileSync(join(repository, 'plugins', slug, 'plugin.json'), 'utf8');
    put(join(folder, 'plugins', slug, 'plugin.json'), about.replace(/^  "version": ".*"/m, `  "version": "${version}"`));
  }
  const migrations = join(folder, 'crates/server/database/migrations');
  const added = join(migrations, '2027_01_15_000000_create_only_in_two.rs');
  const list = readFileSync(join(repository, 'crates/server/database/migrations/mod.rs'), 'utf8');
  if (version === '0.11.0') {
    put(added, MIGRATION);
    const end = '],\n    }';
    if (!list.includes(end)) throw new Error('the list of migrations looks different now');
    put(join(migrations, 'mod.rs'), list.replace(end, '],\n        "0.11.0" => ["2027_01_15_000000_create_only_in_two.rs"],\n    }'));
  } else {
    rmSync(added, { force: true });
    put(join(migrations, 'mod.rs'), list);
  }
}

function pack(program, version, platform) {
  const inside = empty(join(work, 'packing'));
  copyFileSync(program, join(inside, 'componentor-server'));
  // As release/sign-for-mac.sh does, with nobody's name: plugins must run under the same rules as in a release.
  if (platform === 'mac') run('codesign', ['--force', '--options', 'runtime', '--entitlements', join(repository, 'release/mac-exceptions.plist'), '--sign', '-', join(inside, 'componentor-server')]);
  copyFileSync(join(repository, 'release/README.txt'), join(inside, 'README.txt'));
  mkdirSync(join(work, 'files', `v${version}`), { recursive: true });
  run('python3', ['-I', join(repository, 'release/pack.py'), inside, `componentor-${version}`, '1800000000', archiveOf(version, platform)]);
}

export default function build() {
  const asked = process.argv.join(' ');
  const wantsLinux = system === 'mac' && (!asked.includes('--project') || /--project[= ](linux|again)/.test(asked));
  const platforms = [system, ...(wantsLinux ? ['linux-arm64'] : [])];
  const isThere = platforms.every((platform) => VERSIONS.every((version) => existsSync(archiveOf(version, platform))));
  if (process.env.UPDATES_KEEP && isThere) return;
  mkdirSync(work, { recursive: true });
  run('cargo', ['build', '-j', JOBS, '-p', 'componentor-releases', '--features', 'sign', '--bin', 'componentor-sign'], { cwd: repository });
  copyFileSync(join(repository, 'target/debug/componentor-sign'), signer);
  if (!existsSync(join(work, 'secret'))) {
    const keys = empty(join(work, 'keys'));
    writeFileSync(join(work, 'secret'), execFileSync(signer, ['new-key', '1', join(keys, '1.pub')]), { mode: 0o600 });
  }
  if (wantsLinux) {
    const image = 'FROM rust:1.100.1-slim-bookworm\nRUN apt-get update && apt-get install -y --no-install-recommends g++ make cmake\nRUN rustup target add wasm32-unknown-unknown\n';
    run('docker', ['build', '--quiet', '--platform', 'linux/arm64', '--tag', `${NAME}-build`, '-'], { input: image, stdio: ['pipe', 'inherit', 'inherit'] });
  }
  const words = ['build', '-j', JOBS, '-p', 'componentor-server'];
  const folder = join(work, 'source');
  for (const version of VERSIONS) {
    if (version === OLD || version === '0.10.0') extract(folder, version === OLD ? process.env.OLD : 'HEAD');
    become(folder, version);
    run('cargo', words, { cwd: folder, env: { ...process.env, ...PROFILE, COMPONENTOR_RELEASE_KEYS: join(work, 'keys'), CARGO_TARGET_DIR: join(work, 'target') } });
    pack(join(work, 'target/debug/componentor-server'), version, system);
  }
  for (const version of wantsLinux ? VERSIONS : []) {
    if (version === OLD || version === '0.10.0') extract(folder, version === OLD ? process.env.OLD : 'HEAD');
    become(folder, version);
    // Sent to it: in a folder that both see, a file that has just changed can still have its old length there.
    const input = execFileSync('tar', ['-c', '-C', folder, '.'], { maxBuffer: 2e9, env: { ...process.env, COPYFILE_DISABLE: '1' } });
    run('docker', [
      'run', '--rm', '--interactive', '--name', `${NAME}-build`, '--platform', 'linux/arm64', '--volume', `${NAME}-target:/target`,
      '--volume', `${NAME}-cargo:/usr/local/cargo/registry`, '--volume', `${join(work, 'keys')}:/keys:ro`, '--volume', `${work}:/out`,
      ...Object.entries({ ...PROFILE, COMPONENTOR_RELEASE_KEYS: '/keys', CARGO_TARGET_DIR: '/target' }).flatMap(([name, value]) => ['--env', `${name}=${value}`]),
      '--workdir', '/target', `${NAME}-build`, 'sh', '-c',
      `rm -rf source && mkdir source && tar -x -C source && cd source && export RUSTUP_TOOLCHAIN="$(ls /usr/local/rustup/toolchains)" && cargo ${words.join(' ')} && cp /target/debug/componentor-server /out/linux-program`,
    ], { input, stdio: ['pipe', 'inherit', 'inherit'] });
    pack(join(work, 'linux-program'), version, 'linux-arm64');
  }
}
