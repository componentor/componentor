// Saves what is written, all the time. It compares what is on the screen with what the site has, and sends the
// difference as edits. The next save begins when the one before is answered, so they never overtake each other, and
// a slow connection only makes each of them bigger.
//
// Nothing that is written stays behind without a next try on its way. An answer that is lost once is asked for at once.
// When that is lost too, the live connection makes sure that the site can be reached, and says so (`lost` and `reached`
// on the document). It knows best, because it has to find the way back anyway.
//
// A request can also be lost without anybody saying so: the line it went out on is gone, and the browser goes on waiting for
// an answer. Everything else waits for that one. So when the line is back, whatever was on its way is given up and sent again.
//
// Nothing about what the site did is ever guessed. Each save has the id of this window and a number, and the site does it
// once: when an answer is lost, the same save is sent again and gets the same answer. It also says what it stands on, which
// `stood.js` knows, so the site can tell for certain what somebody writes over without having seen it.
//
// What isn't on the site yet is kept in the browser from the moment it's written: see `kept.js`. Where several windows have made
// something of the same entry, `joined.js` puts it together, and says what has no place.
//
// An entry is `{ title, slug, parent, fields, page }` here. What its page is, only the `model` knows: lines of text where
// somebody writes, and elements where somebody builds.
import { merge, plan, worthSaving } from './changes.js';
import { hereFirst, isKeptIn, joined, mergeEntries, same, withPart } from './joined.js';
import { Kept } from './kept.js';
import { finished, fromStoredPage, isTooLong, samePage, toStoredPage } from './page.js';
import { editsOf } from './rows.js';
import { changedParts, partOf, Stood, takingPart } from './stood.js';

/** How many bytes browsers finish sending when a page is closed: 64 KiB, for all its requests together. Some is left for others. */
const KEEPALIVE = 60_000;
/** The most edits in one request. */
const AT_ONCE = 500;

/** A page of lines, as the text editor has it. */
export const LINES = { from: fromStoredPage, same: samePage, merge, plan, worthSaving, isTooLong, finished, stored: toStoredPage };

export const entryFrom = ({ title, slug, parent, fields, content }, model = LINES) => ({ title, slug, parent, fields, page: model.from(content) });

/** The edits that make a part of `base`, which isn't its title or its page, what it is in `goal`. */
const editsFor = (base, { name, value, one }, goal) => (name === 'slug' ? [{ do: 'set_slug', slug: value }]
  : name === 'parent' ? [{ do: 'set_parent', parent: value }]
    : editsOf(base.fields, one, goal.fields));

/** Whether the site knows a save and has not done it. Another version of the program, which can answer while a site is updated or goes
 * back, refuses what it doesn't know in the same way, but doesn't say that it was a save. Then it's sent again later. */
const isNo = (status, body) => (status === 409 || status === 422) && Boolean(body?.error?.is_save) && !['busy', 'other_person'].includes(body.error.code);

