// The pictures of an entry while it's written: in the text, above it, and in the fields at the side.
//
// What is said about a picture is in the page or in a field, and this only shows it. It adds what the page doesn't know: how a
// picture looks, from the site, and the files that are on their way. So a picture is never on the page before it's on the
// site, and what isn't there yet is never saved.
import { api } from '../media/api.js';
import { $, $$, drawn, madeText, toast, words } from '../media/common.js';
import { begin } from '../media/moving.js';
import { sendTo } from '../media/send.js';
import { AT_ONCE, Lost, problemOf, wrongWith } from '../media/uploads.js';
import { addPictures, placePictures, removeLine } from './actions.js';
import { Dragging } from './dragging.js';
import { isUnfinished, newPicture } from './page.js';
import { Picker } from './picker.js';

/** The width that a copy usually has where only one is given. */
const USUAL = 1280;
const PICTURE = '[data-picture]';
const SAID = { description: '', decorative: false, caption: '', width: 'text' };

/** A picture in the text. */
class InText {
  constructor(surface, id) {
    Object.assign(this, { surface, id, key: `block ${id}`, isInText: true });
  }

  get line() {
    return this.surface.page.lines.find(({ id }) => id === this.id);
  }

  get isThere() {
    return Boolean(this.line);
  }

  get settings() {
    return this.line.settings;
  }

  say(settings, kind) {
    this.surface.describe(this.id, settings, kind);
  }

  /** Another picture here. Gives what takes it back, when there was one before. */
  put(given) {
    if (isUnfinished(this.line)) {
      this.surface.settle(this.id, given);
      return null;
    }
    const step = this.surface.describe(this.id, given);
    return step && (() => this.surface.takeBack(step));
  }

  remove() {
    const wasThere = !isUnfinished(this.line);
    const step = this.surface.removePicture(this.id);
    this.surface.go();
    return wasThere ? () => this.surface.takeBack(step) : null;
  }
}

/** A picture in a field: the main one, or one at the side. The field holds nothing until there is a picture. */
export class InField {
  constructor(name, { changed }) {
    Object.assign(this, { key: `field ${name}`, changed, isThere: true, isInText: false, settings: { picture: null, ...SAID } });
  }

  get value() {
    const { picture, description, decorative, only_shared: isOnlyShared } = this.settings;
    return picture ? { picture, ...(description && { description }), ...(decorative && { decorative }), ...(isOnlyShared && { only_shared: true }) } : null;
  }

  set value(value) {
    this.settings = { ...SAID, ...value, picture: value?.picture ?? null };
  }

  say(settings) {
    this.settings = { ...this.settings, ...settings };
    this.changed();
  }

  put(given) {
    const before = this.settings;
    this.say({ ...given, description: before.picture ? given.description : before.description || given.description });
    return before.picture ? () => this.say(before) : null;
  }

  remove() {
    const before = this.settings;
    this.say({ picture: null, ...SAID });
    return before.picture ? () => this.say(before) : null;
  }
}

export class Pictures {
  /** `editor` is the page around it. `files` says what a file can be, and `mayUpload` whether this person may send any. */
  constructor(editor, { mayUpload, files }) {
    Object.assign(this, { editor, mayUpload, files });
    /** What the site says about each picture: `{ state, width, height, copies, name }`. */
    this.known = new Map();
    /** The files on their way, by the place they are for. */
    this.uploads = new Map();
    /** Every element on the screen, and the place it shows. */
    this.places = new Map();
    this.send = sendTo((file) => `/api/v1/media?name=${encodeURIComponent(file.name)}`, files);
    this.picker = new Picker($('#picker', editor), {
      shown: (picture) => this.image(picture.file, { width: 480 }),
      picked: (picture) => this.pick(this.picking, picture),
      chose: (file) => this.upload(this.picking, file),
      failed: () => toast(words('failed')),
    });
    this.listen();
    addEventListener('beforeunload', (event) => this.onTheirWay().length && event.preventDefault());
  }

