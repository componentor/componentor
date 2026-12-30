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

  /** Somebody chose this one. Whether it's on the page. */
  picked({ id, name, description, decorative, trash, file }, then = this.then) {
    const { width, height, copies } = file;
    this.known.set(id, copies);
    return then({ picture: id, ...(description && { description }), ...(decorative && { decorative }) }, [{ id, name, state: trash ? 'trash' : 'there', width, height, copies }]) !== false;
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