export class Saver {
  /**
   * `now` gives the entry as it is on the screen. `arrived` shows a new one, and gives a promise when that takes a while: what
   * is written until then is written without having seen it. `isBusy` says when the person is in the
   * middle of something. `told` hears the state: `saved`, `saving`, or what is wrong. `overwrote` gets something that was
   * written over, the page that it was on, and what to call when that is read, and gives a function that takes the message away.
   * `parted` gets elements that have no place any more, or another one than the person gave them, as `joined` has them in `apart`.
   * `refused` gets a part that the site doesn't take, or null when it's fine again. `isWithoutLost` takes away
   * pictures that are deleted, and says whether there were any. `aside` is what the page has besides the entry and can't be saved,
   * such as something half written: whether it `isEmpty`, the elements with words that it `holds`, what to `keep` of it in the
   * browser, and what to `bring` back: it gives what has no place here. `stranded` gets words that are kept in this browser and can't
   * be brought back, and what to call when somebody lets them go.
   */
  constructor({ entry, me, model = LINES, now, arrived, isBusy, told, overwrote, parted = () => {}, refused, isWithoutLost, stranded, aside = { isEmpty: true, holds: () => [], keep: () => [], bring: (all) => all } }) {
    Object.assign(this, { id: entry.id, me, model, now, arrived, isBusy, told, overwrote, parted, refused, isWithoutLost, stranded, aside });
    this.take(entry);
    /** What whoever writes here has seen. */
    this.stood = new Stood(model, this.base, entry.version);
    /** The versions that this page made. */
    this.made = new Set();
    /** What the site stored in another form than it was sent in, and is still on the screen as it was written. */
    this.settled = {};
    this.wrong = {};
    /** The site has asked for a pause until this moment. */
    this.pausedUntil = 0;
    /** How often something has said that the site can be reached. */
    this.signs = 0;
    /** How often the live connection has reached the site since anything was saved, without that helping. */
    this.reached = 0;
    this.state = 'saved';
    /** Whether somebody else is signed in in this browser by now. */
    this.isOther = false;
    /** How often somebody has said that there's something to save or to read. */
    this.calls = 0;
    /** This window, for the site, and how often it has saved. */
    this.window = crypto.randomUUID();
    this.number = 0;
    /** A save that was sent and has no answer yet: `{ request, part, goal }`. Until it has one, nothing else is sent. */
    this.sent = null;
    /** Why the site didn't take what an AI tool in this browser made last, if it didn't. */
    this.toolRefused = null;
    /** What windows that are closed now have left in this browser. */
    this.left = [];
    /** What was written over, and hasn't been read yet. */
    this.unread = new Set();
    this.kept = new Kept({ me, entry: entry.id, window: this.window, model });
    /** Whether the browser could keep what isn't saved, the last time. */
    this.isKept = true;
    /** What this window has taken over, and the browser had no room to keep once more under its own name. */
    this.adopted = new Set();
    /** What is kept and can't be brought back, and has been said. */
    this.strands = new Set();
    /** How many bytes are on their way that the browser goes on sending when this page is closed. */
    this.underway = 0;
    /** What the saving waits for right now, to give it up. There's never more than one. */
    this.asking = null;
    this.kept.follow((key) => {
      if (this.left.includes(key)) return;
      this.left.push(key);
      this.changed();
    });
    addEventListener('online', () => {
      this.signs += 1;
      this.asking?.abort();
      this.changed();
    });
    document.addEventListener('reached', ({ detail }) => {
      this.signs += 1;
      if (detail?.isBack) this.asking?.abort();
      if (!this.isStuck()) return;
      this.reached += 1;
      this.changed();
    });
    document.addEventListener('signed-in', ({ detail }) => {
      if (this.isOther === !detail.isMe) return;
      this.isOther = !detail.isMe;
      this.signs += 1;
      if (this.isOther) this.stop('other-person');
    });
    document.addEventListener('visibilitychange', () => {
      if (document.hidden) {
        if (!this.isSaved()) this.keep();
      } else if (this.isStuck()) this.changed();
    });
    addEventListener('beforeunload', (event) => this.isSaved() || event.preventDefault());
    addEventListener('pagehide', () => this.isSaved() || this.keep());
  }

  /** The version that whoever writes here has seen. */
  get version() {
    return this.stood.version;
  }

  /** The site has this `entry` now. What differs from `from` was made by others. */
  take(entry, from = this.base) {
    const base = entryFrom(entry, this.model);
    /** The entry as it would be without anything that this window has made. */
    this.others = this.others ? mergeEntries(from, base, this.others, this.model) : base;
    Object.assign(this, { base, entry });
  }

  /** Someone else has changed the entry. Get it as soon as nothing else is on its way. */
  pull() {
    this.isBehind = true;
    this.signs += 1;
    return this.changed();
  }

  isStuck() {
    return !['saved', 'saving'].includes(this.state);
  }

  tell(state, more) {
    this.state = state;
    this.told(state, more);
  }

  /** What is on the screen, in the form that the site stores it in. */
  written() {
    const now = this.now();
    return Object.entries(this.settled).reduce((entry, [name, { sent, stored }]) => (
      same(partOf(now, name), sent) && same(partOf(this.base, name), stored) ? withPart(entry, name, partOf(this.base, name)) : entry), now);
  }