  /** What the fields with pictures in rows use of it. */
  forFields() {
    const isThere = (id) => this.known.get(id)?.copies && this.known.get(id).state !== 'gone';
    return { shot: (id) => (isThere(id) ? this.image(this.known.get(id), { width: 480 }) : null), nameOf: (id) => this.known.get(id)?.name, learn: (picture) => this.know(picture), picker: this.picker, files: this.files };
  }

  get surface() {
    return this.editor.surface;
  }

  // What the site says.

  /** The pictures of an entry, from the API. */
  learn(pictures = []) {
    for (const { id, ...picture } of pictures) this.known.set(id, picture);
    this.refresh();
  }

  /** One from the library. */
  know({ id, name, trash, file }) {
    this.known.set(id, { state: trash ? 'trash' : 'there', name, ...file });
  }

  /** Ask about a picture that came from the clipboard. */
  async ask(id) {
    if (this.known.has(id)) return;
    this.known.set(id, { state: 'unknown' });
    const { status, json } = await api('GET', `/media/${id}`);
    if (status === 200) this.know(json);
    else if (status === 404) this.known.set(id, { state: 'gone' });
    else {
      // It's asked for again when something else happens.
      this.known.delete(id);
      return;
    }
    this.refresh();
  }

  uses(picture) {
    return [...this.places.values()].some((place) => place.isThere && place.settings.picture === picture);
  }

  addressOf(id) {
    const { copies = [] } = this.known.get(id) ?? {};
    const copy = copies.findLast(({ kind, width }) => kind !== 'first_frame' && width <= USUAL) ?? copies[0];
    return copy ? new URL(copy.address, location.origin).href : null;
  }

  // Showing.

  /** The element for a picture in the text. */
  make(id) {
    const figure = $('template[data-picture-in-text]', this.editor).content.firstElementChild.cloneNode(true);
    figure.dataset.picture = id;
    figure.contentEditable = 'false';
    this.places.set(figure, new InText(this.surface, id));
    return figure;
  }

  show(figure, { settings }) {
    this.draw(figure, this.places.get(figure), settings);
  }

  /** Show all of them again, and go on with what is on its way. */
  refresh() {
    for (const [figure, place] of this.places) {
      if (!figure.isConnected && place.isInText) this.places.delete(figure);
      else if (place.isThere) this.draw(figure, place, place.settings);
    }
    this.next();
    this.count();
  }

  draw(figure, place, settings) {
    const upload = this.uploads.get(place.key);
    const picture = this.known.get(settings.picture);
    if (settings.picture && !picture) this.ask(settings.picture);
    const isGone = ['trash', 'gone'].includes(picture?.state);
    const state = upload ? (upload.problem ? 'failed' : 'uploading') : !settings.picture ? 'empty' : isGone ? 'gone' : 'placed';
    figure.dataset.state = state;
    figure.classList.toggle('is-wide', settings.width === 'wide');
    for (const button of $$('[data-wide]', figure)) button.ariaPressed = String(button.dataset.wide === (settings.width === 'wide' ? 'yes' : 'no'));
    for (const part of $$('[data-ways], .ways-close', figure)) part.hidden = state !== 'empty';
    const gone = $('[data-gone]', figure);
    gone.hidden = state !== 'gone';
    if (isGone) {
      $('[data-gone-text]', gone).textContent = picture.state === 'trash' ? this.editor.say('picture-gone', { name: picture.name ?? '' }) : this.editor.say('picture-is-deleted');
      $('[data-back]', gone).hidden = picture.state !== 'trash';
    }
    this.drawShot(figure, state, upload, picture);
    if (upload) this.drawUpload(figure, upload);
    $('[data-strip]', figure).hidden = !upload;

    const isMissing = this.isMissing(place);
    $('.over-missing', figure).hidden = !isMissing;
    const { description, decorative, caption } = settings;
    figure.ariaLabel = description && !decorative ? `${figure.dataset.name}: ${description}` : figure.dataset.name;
    const image = $('.picture-shot img', figure);
    if (image) image.alt = decorative ? '' : description;
    write($('[data-description]', figure), description);
    $('[data-decoration]', figure).checked = decorative;
    const isDescribed = ['placed', 'uploading'].includes(state);
    if (!isDescribed) $('.picture-describe', figure).hidden = true;
    const words = $('[data-caption-text]', figure);
    if (!words) return;
    write(words, caption);
    words.parentElement.hidden = !isDescribed || (!caption && document.activeElement !== words);
  }

