// Files on their way to the library, and the list that says how each is doing.
//
// `send` does the work, so that the page of the design can use the same list without a server. A few are sent at a time.
// The others wait here, and the server has a line of its own for making the sizes.
import { $, $$, counted, drawn, madeText, toast } from './common.js';

export const AT_ONCE = 3;
const ON_ITS_WAY = '[data-state="sending"], [data-state="making"], [data-state="waiting"]';
const HEIC = /hei[cf]$/i;
const PICTURE = /\.(jpe?g|png|webp|gif|svg|hei[cf]|avif|tiff?|bmp)$/i;

/** The connection broke before there was an answer. */
export class Lost extends Error {}

/** What can be known about a file without sending it. The server has the last word on everything else. */
export function wrongWith({ name, type }, words) {
  if (HEIC.test(type || name)) return words.heic;
  return type.startsWith('image/') || PICTURE.test(name) ? null : words.other;
}

/** What to say about an `error` from the server, and whether the same file can work the next time. */
export function problemOf({ code, message, advice, picture }, words) {
  // The server was busy, or the picture is hard to read. Nobody sends that again and again by itself, but a person can.
  if (code === 'picture') return { text: message, advice, line: picture?.found?.[0], canTryAgain: ['too_slow', 'no_memory'].includes(picture?.kind) };
  return { text: ['broken', 'lost', 'too_much', 'no_room', 'disk_full', 'paused'].includes(code) ? message : words.failed, canTryAgain: true };
}

export class Uploads {
  /**
   * `send(file, tell, signal)` gives what the server said: `{ picture, already, made }` or `{ error }`. It throws `Lost`
   * when the connection breaks. `tell(state, part)` hears how far it is.
   *
   * `arrived(picture)` is called for each new picture, before it leaves the list.
   */
  constructor({ send, arrived, atOnce = AT_ONCE }) {
    Object.assign(this, { send, arrived, atOnce });
    this.card = $('[data-uploads]');
    this.rows = $('ul', this.card);
    this.words = this.card.dataset;
    this.lang = document.documentElement.lang;
    /** What belongs to each row: its file, and what stops it. */
    this.files = new Map($$('.upload', this.rows).map((row) => [row, { file: { name: $('b', row).textContent } }]));
    this.rows.addEventListener('click', ({ target }) => {
      const row = target.closest('.upload');
      if (target.closest('button[data-cancel]')) this.remove(row);
      if (target.closest('button[data-again]')) this.again(row);
    });
    $('[data-cancel-all]', this.card).addEventListener('click', () => {
      for (const row of $$(`.upload:is(${ON_ITS_WAY})`, this.rows)) this.forget(row);
      this.count();
    });
    // The browser asks before the page goes, and with it everything that isn't there yet.
    addEventListener('beforeunload', (event) => this.left && event.preventDefault());
  }

  get left() {
    return [...this.files.keys()].filter((row) => row.matches(ON_ITS_WAY)).length;
  }

  take(files) {
    for (const file of files) {
      const row = $('[data-upload-row]').content.firstElementChild.cloneNode(true);
      $('b', row).textContent = file.name;
      $('.bar', row).ariaLabel = $('.bar', row).ariaLabel.replace('NAME', () => file.name);
      this.rows.append(row);
      this.files.set(row, { file });
      const wrong = wrongWith(file, this.words);
      if (wrong) {
        this.show(row, 'blocked', { error: wrong });
        continue;
      }
      this.show(row, 'waiting');
      drawn(file, 160).then((shot) => shot && row.isConnected && $('.upload-view', row).replaceChildren(shot));
    }
    this.next();
  }

  next() {
    this.count();
    const free = this.atOnce - [...this.files.values()].filter(({ stop }) => stop).length;
    const waiting = [...this.files].filter(([row, { stop, isLater }]) => !stop && !isLater && row.dataset.state === 'waiting');
    for (const [row, item] of waiting.slice(0, Math.max(0, free))) this.start(row, item);
  }