  /** The next thing to send: the edits, and the entry after them. The page and the title go first. Everything else
   * goes one by one, so that what can't be saved doesn't stop the rest. */
  next() {
    const now = this.written();
    const goal = { ...this.base };
    const edits = [];
    const differs = (name) => {
      const value = partOf(now, name);
      return !same(value, partOf(this.base, name)) && !(name in this.wrong && same(this.wrong[name], value));
    };
    if (differs('title')) {
      edits.push({ do: 'set_title', title: now.title });
      goal.title = now.title;
    }
    const { model } = this;
    const page = model.worthSaving(now.page, this.base.page);
    this.isTooLong = !model.same(page, this.base.page) && model.isTooLong(page);
    if (!this.isTooLong) {
      const planned = model.plan(this.base.page, page, AT_ONCE - edits.length);
      edits.push(...planned.edits);
      goal.page = planned.page;
    }
    if (edits.length) return { part: 'page', edits, goal };
    for (const change of changedParts(this.base, now)) {
      const part = change.name;
      if (part === 'title' || (part in this.wrong && same(this.wrong[part], change.value))) continue;
      return { part, edits: editsFor(this.base, change, now), goal: takingPart(this.base, change, now) };
    }
    return null;
  }

  /** Whether the site has the entry as it is here. */
  isStored() {
    return this.state === 'saved' && !this.sent && !this.left.length && !this.next() && !this.isTooLong;
  }

  /** Whether nothing is lost when this page is closed now. */
  isSaved() {
    return this.isStored() && this.aside.isEmpty;
  }

  /** Something is new on the screen, or it's time to try again. */
  changed() {
    // It waits for what others did, and isn't saved yet.
    if (this.running && this.state === 'saved' && this.next()) this.tell('saving');
    this.calls += 1;
    this.running ??= this.run();
    // Whatever happens to this window or its save, what is written is kept here until the site has it.
    if (!this.isSaved()) {
      const was = this.isKept;
      this.keep();
      if (this.isStuck() && was !== this.isKept) this.tell(this.state, { isKept: this.isKept });
    }
    return this.running;
  }

  /** Save until nobody has called since it began. Seeing that and being done is one step, so no call comes in between and is
   * forgotten. */
  async run() {
    try {
      let seen;
      do {
        seen = this.calls;
        await this.save();
      } while (seen !== this.calls && !this.isStuck());
    } finally {
      this.running = null;
    }
  }

  /** Save all of it now. Whether that worked. */
  async flush() {
    do {
      await this.changed();
      await this.showing;
      // What came in while the last answer was on its way goes too. In the middle of something, nothing does.
    } while (!this.isStuck() && !this.isBusy() && this.next());
    return this.isStored() && !Object.keys(this.wrong).length;
  }

