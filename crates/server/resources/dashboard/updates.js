// While the version changes: shows how far it has come, also when the site is gone meanwhile, and then opens the page again,
// because the new version has files of its own.
import { refresh } from './refresh.js';

const version = () => document.querySelector('[data-version]')?.dataset.version;
const isChanging = () => document.querySelector('[data-changing]') !== null;
const first = version();

while (isChanging()) {
  await new Promise((done) => { setTimeout(done, 1000); });
  await refresh();
  if (version() !== first) location.reload();
}
