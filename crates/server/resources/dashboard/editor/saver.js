// Saves what is written, all the time. It compares what is on the screen with what the site has, and sends the
// difference as edits. The next save begins when the one before is answered, so they never overtake each other, and
// a slow connection only makes each of them bigger.
//
// Nothing that is written stays behind without a next try on its way. An answer that is lost once is asked for at once.
// When that is lost too, the live connection makes sure that the site can be reached, and says so (`lost` and `reached`
// on the document). It knows best, because it has to find the way back anyway.
//
// An entry is `{ title, slug, parent, fields, page }` here.
import { merge, plan, worthSaving, writtenOver } from './changes.js';
import { finished, fromStoredPage, isTooLong, sameKind, samePage, samePlace, sameSettings, sameText } from './page.js';
import { fromStored } from './text.js';

/** The biggest request that browsers finish when its page is closed, in bytes. They refuse a bigger one that asks for it. */
const KEEPALIVE = 60_000;
/** The most edits in one request. */
const AT_ONCE = 500;

const same = (one, other) => one === other || JSON.stringify(sorted(one ?? null)) === JSON.stringify(sorted(other ?? null));
const sorted = (value) => (value && typeof value === 'object' && !Array.isArray(value)
  ? Object.fromEntries(Object.keys(value).sort().map((key) => [key, sorted(value[key])]))
  : value);

export const entryFrom = ({ title, slug, parent, fields, content }) => ({ title, slug, parent, fields, page: fromStoredPage(content) });

/** The parts of an entry besides its page, as pairs of a name and a value. */
const partsOf = ({ title, slug, parent, fields }) => [
  ['title', title], ['slug', slug], ['parent', parent], ...Object.entries(fields).map(([name, value]) => [`field ${name}`, value]),
];
const partOf = (entry, name) => (name.startsWith('field ') ? entry.fields[name.slice(6)] : entry[name]);
const withPart = (entry, name, value) => (name.startsWith('field ')
  ? { ...entry, fields: { ...entry.fields, [name.slice(6)]: value } }
  : { ...entry, [name]: value });

/** What two people made of the same entry. For the same part, mine is kept. */
export function mergeEntries(base, mine, theirs) {
  let entry = { ...theirs, page: merge(base.page, mine.page, theirs.page) };
  for (const [name, value] of partsOf(mine)) if (!same(value, partOf(base, name))) entry = withPart(entry, name, value);
  return entry;
}

/** What `mine` writes over in `theirs`, when both began as `seen`. The API says the same, as long as it knows that version. */
function clashesOf(seen, mine, theirs) {
  // The site takes away spaces at the ends.
  const bare = (value) => (typeof value === 'string' ? value.trim() : value);
  const parts = partsOf(theirs).filter(([name, value]) => {
    const [before, here] = [partOf(seen, name), partOf(mine, name)];
    return !same(bare(value), bare(before)) && !same(value, here) && !same(here, before);
  });
  return [...parts.map(([name, value]) => ({ part: name, theirs: value ?? null })), ...writtenOver(seen.page, mine.page, theirs.page)];
}

/** Whether somebody who had read `seen` writes over something new with this. The site doesn't know each version of a sitting
 * any more, and then also tells what was there already, such as this person's own words. */
function isNews({ part, field, block, what, theirs }, seen) {
  if (part !== 'block') return !same(theirs, partOf(seen, part === 'field' ? `field ${field}` : part) ?? null);
  const line = seen.page.lines.find(({ id }) => id === block);
  if (!line) return true;
  if (what === 'text') return !sameText(line, { text: theirs?.text ?? '', marks: fromStored(theirs?.text ?? '', theirs?.marks) });
  if (!what.startsWith('setting:')) return true;
  const name = what.slice(8);
  return !same(theirs, (name === 'level' ? line.level : line.settings?.[name]) ?? null);
}

/** Whether `now` shows that the change from `before` to `sent` was saved, though the answer never came. A save is done as a
 * whole or not at all, so one trace of it is enough. */
function wasSaved(before, sent, now) {
  if (partsOf(sent).some(([name, value]) => !same(value, partOf(before, name)) && same(value, partOf(now, name)))) return true;
  const [was, is] = [before, now].map(({ page }) => new Map(page.lines.map((line) => [line.id, line])));
  const mine = new Set(sent.page.lines.map(({ id }) => id));
  const isMine = (line) => {
    const [old, here] = [was.get(line.id), is.get(line.id)];
    if (!old || !here) return !old && Boolean(here);
    return [sameText, sameKind, samePlace, sameSettings].some((alike) => !alike(line, old) && alike(line, here));
  };
  return sent.page.lines.some(isMine) || before.page.lines.some(({ id }) => !mine.has(id) && !is.has(id));
}