  /** The picture itself: from the site, or the file as it's drawn here while it's on its way. */
  drawShot(figure, state, upload, picture) {
    const shot = $('.picture-shot', figure);
    const isShown = state === 'placed' || Boolean(upload);
    const wanted = !isShown ? null : upload ? upload.shot ?? upload : picture?.copies ? picture.copies[0]?.address : null;
    shot.hidden = !wanted;
    shot.parentElement.classList.toggle('is-drawing', !upload && Boolean(picture?.copies?.some(({ kind }) => kind === 'drawing')));
    if (figure.shot === wanted) return;
    figure.shot = wanted;
    // Every place has a canvas of its own to show.
    if (upload) shot.replaceChildren(...(upload.shot ? [upload.shot] : []));
    else shot.replaceChildren(...(wanted ? [this.image(picture, { mayMove: true })] : []));
    const button = $('[data-stop]', shot);
    if (button) begin(button);
  }

  drawUpload(figure, { problem, state, part = 0 }) {
    const strip = $('[data-strip]', figure);
    const [error, again, bar, percent] = ['.error', '[data-again]', '.bar', '[data-percent]'].map((name) => $(name, strip));
    error.hidden = !problem;
    if (problem) $('span', error).textContent = [problem.text, problem.advice].filter(Boolean).join('. ');
    again.hidden = !problem?.canTryAgain;
    bar.hidden = percent.hidden = Boolean(problem);
    // Nobody knows how long the site needs for the sizes.
    if (state === 'making') bar.removeAttribute('value');
    else bar.value = part * 100;
    percent.textContent = state === 'making' ? '' : `${Math.round(part * 100)} %`;
  }

  /** A picture of the site as an element. Without `mayMove`, one that moves stands still. */
  image({ copies, width, height }, { mayMove = false, width: usual = USUAL } = {}) {
    const [moving, still] = ['moving', 'first_frame'].map((wanted) => copies.find(({ kind }) => kind === wanted));
    if (moving && mayMove) {
      const both = $('template[data-moving-picture]', this.editor).content.cloneNode(true);
      const image = $('img', both);
      Object.assign(image, { width, height, src: moving.address });
      Object.assign(image.dataset, { moving: moving.address, still: (still ?? moving).address });
      $('source', both).srcset = (still ?? moving).address;
      return both;
    }
    const kind = moving ? 'first_frame' : copies.some((copy) => copy.kind === 'drawing') ? 'drawing' : 'still';
    const own = copies.filter((copy) => copy.kind === kind);
    const image = Object.assign(new Image(), { width, height, alt: '', decoding: 'async' });
    if (own.length > 1) {
      image.sizes = usual < USUAL ? '12rem' : '(min-width: 60rem) 54rem, 100vw';
      image.srcset = own.map((copy) => `${copy.address} ${copy.width}w`).join(', ');
    }
    image.src = (own.findLast((copy) => copy.width <= usual) ?? own[0] ?? copies[0]).address;
    return image;
  }

  // The descriptions.

  isMissing(place) {
    const { picture, description, decorative } = place.settings;
    return Boolean(picture) && !this.uploads.has(place.key) && !decorative && !description.trim() && !['trash', 'gone'].includes(this.known.get(picture)?.state);
  }

  /** Every place without a description, from the top. */
  missing() {
    return $$(PICTURE, this.editor).map((figure) => [figure, this.places.get(figure)]).filter(([, place]) => place?.isThere && this.isMissing(place));
  }

  /** What the side of the page says about them. */
  count() {
    const counter = $('[data-next-missing]', this.editor);
    const missing = this.missing().length;
    const { one, many, none } = counter.dataset;
    const text = !missing ? none : missing === 1 ? one : many.replace('#', missing);
    if (counter.textContent !== text) counter.textContent = text;
    counter.disabled = !missing;
    // Those in the trash have nothing to describe.
    const isShown = (place) => place.isThere && place.settings.picture && !['trash', 'gone'].includes(this.known.get(place.settings.picture)?.state);
    counter.closest('.field').hidden = ![...this.places.values()].some(isShown);
    this.editor.shared?.();
  }

