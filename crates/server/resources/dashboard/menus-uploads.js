// Uploading a picture where one is chosen for an item. It goes to the media library like any other, and is chosen as soon
// as it's there. Files that are dropped on the window go where they belong: to the pictures, or to the icons.
import { dropping } from './media/drop.js';
import { sendTo } from './media/send.js';
import { Uploads } from './media/uploads.js';
import { bringIcons } from './menus-icons.js';
import { choosePicture, forPicture, forWhat } from './menus-picker.js';
import { $ } from './menus-sending.js';

const place = $('#picker [data-if-picture]');

if (place) {
  /** What the window was open for when somebody chose a file. */
  let its = null;
  const send = sendTo((file) => `/api/v1/media?name=${encodeURIComponent(file.name)}`, $('[data-uploads]', place).dataset);
  const uploads = new Uploads({
    // The same picture may be in the library already. Then it's that one that they mean.
    send: async (...file) => {
      const said = await send(...file);
      if (said.already) said.picture.isOld = true;
      return { ...said, already: false };
    },
    arrived: (picture) => choosePicture(picture, its, picture.isOld),
  });
  const take = ([file]) => {
    if (!file) return;
    its = forPicture();
    uploads.take([file]);
  };
  place.addEventListener('change', ({ target }) => {
    if (!target.matches('[data-files]')) return;
    take(target.files);
    target.value = '';
  });
  const curtain = $('#picker [data-drop-window]');
  const takers = { picture: take, icon: bringIcons };
  dropping((event) => (curtain.hidden = !event), (files) => takers[forWhat()](files), () => forWhat() in takers);
}