export class Saver {
  /**
   * `now` gives the entry as it is on the screen, `arrived` shows a new one, and `isBusy` says when the person is in the
   * middle of something. `told` hears the state: `saved`, `saving`, or what is wrong. `overwrote` gets what was
   * written over, and `refused` a part that the site doesn't take, or null when it's fine again. `isWithoutLost` takes away
   * pictures that are deleted, and says whether there were any. `restored` hears that something is back that a closed page had
   * kept, and whether more of it has to wait.
   */
  constructor({ entry, me, now, arrived, isBusy, told, overwrote, refused, isWithoutLost, restored }) {
    Object.assign(this, { id: entry.id, me, now, arrived, isBusy, told, overwrote, refused, isWithoutLost, restored });
    this.take(entry);
    this.stand();
    /** The versions that this page made. */
    this.made = new Set();
    this.settled = {};
    this.wrong = {};
    /** The site has asked for a pause until this moment. */
    this.pausedUntil = 0;
    /** How often something has said that the site can be reached. */
    this.signs = 0;
    /** How often the live connection has reached the site since anything was saved, without that helping. */
    this.reached = 0;
    /** How often something has said that there's something to save or to read. */
    this.calls = 0;
    this.state = 'saved';
    this.key = `componentor unsaved ${me} ${entry.id} `;
    this.own = this.key + crypto.randomUUID();
    /** What closed pages kept, and that is on the screen now but not kept by this page yet. */
    this.brought = new Set();
    // As long as this page is open, what it keeps in the browser is its own.
    navigator.locks?.request(this.own, () => new Promise(() => {}));
    addEventListener('online', () => {
      this.signs += 1;
      this.changed();
    });
    document.addEventListener('reached', () => {
      this.signs += 1;
      if (!this.isStuck()) return;
      this.reached += 1;
      this.changed();
    });
    document.addEventListener('visibilitychange', () => document.hidden || !this.isStuck() || this.changed());
    addEventListener('beforeunload', (event) => this.isSaved() || event.preventDefault());
    addEventListener('pagehide', () => this.isSaved() || this.keep());
  }

  take(entry) {
    this.base = entryFrom(entry);
    this.entry = entry;
  }

  /** What is written from here on is written on the newest that this page has read: its `version`, which `seen` is. */
  stand() {
    this.version = this.entry.version;
    this.seen = this.base;
  }

