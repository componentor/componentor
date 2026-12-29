// What somebody has written that isn't on the site yet, kept in their browser. This is the one place that touches it.
//
// Every window has an entry of its own, and owns it as long as it's open. What a closed window left behind belongs to the one
// that takes it over. An entry says which format it has, and its pages are as the site stores them, so that both editors, and
// later versions of them, can read what another one wrote.
//
// Nothing here ever throws: a browser can be full, forbid it, or have something that nobody can read any more. That is an
// answer like any other, and whoever asks goes on. What can't be read is never thrown away here either.
import { toStoredPage } from './page.js';

const FORMAT = 2;

const isObject = (value) => Boolean(value) && typeof value === 'object' && !Array.isArray(value);

/** A page as the site stores it. Until 0.4 the lines of the text editor were kept, and nothing said which format that was. */
function storedPage(page) {
  if (Array.isArray(page?.root)) return page;
  if (!Array.isArray(page?.lines)) throw new TypeError('This isn’t a page.');
  // Parts that weren't written here had no words of their own then.
  return toStoredPage({ ordered: {}, ...page, lines: page.lines.map((line) => (line.type === 'raw' ? { settings: {}, ...line } : line)) });
}

function entryIn(entry, model) {
  if (!isObject(entry) || typeof entry.title !== 'string' || !isObject(entry.fields)) throw new TypeError('This isn’t an entry.');
  return { ...entry, page: model.from(storedPage(entry.page)) };
}

/** The words in something that can't be read, as well as they can be found. */
function wordsIn(text) {
  const found = [...text.matchAll(/"(?:text|title|caption|description|label|words)":("(?:[^"\\]|\\.)*")/g)].flatMap(([, word]) => {
    try {
      return [JSON.parse(word).trim()];
    } catch {
      return [];
    }
  });
  return [...new Set(found.filter(Boolean))];
}

export class Kept {
  /** What this `window` keeps of an `entry` for the person `me`. `model` knows the pages. */
  constructor({ me, entry, window, model }) {
    this.model = model;
    const start = `componentor kept ${me} ${entry} `;
    // Versions before 0.4 have the other name. They can't read this format, and their editor doesn't open when it meets it. So
    // after going back to one, this waits until a newer one is there again.
    this.starts = [start, `componentor unsaved ${me} ${entry} `];
    this.own = start + window;
    // As long as this page is open, what it keeps is its own.
    navigator.locks?.request(this.own, () => new Promise(() => {}));
  }

  /** Do something with the storage of this browser. Gives `otherwise` when that can't be. */
  #try(does, otherwise) {
    try {
      return does(localStorage);
    } catch {
      return otherwise;
    }
  }

  isOfEntry(key) {
    return this.starts.some((start) => key.startsWith(start));
  }

  /** What other windows have kept. */
  others() {
    return this.#try((storage) => Object.keys(storage).filter((key) => this.isOfEntry(key) && key !== this.own), []);
  }

  has(key) {
    return this.#try((storage) => storage.getItem(key) !== null, false);
  }

  clear(key = this.own) {
    this.#try((storage) => storage.removeItem(key));
  }

  /** Keep `{ base, mine, sent, stood, aside, unread }`. Whether that worked. */
  write({ base, mine, sent, unread, ...more }, key = this.own) {
    const { model } = this;
    const entry = (one) => one && { ...one, page: model.stored(one.page) };
    const text = this.#try(() => JSON.stringify({
      format: FORMAT,
      ...more,
      base: entry(base),
      mine: entry(mine),
      sent: sent && { ...sent, goal: entry(sent.goal) },
      unread: unread && { ...unread, pages: unread.pages.map((page) => model.stored(page)) },
    }), null);
    return text !== null && this.#try((storage) => {
      storage.setItem(key, text);
      return true;
    }, false);
  }

  /** What is kept under `key`: null when there's nothing, `{ kept }`, or `{ words }` when it can't be read, as well as they can be
   * found. */
  read(key) {
    const text = this.#try((storage) => storage.getItem(key), null);
    if (text === null) return null;
    try {
      const { format, base, mine, sent, unread, aside, unanswered, version, seen, stood, ...more } = JSON.parse(text);
      // A later version of the program knows more than this one.
      if (format > FORMAT) throw new TypeError('This is newer.');
      const { model } = this;
      if (!mine && !aside?.length) throw new TypeError('There’s nothing in it.');
      return {
        kept: {
          ...more,
          ...(mine && {
            mine: entryIn(mine, model),
            base: entryIn(base, model),
            sent: sent && { ...sent, goal: entryIn(sent.goal, model) },
            // Saves had no number then. This is what the last one may have made.
            unsure: unanswered && entryIn(unanswered, model),
            stood: stood ?? { version },
            // What the person had really seen then, when that wasn't what the rest was written on.
            seen: seen && entryIn(seen, model),
          }),
          aside: aside ?? [],
          unread: unread && { ...unread, pages: unread.pages.map((page) => model.from(storedPage(page))) },
        },
      };
    } catch {
      return { words: this.words(key) };
    }
  }

  /** The words that are kept under `key`, or all that is there when no words are found. */
  words(key) {
    const text = this.#try((storage) => storage.getItem(key), null) ?? '';
    const words = wordsIn(text);
    return words.length ? words : [text];
  }

  /** Do something with what another window kept, as soon as nobody else does. Whether that window is gone, and it was done. */
  async take(key, does) {
    if (!navigator.locks) {
      await does();
      return true;
    }
    return navigator.locks.request(key, { ifAvailable: true }, async (lock) => {
      if (lock) await does();
      return Boolean(lock);
    });
  }

  /** `heard` gets the key of what another window keeps, when that window is gone. */
  follow(heard) {
    this.heard = heard;
    this.waits = new Set();
    // A window can keep something for the first time, or for the last, while this one is open.
    addEventListener('storage', ({ key, newValue }) => newValue && key && this.isOfEntry(key) && this.waitFor(key));
  }

  waitFor(key) {
    if (!navigator.locks || this.waits.has(key)) return;
    this.waits.add(key);
    navigator.locks.request(key, () => {}).then(() => {
      this.waits.delete(key);
      if (this.has(key)) this.heard(key);
    });
  }
}