  describe(figure) {
    const panel = $('.picture-describe', figure);
    panel.hidden = false;
    $('.picture-tools [data-describe]', figure).ariaExpanded = 'true';
    this.select(figure);
    $('[data-description]', panel).focus();
  }

  // Choosing one of them, and what is done with it.

  select(figure) {
    for (const other of $$(`${PICTURE}[data-selected]`, this.editor)) if (other !== figure) other.toggleAttribute('data-selected', false);
    if (!figure || 'selected' in figure.dataset) return;
    figure.toggleAttribute('data-selected', true);
    this.placeTools(figure);
  }

  /** The tools come when a picture is pressed, and the next press may be at the same place, as in a double one. That one is for the
   * picture too, so they're never drawn there: where they would be, they're right under it instead, or over it at the end of the window. */
  placeTools(figure) {
    const tools = $('.picture-tools', figure);
    if (!tools) return;
    tools.style.top = '';
    const { pressed } = this;
    const { left, right, top, bottom, height } = tools.getBoundingClientRect();
    if (!pressed || !height) return;
    const { x, y, room } = pressed;
    if (x < left - room || x > right + room || y < top - room || y > bottom + room) return;
    const [under, over] = [y + room + 8, y - room - 8 - height];
    tools.style.top = `${(under + height < innerHeight ? under : over) - tools.offsetParent.getBoundingClientRect().top}px`;
  }

  listen() {
    const { editor } = this;
    const at = (target) => {
      const figure = target.closest?.(PICTURE);
      return [figure, this.places.get(figure)];
    };
    document.addEventListener('focusin', ({ target }) => {
      if (target.closest('dialog')) return;
      const [figure, place] = at(target);
      this.select(figure);
      if (place?.isInText && this.surface.selection?.focus.id !== place.id) this.surface.selection = { anchor: { id: place.id, offset: 0 }, focus: { id: place.id, offset: 0 } };
      if (place?.isInText) this.surface.looked();
    });
    document.addEventListener('pointerdown', ({ target }) => target.closest(`${PICTURE}, dialog, c-toasts`) || this.select(null));
    // A finger or a pen comes down less exactly than a mouse. After a key, nobody has pressed anywhere.
    document.addEventListener('pointerdown', ({ clientX: x, clientY: y, pointerType, isPrimary }) => {
      if (isPrimary) this.pressed = { x, y, room: pointerType === 'mouse' ? 6 : 24 };
    }, { capture: true });
    document.addEventListener('keydown', () => { this.pressed = null; }, { capture: true });
    editor.addEventListener('focusout', ({ target }) => {
      if (!target.matches('[data-caption-text]')) return;
      const [, place] = at(target);
      if (place?.isThere) target.parentElement.hidden = !place.settings.caption;
    });
    editor.addEventListener('input', ({ target }) => {
      const [, place] = at(target);
      if (!place) return;
      if (target.matches('[data-description]')) place.say({ description: target.value, ...(target.value.trim() && { decorative: false }) }, 'description');
      if (target.matches('[data-caption-text]')) place.say({ caption: target.value }, 'caption');
    });
    editor.addEventListener('change', ({ target }) => {
      const [, place] = at(target);
      if (!place) return;
      if (target.matches('[data-decoration]')) place.say({ decorative: target.checked });
      if (target.matches('[data-files]') && target.files.length) {
        const [file] = target.files;
        target.value = '';
        this.upload(place, file);
      }
    });
    editor.addEventListener('click', ({ target }) => {
      const button = target.closest('button');
      const [figure, place] = at(target);
      if (button && place) this.press(button.dataset, figure, place);
    });
    editor.addEventListener('keydown', (event) => {
      const [figure, place] = at(event.target);
      if (place) this.key(event, figure, place);
    });
    $('[data-next-missing]', editor).addEventListener('click', () => {
      const [[figure]] = this.missing();
      figure.scrollIntoView({ block: 'center' });
      this.describe(figure);
    });
    this.dragging = new Dragging(this);
  }

