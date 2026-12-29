// The pages about icon sets. Files that are chosen or dropped are sent at once, with the form that works without scripts too.
import { dropping } from './media/drop.js';

const form = document.querySelector('[data-bring]');

if (form) {
  const field = form.querySelector('[type=file]');
  const send = () => {
    const reading = form.querySelector('[data-reading]');
    reading.textContent = reading.dataset.reading;
    form.submit();
  };
  // Those that were chosen before this script was here go too.
  if (field.files.length) send();
  field.addEventListener('change', () => field.files.length && send());
  // Someone comes back with the button of the browser, to the page as it was left.
  addEventListener('pageshow', ({ persisted: isBack }) => {
    if (!isBack) return;
    form.querySelector('[data-reading]').textContent = '';
    field.value = '';
  });
  const curtain = document.querySelector('[data-drop-window]');
  dropping((event) => (curtain.hidden = !event), (files) => {
    if (!files.length) return;
    const chosen = new DataTransfer();
    for (const file of files) chosen.items.add(file);
    field.files = chosen.files;
    send();
  });
}
