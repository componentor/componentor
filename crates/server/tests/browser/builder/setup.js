// Builds the renderer for a browser, and the same one for this computer.
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

export const WORKSPACE = fileURLToPath(new URL('../../../../../', import.meta.url));

export default () => {
  const build = (...rest) => execFileSync('cargo', ['build', '--release', '--package', 'componentor-platform-browser', ...rest], { cwd: WORKSPACE, stdio: 'inherit' });
  build('--lib', '--target', 'wasm32-unknown-unknown');
  build('--example', 'answers');
};