  async save() {
    let tries = 0;
    let isLost = false;
    while (!this.isBusy() && !this.isOther && Date.now() >= this.pausedUntil) {
      // Only when it's known what became of the last one, there's a next one, or anything new to read.
      if (!this.sent) {
        if (this.left.length) {
          await this.bringNext();
          if (this.sent) return;
        }
        if (this.isBehind && !(await this.ask())) return;
        const next = this.next();
        if (!next) {
          // More has happened while the last answer was on its way.
          if (this.isBehind || this.left.length) continue;
          if (this.isTooLong) this.tell('too-long');
          else this.tell('saved');
          if (!this.isTooLong) this.forget();
          return;
        }
        this.number += 1;
        this.sent = { ...next, request: this.requestFor(next.edits) };
      }
      if (!this.isStuck()) this.tell('saving');
      const { sent } = this;
      const { part, goal, request } = sent;
      const { signs } = this;
      const { status, body } = await this.sendInTurn('POST', `/api/v1/entries/${this.id}/edits`, request, { isAgain: isLost });
      const code = body?.error?.code;
      if (status === 200) {
        tries = 0;
        isLost = false;
        this.reached = 0;
        this.sent = null;
        this.saved(sent, body);
      } else if (code === 'busy' && tries < 5) {
        tries += 1;
      } else if ((status === 401 || code === 'other_person') && signs !== this.signs) {
        // Whoever left can have signed in again while this was on its way, and nothing else would say so once more.
        tries = 0;
      } else if (code === 'busy' || code === 'other_person') {
        this.fail(status, body);
        return;
      } else if (isNo(status, body)) {
        // The site knows this save, and has not done it.
        this.sent = null;
        if (request.save.by_ai) this.withoutTool(sent, body.error);
        else if (part !== 'page' && code !== 'read_again') {
          this.wrong[part] = partOf(goal, part);
          this.refused(part, body.error);
        } else if (tries < 4) {
          // Somebody took away what this is about, or put something in what this takes away. With the newest page, there are other
          // edits to make.
          tries += 1;
          if (tries > 1 && await this.isWithoutLost((address) => this.sendInTurn('GET', address))) tries = 0;
          else this.isBehind = true;
        } else {
          this.fail(status, body);
          return;
        }
      } else if (status === 0 && (signs !== this.signs || (!isLost && navigator.onLine))) {
        // It may have been saved. The same one is sent again, and gets the same answer.
        isLost = true;
      } else {
        this.fail(status, body);
        return;
      }
    }
  }

  requestFor(edits, isByTool = false) {
    const save = { window: this.window, number: this.number, seen: this.stood.under(edits, this.base.page, this.base.fields), ...(isByTool && { by_ai: true }) };
    return { version: this.stood.version, edits, save };
  }

  /**
   * An AI tool in this browser makes the version `before` into `entry`, which the site has worked out and not stored. `put` shows it. It's done
   * only when the site and the screen have the same entry, the one that this was made from, and it's on its way in the same step: what
   * the person does before or after is in another save, and theirs.
   *
   * That save is the tool's, and says so. When the site refuses it, `toolRefused` says why.
   *
   * Gives `done`, `large` when it's too much for one save, `behind` when the site has another entry by now, or `written` when
   * the screen has.
   */
  byTool(entry, before, put) {
    if (before !== this.entry.version) return 'behind';
    if (this.running || this.isBehind || this.isOther || this.isBusy() || !this.isStored()) return 'written';
    const { base } = this;
    this.toolRefused = null;
    const goal = entryFrom(entry, this.model);
    const planned = this.model.plan(base.page, goal.page, AT_ONCE);
    const edits = [...(goal.title === base.title ? [] : [{ do: 'set_title', title: goal.title }]), ...planned.edits];
    let made = base;
    for (const change of changedParts(base, goal).filter(({ name }) => name !== 'title')) {
      edits.push(...editsFor(made, change, goal));
      made = takingPart(made, change, goal);
    }
    if (edits.length > AT_ONCE || !same(this.model.stored(planned.page), this.model.stored(goal.page))) return 'large';
    if (edits.length) {
      this.number += 1;
      this.sent = { part: 'page', goal, request: this.requestFor(edits, true) };
      put(goal);
      this.changed();
    }
    return 'done';
  }

  /** The site has refused what an AI tool made, because somebody else was quicker. It isn't this person's, so it goes from the
   * screen, and nothing of it is saved under their name. What they have written since stays. */
  withoutTool({ goal }, error) {
    this.toolRefused = error;
    this.show([{ base: goal, mine: this.written() }]);
    this.isBehind = true;
  }

  saved({ part, goal, request: { edits }, isKnown }, { entry, overwritten }) {
    this.made.add(entry.version);
    // What was sent is what this person has seen from here on, whatever others made of it since.
    if (!isKnown) this.stood.has(edits, goal);
    const { page: before } = this.base;
    const mine = this.written();
    this.take(entry, goal);
    const name = part === 'page' ? 'title' : part;
    if (name in this.wrong) {
      delete this.wrong[name];
      this.refused(name, null);
    }
    this.show([{ base: goal, mine }]);
    if (part !== 'page' || edits.some((edit) => edit.do === 'set_title')) {
      // The site can store something in another form than it was written in, and the screen keeps the one that was written. Anything
      // else that is there now is somebody else's, or new.
      const [sent, stored] = [partOf(goal, name), partOf(this.base, name)];
      if (!same(sent, stored) && same(partOf(this.now(), name), sent)) this.settled[name] = { sent, stored };
      else delete this.settled[name];
    }
    this.tellOver(overwritten, before);
  }