  press(does, figure, place) {
    if ('library' in does) {
      this.picking = place;
      this.picker.open();
    }
    if ('remove' in does) this.remove(place);
    if ('stopUpload' in does) this.stop(place);
    if ('again' in does) this.again(place);
    if ('back' in does) this.restore(place.settings.picture);
    if (does.wide) place.say({ width: does.wide === 'yes' ? 'wide' : 'text' });
    if ('describe' in does) {
      const panel = $('.picture-describe', figure);
      if (panel.hidden) this.describe(figure);
      else {
        panel.hidden = true;
        $('.picture-tools [data-describe]', figure).ariaExpanded = 'false';
      }
    }
    if ('caption' in does) {
      const text = $('[data-caption-text]', figure);
      text.parentElement.hidden = false;
      text.focus();
    }
  }

  key(event, figure, place) {
    const { target, key, isComposing } = event;
    if (isComposing) return;
    const isMod = event.metaKey || event.ctrlKey;
    const does = (action) => {
      event.preventDefault();
      event.stopPropagation();
      action();
    };
    const isWriting = target.matches('textarea');
    // One line of history for all of the text, also for what is written about its pictures.
    if (place.isInText && isMod && ['z', 'y'].includes(key.toLowerCase())) this.surface.pressed(event);
    else if (key === 'Escape' && target !== figure) does(() => figure.focus());
    else if (isWriting) {
      // A caption is one line. The text goes on below it.
      if (key === 'Enter' && target.matches('[data-caption-text]')) does(() => this.surface.leave(place.id, 1));
    } else if (target.matches('[data-grip]') && /^Arrow(Up|Down)$/.test(key)) does(() => this.moveBy(place, key === 'ArrowDown'));
    else if (target.closest('.picture-tools') && /^Arrow(Left|Right)$/.test(key)) {
      does(() => {
        const tools = $$('.picture-tools button', figure);
        tools.at((tools.indexOf(target) + (key === 'ArrowRight' ? 1 : -1)) % tools.length).focus();
      });
    } else if (target !== figure) {
      // The buttons have keys of their own.
    } else if ((key === 'Delete' || key === 'Backspace') && (place.isInText || place.settings.picture || this.uploads.has(place.key))) does(() => this.remove(place));
    else if (key === 'Enter') does(() => $$('.picture-tools button, .ways-in :is(button, input), .strip button', figure).find((button) => button.checkVisibility())?.focus());
    else if (place.isInText && /^Arrow/.test(key) && !isMod && !event.altKey && !event.shiftKey) does(() => this.surface.leave(place.id, /Down|Right/.test(key) ? 1 : -1));
    else if (place.isInText) this.surface.pressed(event);
  }

  moveBy(place, down) {
    this.surface.selection = { anchor: { id: place.id, offset: 0 }, focus: { id: place.id, offset: 0 } };
    this.editor.tools.move(down);
  }

  /** Where it was let go: before a line, or last. */
  moveTo(place, before) {
    const { page } = this.surface;
    this.surface.act(placePictures, [place.line], before);
    this.surface.go();
    if (page !== this.surface.page) this.editor.announce('picture-moved');
  }

  remove(place) {
    this.uploads.get(place.key)?.stop?.abort();
    this.uploads.delete(place.key);
    this.said(place.remove(), 'picture-removed');
    this.refresh();
    this.figureOf(place)?.focus({ preventScroll: true });
  }

  /** A short message about what was done, with the way back. */
  said(back, name) {
    if (back) toast(this.editor.say(name), () => this.takeBack(back));
  }

  takeBack(back) {
    back();
    this.refresh();
  }

  async restore(id) {
    const { ok } = await api('POST', `/media/${id}/restore`);
    if (!ok) toast(words('failed'));
    // It can be back already, or gone for good meanwhile.
    this.editor.saver.pull();
  }

  // New ones.

