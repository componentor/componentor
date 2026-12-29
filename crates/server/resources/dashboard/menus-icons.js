// Bringing icons where one is chosen for an item.
import { bring, say } from './icons-sending.js';
import { again, forWhat } from './menus-picker.js';
import { $, inTurn } from './menus-sending.js';

const place = $('#picker [data-if-icon]');

/** Send files with icons, and show what came of them. */
export async function bringIcons(files) {
  if (!files.length) return;
  const set = await bring(place, files, inTurn);
  if (forWhat() !== 'icon') return;
  await again();
  if (set) $(`#picker [data-set-of-icons="${set}"]`)?.scrollIntoView({ block: 'nearest' });
}

if (place) {
  place.addEventListener('change', ({ target }) => {
    bringIcons([...target.files]);
    target.value = '';
  });
  // It's about what was brought while the window was open.
  document.addEventListener('close', ({ target }) => target.id === 'picker' && say(place), { capture: true });
}