  /** The same when `mine` is on the screen, and was written when only `seen` was read. From here on the site can't say what that
   * writes over, so it's found here. */
  standWith(mine = this.now(), seen = this.seen) {
    const clashes = clashesOf(seen, mine, this.base);
    this.stand();
    if (clashes.length) this.overwrote(clashes);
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

  /** The next thing to send: the edits, and the entry after them. The page and the title go first. Everything else
   * goes one by one, so that what can't be saved doesn't stop the rest. */
  next() {
    const now = this.now();
    const goal = { ...this.base };
    const edits = [];
    const differs = (name) => {
      const [value, base, settled] = [partOf(now, name), partOf(this.base, name), this.settled[name]];
      // The site can store something in another form than it was written in.
      const isKnown = same(value, base) || (settled && same(value, settled.sent) && same(base, settled.stored));
      return !isKnown && !(name in this.wrong && same(this.wrong[name], value));
    };
    if (differs('title')) {
      edits.push({ do: 'set_title', title: now.title });
      goal.title = now.title;
    }
    const page = worthSaving(now.page, this.base.page);
    this.isTooLong = !samePage(page, this.base.page) && isTooLong(page);
    if (!this.isTooLong) {
      const planned = plan(this.base.page, page, AT_ONCE - edits.length);
      edits.push(...planned.edits);
      goal.page = planned.page;
    }
    if (edits.length) return { part: 'page', edits, goal };
    for (const [part, value] of partsOf(now)) {
      if (!differs(part)) continue;
      const edit = part === 'slug' ? { do: 'set_slug', slug: value }
        : part === 'parent' ? { do: 'set_parent', parent: value }
          : { do: 'set_field', field: part.slice(6), value: value ?? null };
      return { part, edits: [edit], goal: withPart(this.base, part, value) };
    }
    return null;
  }

  isSaved() {
    return this.state === 'saved' && !this.next() && !this.isTooLong;
  }

  /** Something is new on the screen, or it's time to try again. */
  changed() {
    // It waits for what others did, and isn't saved yet.
    if (this.running && this.state === 'saved' && this.next()) this.tell('saving');
    this.calls += 1;
    this.running ??= this.run();
    // While nothing gets through, every change is kept here.
    if (this.isStuck()) this.keep();
    return this.running;
  }

  /** Save until nobody has called since the last save began. Seeing that and being done is one step, so that no call comes in
   * between and is forgotten. */
  async run() {
    try {
      let seen;
      do {
        seen = this.calls;
        await this.save();
        // What had to wait for this save.
        if (this.isMore && !this.isStuck()) await this.bringBack();
      } while (seen !== this.calls && !this.isStuck());
    } finally {
      this.running = null;
    }
  }

  /** Save all of it now. Whether that worked. */
  async flush() {
    await this.changed();
    // What came in while the last answer was on its way.
    if (!this.isStuck() && !this.isBusy() && this.next()) return this.flush();
    return this.isSaved() && !Object.keys(this.wrong).length;
  }

  async save() {
    let tries = 0;
    let isLost = false;
    while (!this.isBusy() && Date.now() >= this.pausedUntil) {
      if ((this.unanswered || this.isBehind) && !(await this.ask())) return;
      const next = this.next();
      if (!next) {
        // More has happened while the last answer was on its way.
        if (this.isBehind) continue;
        if (this.isTooLong) this.tell('too-long');
        else this.tell('saved');
        if (!this.isTooLong) this.forget();
        return;
      }
      if (!this.isStuck()) this.tell('saving');
      const { part, edits, goal } = next;
      const { signs } = this;
      const { status, body } = await this.send('POST', `/api/v1/entries/${this.id}/edits`, { version: this.version, edits }, goal);
      if (status === 200) {
        tries = 0;
        isLost = false;
        this.reached = 0;
        this.saved(part, goal, body);
      } else if (body?.error?.code === 'busy' && tries < 5) {
        tries += 1;
      } else if (body?.error?.code === 'read_again' && tries < 2) {
        // Too much has happened since for the site to say what this writes over. The words are on the screen, so
        // they go on top of the newest page.
        tries += 1;
        if (!(await this.ask())) return;
        this.standWith();
      } else if (part !== 'page' && [409, 422].includes(status)) {
        this.wrong[part] = partOf(goal, part);
        this.refused(part, body.error);
      } else if (status === 422 && tries < 3) {
        // Someone took away what this is about, or put back what this puts back. With the newest page, there are other edits to
        // make. From the old version, the site can still say what they write over, and who wrote it.
        tries += 1;
        if (!(await this.ask())) return;
        // Or the old version isn't in the history any more.
        if (tries > 2) this.standWith();
      } else if (status === 422 && part === 'page' && await this.isWithoutLost()) {
        tries = 0;
      } else if (status === 0 && (signs !== this.signs || (!isLost && navigator.onLine))) {
        // It may have been saved. The site is asked, and what was written meanwhile goes along with the next one.
        isLost = true;
      } else {
        this.fail(status, body);
        return;
      }
    }
  }

  saved(part, goal, { entry, overwritten }) {
    const before = this.base;
    const news = overwritten.filter((clash) => isNews(clash, this.seen));
    this.made.add(entry.version);
    const mine = this.now();
    this.take(entry);
    this.standWith(mine, goal);
    const name = part === 'page' ? 'title' : part;
    // The title goes with the page, and most often it wasn't sent. What the site has then is somebody else's.
    if (!same(partOf(goal, name), partOf(before, name))) this.settled[name] = { sent: partOf(goal, name), stored: partOf(this.base, name) };
    if (name in this.wrong) {
      delete this.wrong[name];
      this.refused(name, null);
    }
    this.arrived(mergeEntries(goal, mine, this.base), entry);
    if (news.length) this.overwrote(news);
  }

  /** Get the entry as it is on the site, and put what is on the screen on top of it. */
  async ask() {
    // Whatever happens from here on is news again.
    this.isBehind = false;
    const { signs } = this;
    const { status, body } = await this.send('GET', `/api/v1/entries/${this.id}`);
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
    this.follow(body, this.base, this.unanswered);
    this.unanswered = null;
    return true;
  }

  /** Go on from `entry`. What is on the screen began as `base`, and `sent` may have been saved. */
  follow(entry, base, sent, mine = this.now()) {
    const newest = entryFrom(entry);
    const isSaved = Boolean(sent) && wasSaved(base, sent, newest);
    this.take(entry);
    // From the old version, the site can say what this writes over.
    if (isSaved) this.standWith(mine, sent);
    this.arrived(mergeEntries(isSaved ? sent : base, mine, newest), entry);
    // With nothing of its own to send, this page has seen the newest.
    if (!this.next()) this.stand();
  }

  async send(method, address, json, goal) {
    const body = json && JSON.stringify(json);
    // Until there's an answer, nobody knows whether it arrived.
    if (goal) this.unanswered = goal;
    try {
      const response = await fetch(address, {
        method, body, headers: json ? { 'content-type': 'application/json' } : { 'x-by-itself': '1' }, keepalive: Boolean(body) && new Blob([body]).size < KEEPALIVE, cache: 'no-store',
      });
      const answer = await response.json();
      if (goal) this.unanswered = null;
      return { status: response.status, body: answer };
    } catch {
      return { status: 0 };
    }
  }

  /** It couldn't be saved or read now. When that isn't a clear no, it's tried again as soon as the site is reached. */
  fail(status, body) {
    this.stop(status, body);
    if (!['no-answer', 'offline', 'failed'].includes(this.state)) return;
    document.dispatchEvent(new CustomEvent('lost', { detail: { times: this.reached } }));
  }

  stop(reason, body) {
    if (reason === 429) this.pause(body?.error?.wait ?? 60);
    const names = { 0: navigator.onLine ? 'no-answer' : 'offline', 401: 'signed-out', 403: 'may-not', 404: 'gone', 429: 'too-much' };
    const state = typeof reason === 'string' ? reason : names[reason] ?? 'failed';
    this.state = state;
    this.told(state, { isKept: this.keep() });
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
    const { base, version, seen, unanswered } = this;
    const now = this.now();
    // A file isn't kept, so neither is its place.
    const mine = { ...now, page: finished(now.page) };
    const isKept = this.put(this.own, { base, version, seen: seen === base ? undefined : seen, unanswered, mine });
    if (isKept) this.forgetBrought();
    return isKept;
  }

  put(key, what) {
    try {
      localStorage.setItem(key, JSON.stringify(what));
      return true;
    } catch {
      return false;
    }
  }

  forget() {
    try {
      localStorage.removeItem(this.own);
      this.forgetBrought();
    } catch {
      // A browser that keeps nothing has nothing to forget.
    }
  }

  forgetBrought() {
    for (const key of this.brought) localStorage.removeItem(key);
    this.brought.clear();
  }

  /** What other pages with this entry have kept. */
  kept() {
    try {
      return Object.keys(localStorage).filter((key) => key.startsWith(this.key) && key !== this.own && !this.brought.has(key));
    } catch {
      return [];
    }
  }

  /** Bring back what pages that are closed now couldn't save, one on top of the other. Whether there's something to save now. */
  async bringBack() {
    let isBack = false;
    const wasMore = this.isMore;
    this.isMore = false;
    for (const key of this.kept()) {
      const bring = () => {
        const kept = localStorage.getItem(key);
        if (!kept) return;
        const before = this.now();
        const what = JSON.parse(kept);
        // Whether it was saved after all shows now, and not when this page has saved something too.
        if (what.unanswered && !wasSaved(what.base, what.unanswered, this.base)) what.unanswered = null;
        if (!this.join(what)) {
          this.isMore = true;
          this.put(key, what);
          return;
        }
        // It's gone from there when this page keeps it, or when it's saved.
        this.brought.add(key);
        this.keep();
        isBack ||= !samePage(before.page, this.now().page) || partsOf(this.now()).some(([name, value]) => !same(value, partOf(before, name)));
      };
      // Another window may still be writing it.
      if (navigator.locks) await navigator.locks.request(key, { ifAvailable: true }, (lock) => lock && bring());
      else bring();
    }
    if (isBack) this.calls += 1;
    this.isRestored ||= isBack;
    if (isBack || this.isMore !== Boolean(wasMore)) this.restored({ isBack: this.isRestored, isMore: this.isMore });
    return isBack || this.isMore;
  }

  /** Put what a closed page kept on top of what is on the screen. Whether that can be done now: an edit names one version, so
   * what was written on another one waits until everything here is saved. For what was saved after all (`unanswered`), it's
   * found here what the rest writes over, so it needs no version. */
  join({ base, version, seen = base, unanswered, mine }) {
    const isAlone = !this.next();
    if (this.unanswered || (!isAlone && !unanswered && version !== this.version)) return false;
    const here = this.now();
    const stood = isAlone ? { version, seen } : { version: this.version, seen: this.seen };
    Object.assign(this, stood);
    this.follow(this.entry, base, unanswered, mine);
    const back = this.now();
    // Both are changes to the newest page now.
    const clashes = clashesOf(this.base, back, here);
    this.arrived(mergeEntries(this.base, back, here), this.entry);
    if (!isAlone) Object.assign(this, stood);
    if (!this.next()) this.stand();
    if (clashes.length) this.overwrote(clashes.map((clash) => ({ ...clash, by: { kind: 'user', user: this.me }, isUnsaved: true })));
    return true;
  }
}