  /** An empty place below the cursor, to choose a picture in. */
  add() {
    const picture = newPicture();
    this.surface.act(addPictures, [picture]);
    this.surface.go();
    this.surface.blockOf(picture.id).scrollIntoView({ block: 'nearest' });
    return this.placeOf(picture.id);
  }

  placeOf(id) {
    return this.places.get(this.surface.blockOf(id));
  }

  /** Files that were pasted: in the empty place that is chosen, or below the cursor. */
  paste(files) {
    const line = this.surface.chosenPicture();
    const [first, ...rest] = files;
    if (line && isUnfinished(line) && !this.uploads.has(`block ${line.id}`)) {
      this.upload(this.placeOf(line.id), first);
      this.take(rest, (pictures) => this.surface.act(addPictures, pictures));
    } else this.take(files, (pictures) => this.surface.act(addPictures, pictures));
  }

  /** Files that were let go before a line, or in an empty place. */
  drop(files, { place, before }) {
    if (this.picker.dialog.open) {
      this.picker.dialog.close();
      this.upload(this.picking, files[0]);
      return;
    }
    if (!place) {
      this.take(files, (pictures) => this.surface.act(placePictures, pictures, before));
      return;
    }
    const [first, ...rest] = files;
    this.upload(place, first);
    if (place.isInText) this.surface.selection = { anchor: { id: place.id, offset: 0 }, focus: { id: place.id, offset: 0 } };
    this.take(rest, (pictures) => this.surface.act(addPictures, pictures));
  }

  /** Make places for several files, all at once, so that they are one step. */
  take(files, put) {
    if (!files.length || !this.may()) return;
    const pictures = files.map(() => newPicture());
    put(pictures);
    pictures.forEach(({ id }, index) => this.upload(this.placeOf(id), files[index]));
    this.surface.go();
  }

  may() {
    if (!this.mayUpload) toast(this.editor.say('may-not-upload'));
    return this.mayUpload;
  }

  leftOut(count) {
    this.editor.querySelector('[data-notice="left-out"]')?.remove();
    if (count) this.editor.notice({ kind: 'left-out', text: count === 1 ? this.editor.say('pictures-left-out-one') : this.editor.say('pictures-left-out', { count }) });
  }

  /** One from the library. Its description comes along, and can be another here. */
  pick(place, picture) {
    if (!place.isThere) return;
    this.know(picture);
    this.uploads.get(place.key)?.stop?.abort();
    this.uploads.delete(place.key);
    this.said(place.put({ picture: picture.id, description: picture.description, decorative: picture.decorative }), 'picture-replaced');
    this.refresh();
    this.figureOf(place)?.focus({ preventScroll: true });
  }

  figureOf(place) {
    return [...this.places].find(([figure, one]) => one.key === place.key && figure.isConnected)?.[0];
  }

  // Files on their way.

  upload(place, file) {
    if (!this.may()) return;
    this.uploads.get(place.key)?.stop?.abort();
    const upload = { file, place, state: 'waiting' };
    this.uploads.set(place.key, upload);
    const wrong = wrongWith(file, this.files);
    if (wrong) upload.problem = { text: wrong };
    else {
      drawn(file, USUAL).then((shot) => {
        upload.shot = shot;
        this.refresh();
      });
    }
    this.refresh();
    if (wrong) this.editor.announceText(wrong);
    this.figureOf(place)?.focus({ preventScroll: true });
  }

  /** Those that aren't on the site yet, and whose place is still on the page. */
  onTheirWay() {
    return [...this.uploads.values()].filter(({ place, problem }) => place.isThere && !problem);
  }

  /** Send the next ones, a few at a time. What waits for a place that is gone stops, and goes on if the place comes back. */
  next() {
    for (const upload of this.uploads.values()) {
      if (upload.place.isThere || !upload.stop) continue;
      upload.stop.abort();
      Object.assign(upload, { stop: null, state: 'waiting' });
    }
    const all = this.onTheirWay();
    const free = AT_ONCE - all.filter(({ stop }) => stop).length;
    for (const upload of all.filter(({ stop, isLater }) => !stop && !isLater).slice(0, Math.max(0, free))) this.start(upload);
    if (!all.length) this.over?.();
  }

