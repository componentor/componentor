// The pictures for the page: the library to pick one from, and new files on their way to it.
import { Picker } from '../editor/picker.js';
import { $, toast, words } from '../media/common.js';
import { sendTo } from '../media/send.js';
import { Lost, problemOf, wrongWith } from '../media/uploads.js';

const SMALL = 480;

const imageOf = (copies = []) => {
  const copy = copies.findLast(({ kind, width }) => kind !== 'first_frame' && width <= SMALL) ?? copies[0];
  if (!copy) return null;
  const image = new Image();
  image.alt = '';
  image.loading = 'lazy';
  // It takes its place before it's there, so nothing below it moves away from somebody who is about to press.
  image.width = copy.width;
  image.style.aspectRatio = `${copy.width} / ${copy.height}`;
  image.src = copy.address;
  return image;
};

/** A picture from the beginning of a video, or null when this browser can't play it. */
async function stillOf(file) {
  const film = Object.assign(document.createElement('video'), { muted: true, playsInline: true, preload: 'auto', src: URL.createObjectURL(file) });
  try {
    const heard = (name) => new Promise((resolve, reject) => {
      film.addEventListener(name, resolve, { once: true });
      film.addEventListener('error', reject, { once: true });
    });
    await heard('loadeddata');
    // The very first one is often black.
    const isThere = heard('seeked');
    film.currentTime = Math.min(.1, film.duration / 2);
    await isThere;
    const canvas = Object.assign(document.createElement('canvas'), { width: film.videoWidth, height: film.videoHeight });
    canvas.getContext('2d').drawImage(film, 0, 0);
    const blob = await new Promise((resolve) => canvas.toBlob(resolve, 'image/jpeg', .9));
    return blob && new File([blob], `${file.name.replace(/\.[^.]*$/, '')}.jpg`, { type: blob.type });
  } catch {
    return null;
  } finally {
    URL.revokeObjectURL(film.src);
  }
}

export class Library {
  /** `waiting` keeps those that are on their way, and those that never arrived. */
  constructor({ files, say, waiting }) {
    Object.assign(this, { files, say, waiting });
    this.known = new Map();
    this.names = new Map();
    this.send = sendTo((file) => `/api/v1/media?name=${encodeURIComponent(file.name)}`, files);
    this.picker = new Picker($('#picker'), {
      shown: ({ file }) => imageOf(file.copies) ?? '',
      picked: (picture) => this.picked(picture) || toast(this.say('picture-in-library')),
      chose: (file) => this.upload(file),
      failed: () => toast(words('failed')),
    });
  }

  /** What the site says about the pictures of the page. */
  learn(pictures = []) {
    for (const { id, copies } of pictures) this.known.set(id, copies);
  }

  shotOf(id) {
    return imageOf(this.known.get(id));
  }

  /** What the fields with pictures in rows use of it. */
  forFields() {
    return { shot: (id) => this.shotOf(id), nameOf: (id) => this.names.get(id), learn: ({ id, name, file }) => { this.known.set(id, file.copies); this.names.set(id, name); }, picker: this.picker, files: this.files };
  }

  /** Let somebody choose one. `then` gets its settings, and the picture as the core reads it, and says whether it's on the page. */
  choose(then) {
    this.then = then;
    this.picker.open();
  }

  /** Let somebody choose one that has a video. */
  chooseFilm(then) {
    this.choose((props, [picture]) => {
      if (picture.film) return then(props, [picture]);
      toast(this.say('film-none'));
      return true;
    });
  }

  /** Send a video of somebody's own. What is seen before it plays is a picture from its beginning, which is made here: only a
   * browser can read it. The picture is in the library then, and the video belongs to it. */
  async sendFilm(file, then) {
    const key = `film ${crypto.randomUUID()}`;
    const wrong = (text) => this.waiting.set(key, { isShort: false, title: this.say('film-not-there', { name: file.name }), text, acts: [{ label: 'waiting-let-go', run: () => this.waiting.drop(key) }] });
    this.waiting.set(key, { isShort: true });
    toast(this.say('film-on-its-way'));
    const still = await stillOf(file);
    if (!still) return wrong(this.say('film-unplayable'));
    try {
      const send = async (what, address) => {
        const said = await sendTo(() => address, { ...this.files, largest: Infinity })(what, () => {}, new AbortController().signal);
        if (said.error) throw said.error;
        return said.picture;
      };
      const { id } = await send(still, `/api/v1/media?name=${encodeURIComponent(still.name)}`);
      const picture = await send(file, `/api/v1/media/${id}/film`);
      this.picked(picture, then);
      this.waiting.drop(key);
    } catch (error) {
      if (error instanceof Lost) wrong(this.say('picture-lost'));
      else if (error.code) wrong(error.code === 'video' ? error.message : problemOf(error, this.files).text);
      else throw error;
    }
    return undefined;
  }

  /** Somebody chose this one. Whether it's on the page. */
  picked({ id, name, description, decorative, trash, file }, then = this.then) {
    const { width, height, copies, film } = file;
    this.known.set(id, copies);
    return then({ picture: id, ...(description && { description }), ...(decorative && { decorative }) }, [{ id, name, state: trash ? 'trash' : 'there', width, height, copies, ...(film && { film }) }]) !== false;
  }

  upload(file, { then } = this) {
    const wrong = wrongWith(file, this.files);
    if (wrong) {
      toast(wrong);
      return null;
    }
    toast(this.say('picture-on-its-way'));
    return this.deliver(file, then, `picture ${crypto.randomUUID()}`);
  }

  async deliver(file, then, key) {
    this.waiting.set(key, { isShort: true });
    let said;
    try {
      said = await this.send(file, () => {}, new AbortController().signal);
    } catch (error) {
      if (!(error instanceof Lost)) throw error;
      said = { error: { code: 'lost', message: this.say('picture-lost') } };
    }
    if (!said.error) {
      if (this.picked(said.picture, then)) this.waiting.drop(key);
      else {
        // What it was for is gone by now. The picture isn't, and whoever sent it can have looked away meanwhile.
        this.waiting.set(key, {
          isShort: false, title: this.say('picture-not-there', { name: file.name }), text: this.say('picture-in-library'), acts: [{ label: 'understood', run: () => this.waiting.drop(key) }],
        });
      }
      return;
    }
    this.waiting.set(key, {
      isShort: false,
      title: this.say('picture-not-there', { name: file.name }),
      text: problemOf(said.error, this.files).text,
      acts: [{ label: 'try-again', run: () => this.deliver(file, then, key) }, { label: 'waiting-let-go', run: () => this.waiting.drop(key) }],
    });
  }
}