  /** Say what was written over. It's kept until it's read, also when this page is closed. */
  tellOver(clashes, page) {
    for (const clash of clashes) {
      const key = JSON.stringify({ ...clash, theirs: null, yours: null, at: null, isUnsaved: undefined });
      // Somebody who goes on writing says the same and more.
      for (const old of this.unread) {
        const [was, now] = [old.clash.theirs?.text, clash.theirs?.text];
        if (old.key !== key || !was || !now?.includes(was.trimEnd())) continue;
        old.close();
        this.unread.delete(old);
      }
      const item = { key, clash, page };
      this.unread.add(item);
      item.close = this.overwrote(clash, page, () => {
        this.unread.delete(item);
        if (this.isStored()) this.forget();
      });
    }
    if (clashes.length) this.keep();
  }

  /** Show what the site has now with these layers on top of it, as `joined` has them. What it leaves out is told. */
  show(layers) {
    const { base: newest, entry } = this;
    const { entry: next, over, apart } = joined(newest, layers, this.model);
    for (const one of apart) if (one.leftOut.length || one.elsewhere.length) this.parted(one);
    const shown = this.arrived(next, entry);
    const isSeen = () => {
      if (this.entry === entry) this.stood.moveTo(newest, entry.version, this.waiting());
    };
    this.showing = shown?.then ? shown.then(isSeen) : null;
    if (!this.showing) isSeen();
    // Both layers are this person's.
    for (const { clash, page } of over) this.tellOver([{ ...clash, by: { kind: 'user', user: this.me, tool: null }, at: Date.now() }], page);
  }

  /** The edits that aren't on the site yet, all of them, and the elements with words that can't be. */
  waiting() {
    const [now, { base }] = [this.written(), this];
    const { edits } = this.model.plan(base.page, this.model.worthSaving(now.page, base.page), Number.MAX_SAFE_INTEGER);
    const others = changedParts(base, now).map(({ name }) => name);
    return { edits, parts: others, fields: now.fields, held: this.aside.holds(), isMore: !this.aside.isEmpty, base: base.page };
  }

  /** Somebody changed these elements as they saw them, and others have changed them since. */
  wroteOver(elements) {
    for (const element of elements) this.stood.pin(element);
  }

  /** Somebody puts words in an element that wasn't there for them, and is by now. */
  neverSaw(id) {
    this.stood.miss(id);
  }

  /** Get the entry as it is on the site, and put what is on the screen on top of it. */
  async ask() {
    // Whatever happens from here on is news again.
    this.isBehind = false;
    const { signs } = this;
    const { status, body } = await this.sendInTurn('GET', `/api/v1/entries/${this.id}`);
    if (status !== 200) {
      this.isBehind = true;
      // The connection was lost and is back already. Nothing else would say so again.
      if (status === 0 && signs !== this.signs) return this.ask();
      this.fail(status, body);
      return false;
    }
    if (body.status === 'trash') {
      // Something has happened since this was read, and it may be back already.
      if (signs !== this.signs) return this.ask();
      this.stop('in-trash');
      return false;
    }
    const [{ base }, mine] = [this, this.written()];
    this.take(body);
    this.show([{ base, mine }]);
    return true;
  }

  /** `isAgain` when the last try got no answer. The browser can have refused to send it at all, so it's sent in the plainest way. */
  async send(method, address, json, { isAgain = false, signal } = {}) {
    const body = json && JSON.stringify(json);
    const size = body ? new TextEncoder().encode(body).length : 0;
    const keepalive = size > 0 && !isAgain && this.underway + size < KEEPALIVE;
    if (keepalive) this.underway += size;
    try {
      const response = await fetch(address, {
        signal, method, body, headers: { 'x-person': this.me, ...(json ? { 'content-type': 'application/json' } : { 'x-by-itself': '1' }) }, keepalive, cache: 'no-store',
      });
      return { status: response.status, body: await response.json() };
    } catch {
      return { status: 0 };
    } finally {
      if (keepalive) this.underway -= size;
    }
  }