  async start(upload) {
    const { file, place } = upload;
    const stop = new AbortController();
    upload.stop = stop;
    const show = () => {
      const figure = this.figureOf(place);
      if (figure && place.isThere) this.drawUpload(figure, upload);
    };
    let said;
    try {
      said = await this.send(file, (state, part) => {
        if (stop.signal.aborted) return;
        Object.assign(upload, { state, part });
        show();
      }, stop.signal);
    } catch (error) {
      if (!(error instanceof Lost)) throw error;
      said = { error: { code: 'lost', message: this.editor.say('upload-broke') } };
    }
    if (stop.signal.aborted) return;
    upload.stop = null;
    this.answered(upload, said);
    this.refresh();
  }

  answered(upload, { picture, error, made }) {
    const { place } = upload;
    if (error?.code === 'no_place') {
      // Others are uploading too. The site says when to come back.
      Object.assign(upload, { state: 'waiting', part: 0, isLater: true });
      setTimeout(() => {
        upload.isLater = false;
        this.next();
      }, error.wait * 1000);
      return;
    }
    if (error) {
      upload.problem = problemOf(error, this.files);
      this.editor.announceText(upload.problem.text);
      return;
    }
    this.know(picture);
    this.uploads.delete(place.key);
    // What was said about the old one stays, because it's often the same thing, only better.
    const { picture: before, description, decorative } = place.settings;
    const said = before ? { description, decorative } : { description: picture.description, decorative: picture.decorative };
    const back = place.put({ picture: picture.id, ...said });
    // The way back stays, and the rest is said beside it.
    if (made) toast(madeText(made), back && (() => this.takeBack(back)));
    else this.said(back, 'picture-replaced');
    this.editor.announce('picture-uploaded');
  }

  /** The same file once more, without choosing it again. */
  again(place) {
    Object.assign(this.uploads.get(place.key), { problem: null, state: 'waiting', part: 0 });
    this.figureOf(place)?.focus({ preventScroll: true });
    this.refresh();
  }

  /** What was there before is there again: another picture, or an empty place in a field. */
  stop(place) {
    this.uploads.get(place.key)?.stop?.abort();
    this.uploads.delete(place.key);
    if (place.isInText && isUnfinished(place.line)) place.remove();
    this.refresh();
    const figure = this.figureOf(place);
    if (figure) figure.focus({ preventScroll: true });
  }

  /** Wait until all files are on the site. Whether they are: one that failed needs an answer first. */
  async finish() {
    if (this.onTheirWay().length) {
      await new Promise((over) => {
        this.over = over;
      });
      this.over = null;
    }
    const failed = [...this.uploads.values()].find(({ place }) => place.isThere);
    if (!failed) return true;
    const figure = this.figureOf(failed.place);
    figure.scrollIntoView({ block: 'center' });
    figure.focus({ preventScroll: true });
    return false;
  }

  /** The site didn't take the page. If that is because of a picture that isn't there any more, it's taken away. */
  async isWithoutLost(read) {
    const inPage = ({ lines }) => new Set(lines.map(({ settings }) => settings?.picture).filter(Boolean));
    // One that was there before it was deleted can stay.
    const own = [...inPage(this.surface.page)].filter((id) => !inPage(this.editor.saver.base.page).has(id));
    const lost = new Set();
    for (const id of own) {
      const { status } = await read(`/api/v1/media/${id}`);
      if (status === 404) lost.add(id);
    }
    const isLost = ({ settings }) => lost.has(settings?.picture);
    if (!lost.size) return false;
    this.surface.act((page, selection) => page.lines.filter(isLost).reduce((now, { id }) => removeLine(now.page, id), { page, selection }));
    this.editor.querySelector('[data-notice="lost"]')?.remove();
    this.editor.notice({ kind: 'lost', text: this.editor.say('pictures-lost') });
    return true;
  }
}

/** Put words in a field, unless someone is writing them there now and only space differs. */
function write(field, text) {
  if (field.value === text || (document.activeElement === field && field.value.trim() === text.trim())) return;
  field.value = text;
}