  async start(row, item) {
    item.stop = new AbortController();
    const { signal } = item.stop;
    this.show(row, 'sending', { part: 0 });
    let said;
    try {
      said = await this.send(item.file, (state, part) => signal.aborted || this.show(row, state, { part }), signal);
    } catch (error) {
      if (!(error instanceof Lost)) throw error;
      said = { error: { code: 'lost', message: this.words.broke } };
    }
    if (signal.aborted) return;
    await this.answered(row, item, said);
    item.stop = null;
    this.next();
  }

  async answered(row, item, { picture, already, left_out: leftOut = [], error, made }) {
    if (error?.code === 'no_place') {
      // Others are uploading too. The server says when to come back.
      this.show(row, 'waiting');
      item.isLater = true;
      setTimeout(() => {
        item.isLater = false;
        this.next();
      }, error.wait * 1000);
    } else if (error) {
      const { text, advice, line, canTryAgain } = problemOf(error, this.words);
      this.show(row, canTryAgain ? 'failed' : 'blocked', { error: text, line, more: advice });
    } else if (already) {
      this.show(row, 'same', { more: this.words.same.replace('NAME', () => picture.name), link: picture.id });
    } else {
      await this.arrived(picture, row);
      const changed = made ? madeText(made) : leftOut.length ? this.words.leftOut : null;
      if (changed) {
        this.show(row, 'changed', { more: changed, link: picture.id });
        toast(changed);
      }
      else this.drop(row);
    }
  }

  /** Everything that a row says about its state. */
  show(row, state, { part, error, line, more, link } = {}) {
    const { file } = this.files.get(row);
    row.dataset.state = state;
    const bar = $('.bar', row);
    bar.hidden = state !== 'sending' && state !== 'making';
    if (state === 'sending') bar.value = part * 100;
    else bar.removeAttribute('value');
    const says = $('[data-says]', row);
    const text = state === 'sending' ? this.howFar(file, part) : more ?? this.words[state];
    says.hidden = !text;
    says.textContent = text ?? '';
    $('.error', row).hidden = !error;
    $('.error span', row).textContent = error ?? '';
    const found = $('.found', row);
    found.hidden = !line?.text;
    [$('b', found).textContent, $('span', found).textContent] = [line?.line ?? '', line?.text ?? ''];
    $('[data-again]', row).hidden = state !== 'failed';
    const show = $('[data-show-picture]', row);
    show.hidden = !link;
    if (link) show.href = show.dataset.showPicture + link;
    const cancel = $('[data-cancel]', row);
    cancel.ariaLabel = (row.matches(ON_ITS_WAY) ? this.words.cancel : this.words.removes).replace('NAME', () => file.name);
  }

  howFar({ size }, part) {
    const all = (size ?? 0) / 1048576;
    const digits = { maximumFractionDigits: all < 10 ? 1 : 0 };
    const text = (number) => number.toLocaleString(this.lang, digits);
    return all < 0.1 ? this.words.sending : this.words.of.replace('DONE', () => text(all * part)).replace('ALL', () => text(all));
  }

  /** The same file once more, without choosing it again. */
  again(row) {
    this.show(row, 'waiting');
    $('[data-cancel]', row).focus();
    this.next();
  }

  remove(row) {
    // The keyboard goes on with the next one.
    const after = row.nextElementSibling ?? row.previousElementSibling;
    this.forget(row);
    if (after) $('[data-cancel]', after).focus();
    this.next();
  }

  forget(row) {
    this.files.get(row).stop?.abort();
    this.drop(row);
  }

  drop(row) {
    this.files.delete(row);
    row.remove();
  }

  count() {
    const { left } = this;
    const title = $('h2', this.card);
    const text = left ? counted(this.words.one, this.words.many, left) : this.words.over;
    if (title.textContent !== text) title.textContent = text;
    $('[data-cancel-all]', this.card).hidden = !left;
    this.card.hidden = !this.rows.children.length;
  }
}