  /** The same for the saving, which goes on only when this one is answered or given up. */
  async sendInTurn(method, address, json, more) {
    this.asking = new AbortController();
    try {
      return await this.send(method, address, json, { ...more, signal: this.asking.signal });
    } finally {
      this.asking = null;
    }
  }

  /** It couldn't be saved or read now. When that isn't a clear no, it's tried again as soon as the site is reached. */
  fail(status, body) {
    this.stop(body?.error?.code === 'other_person' ? 'other-person' : status, body);
    if (!['no-answer', 'offline', 'failed'].includes(this.state)) return;
    document.dispatchEvent(new CustomEvent('lost', { detail: { times: this.reached } }));
  }

  stop(reason, body) {
    if (reason === 429) this.pause(body?.error?.wait ?? 60);
    const names = { 0: navigator.onLine ? 'no-answer' : 'offline', 401: 'signed-out', 403: 'may-not', 404: 'gone', 429: 'too-much', 507: 'disk-full' };
    const state = typeof reason === 'string' ? reason : names[reason] ?? 'failed';
    this.tell(state, { isKept: this.keep() });
  }

  /** This person has saved more than the site takes in a while. It said when to go on, and until then nothing is asked. */
  pause(seconds) {
    this.pausedUntil = Date.now() + seconds * 1000;
    clearTimeout(this.pausing);
    this.pausing = setTimeout(() => this.again(), seconds * 1000);
  }

  /** Try again now. */
  again() {
    clearTimeout(this.pausing);
    this.pausedUntil = 0;
    return this.changed();
  }

  /** Keep what isn't saved in this browser. Whether that worked. */
  keep() {
    const { base, sent } = this;
    const now = this.written();
    // A file isn't kept, so neither is its place.
    const mine = { ...now, page: this.model.finished(now.page) };
    const all = { base, sent, mine, stood: this.stood.keep(this.waiting()), aside: this.aside.keep() };
    const pages = [...new Set([...this.unread].map(({ page }) => page))];
    const unread = { pages, all: [...this.unread].map(({ clash, page }) => [clash, pages.indexOf(page)]) };
    // A browser has little room. Words that aren't saved go before messages.
    this.isKept = (pages.length > 0 && this.kept.write({ ...all, unread })) || this.kept.write(all);
    if (this.isKept) this.letGo();
    return this.isKept;
  }

  /** The page is stored. Only what isn't on it is still kept. */
  forget() {
    if (!this.aside.isEmpty || this.unread.size) {
      this.keep();
      return;
    }
    this.kept.clear();
    this.letGo();
  }

  /** What was taken over from other windows is safe somewhere else now. */
  letGo() {
    for (const key of this.adopted) this.kept.clear(key);
    this.adopted.clear();
  }

  /** Bring back what a page that is closed now couldn't save. Whether there was anything. */
  async bringBack() {
    this.left = this.kept.others();
    this.isBack = false;
    if (this.left.length) await this.changed();
    return this.isBack;
  }

  /** The next of those. Whatever is wrong with it, the others and this window go on, and it stays where it is until somebody has
   * seen it. */
  async bringNext() {
    const [key] = this.left;
    const isGone = await this.kept.take(key, async () => {
      const { kept, words } = this.kept.read(key) ?? {};
      if (words) this.strand(key, words);
      if (!kept) return;
      const { base, entry, others } = this;
      const stood = this.stood.copy();
      try {
        await this.bring(kept, key);
      } catch (error) {
        console.info(error);
        // The screen shows what it did before. What the site has by now is read again, and put together with that.
        Object.assign(this, { base, entry, others, stood, sent: null, isBehind: true });
        this.strand(key, this.kept.words(key));
      }
    });
    // Another window is still writing it, or it's closing right now.
    if (!isGone) this.kept.waitFor(key);
    this.left.shift();
  }

  /** Put what another window kept under `key` on the screen. When nobody can say yet what became of the last thing that it sent, that
   * is sent from here. */
  async bring({ base, mine, sent, unsure, stood, seen, aside, unread }, key) {
    // What this window has seen is known when it's shown. Until then, what the other one wrote over here would look as if it was.
    await this.showing;
    let isUnknown = false;
    let answer = {};
    if (mine) {
      const { base: was, others } = this;
      if (sent) answer = await this.ofAnother(sent.request);
      const { status, body } = answer;
      isUnknown = Boolean(sent) && status !== 200 && !isNo(status, body);
      // What an AI tool made there and the site refused isn't what this person has written.
      const start = sent?.request.save?.by_ai && isNo(status, body) ? sent.goal : base;
      const [before, here] = [this.now(), this.written()];
      // What the other one had sent can be here already, and isn't something that this one has made.
      const isHere = Boolean(sent) && this.stood.isIn(base, sent.goal, was);
      // For the same thing, what this window has counts. What the other one had there is told.
      const first = hereFirst({ base: isHere ? sent.goal : start, closed: mine, was, others, here }, this.model);
      if (status === 200) {
        this.made.add(body.entry.version);
        this.take(body.entry);
      }
      this.stood.bring(stood, seen ?? base);
      let isDone = status === 200;
      if (isDone) this.stood.has(sent.request.edits, sent.goal);
      if (isUnknown) {
        // The words are on the screen all the same. Whether they were stored is seen from what they put on the page.
        isDone = this.stood.isOn(sent.request.edits, this.base.page);
        // From then on others can have changed it, and that hasn't been seen.
        if (isDone) this.stood.has(sent.request.edits, sent.goal);
        this.sent = { ...sent, goal: isDone ? this.base : mergeEntries(base, sent.goal, this.base, this.model), isKnown: isDone || sent.isKnown };
      }
      const began = isDone ? sent.goal : unsure && this.stood.isIn(base, unsure, this.base) ? unsure : start;
      this.show([{ base: began, from: start, mine }, first, { base: was, mine: here }]);
      if (status === 200) this.tellOver(body.overwritten.filter((clash) => !isKeptIn(clash, this.now(), this.model)), base.page);
      this.isBack ||= !this.model.same(before.page, this.now().page) || changedParts(before, this.now()).length > 0;
    }
    for (const [clash, page] of unread?.all ?? []) this.tellOver([clash], unread.pages[page]);
    const homeless = aside.length ? this.aside.bring(aside) : [];
    this.isBack ||= homeless.length < aside.length;
    this.adopt(key, homeless);
    if (isUnknown) this.fail(answer.status, answer.body);
  }

  /** Send the last save of another window once more. */
  async ofAnother(request, isAgain = false) {
    const { signs } = this;
    const answer = await this.sendInTurn('POST', `/api/v1/entries/${this.id}/edits`, request, { isAgain });
    // The line was lost and is back already. Nothing else would say so again.
    return answer.status === 0 && signs !== this.signs ? this.ofAnother(request, true) : answer;
  }

  /** What was kept under `key` is this window's now, apart from what is `homeless`: it has no place here, and stays there. When the
   * browser has no room for both, the other one stays as it is until this one is stored. */
  adopt(key, homeless) {
    if (homeless.length) {
      this.kept.write({ aside: homeless }, key);
      this.strand(key, this.kept.words(key));
    } else this.adopted.add(key);
    if (this.isSaved()) this.forget();
    else this.keep();
  }

  /** Say what is kept under `key` and can't be brought back. It stays there until somebody lets it go. */
  strand(key, words) {
    if (this.strands.has(key)) return;
    this.strands.add(key);
    // What the site has already is no news.
    const known = JSON.stringify([this.entry.title, this.entry.fields, this.entry.content]);
    const news = words.filter((word) => !known.includes(JSON.stringify(word).slice(1, -1)));
    this.stranded((news.length ? news : words).join('\n'), () => {
      this.strands.delete(key);
      this.kept.clear(key);
    });
  }
}
