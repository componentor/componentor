// The design of the whole site: its colors, letters, room and named styles. Everything on the page here is shown with it.
//
// What somebody tries out is only on their screen, in `draft`. It's on the site when they say so, because a design is on every
// page, and those are published already. The core has the rules, as for the page.
import { api } from '../media/api.js';
import { isSame } from './book.js';

/** Whether it's a group of things, such as the colors. The CSS of the site is one text. */
const isGroup = (all) => all !== null && typeof all === 'object';
/** What `design` says about the same things as `change` does: null where it says nothing. */
const sameOf = (design, change) => Object.fromEntries(Object.entries(change).map(([group, all]) => [group, isGroup(all) ? Object.fromEntries(Object.keys(all).map((name) => [name, design[group]?.[name] ?? null])) : design[group] ?? null]));

export class Design extends EventTarget {
  /** `stored` is the design as the API gives it. */
  constructor(ask, stored) {
    super();
    Object.assign(this, { ask, stored, draft: {} });
    /** The pictures in the CSS of the site that were asked for. */
    this.asked = new Set();
    this.last = Promise.resolve();
    this.now = this.asIf({});
  }

  /** How the site would be with `draft`, or `{ error }`. */
  asIf(draft, pictures) {
    const isNothing = !Object.keys(draft).length;
    return this.ask({ do: 'design', now: this.stored.changed, changes: isNothing ? null : draft, pictures });
  }

  /** Whether whoever works here may do this, such as `change_design` or `change_site_css`. */
  may(action) {
    return this.stored.allowed.includes(action);
  }

  get mayChange() {
    return this.may('change_design');
  }

  /** Whether somebody has tried out something that the site doesn't have. */
  get isTried() {
    return Object.keys(this.draft).length > 0;
  }

  /** The value of a token as the site has it, or null when nobody has changed it. */
  changedTo(group, name) {
    return this.now.changed[group]?.[name] ?? null;
  }

  /** Show the page with another value of one token, which is null for what it was from the start. Whether it can be. */
  attempt(group, name, value) {
    return this.bring({ ...this.draft, [group]: { ...this.draft[group], [name]: value } });
  }

  /** The same for what is one text, such as `css`. Gives null, or what is wrong with it. */
  put(name, value, pictures) {
    return this.bring({ ...this.draft, [name]: value }, pictures) ? null : this.refused;
  }

  /** Show the page with all of `draft`. The core reads its `pictures` first. */
  bring(draft, pictures) {
    const now = this.asIf(draft, pictures);
    // The core goes on with what was there.
    if (now.error) {
      this.refused = now;
      return false;
    }
    // Back at what the site has, there's nothing to save.
    this.draft = isSame(now.changed, this.stored.changed) ? {} : draft;
    this.take(now);
    return true;
  }

  /** Go on with what another window tried out, together with what is tried out here. Whether all of it is shown. */
  join(draft) {
    if (!this.mayChange) return false;
    const groups = new Set([...Object.keys(draft), ...Object.keys(this.draft)]);
    const both = Object.fromEntries([...groups].map((group) => {
      const [theirs, ours] = [draft[group], this.draft[group]];
      return [group, isGroup(theirs ?? ours) ? { ...theirs, ...ours } : ours === undefined ? theirs : ours];
    }));
    return this.bring(both) && isSame(sameOf(both, draft), sameOf(draft, draft));
  }

  take(now) {
    // How wide a phone is, is in the CSS and the pictures of the page too.
    const isNewStyle = !isSame(now.styles, this.now.styles) || !isSame(now.tokens.screen, this.now.tokens.screen);
    this.now = now;
    this.dispatchEvent(new CustomEvent('changed', { detail: { isNewStyle } }));
    this.learn(now.lacks);
  }

  /** Somebody else has put a picture in the CSS of the site that nobody here has heard of. */
  async learn(lacks) {
    const news = lacks.filter((id) => !this.asked.has(id));
    if (!news.length) return;
    for (const id of news) this.asked.add(id);
    const answers = await Promise.all(news.map((id) => api('GET', `/media/${id}`)));
    const pictures = answers.filter(({ ok }) => ok).map(({ json: { id, file: { width, height, copies }, trash } }) => ({ id, state: trash ? 'trash' : 'there', width, height, copies }));
    if (pictures.length) this.take(this.asIf(this.draft, pictures));
  }

  letGo() {
    this.bring({});
  }

  /** Give the site what was tried out. */
  async save() {
    const { draft } = this;
    const answer = await this.send(draft);
    // What somebody has tried since is still to be saved.
    if (answer.was && isSame(this.draft, draft)) this.letGo();
    return answer;
  }

  /** Change the site's design. Gives `{ was }`, which takes it back when it's sent. When it couldn't be done, the `problem` is
   * `clash`, because somebody else has changed the same thing, or `failed`. One at a time. */
  send(change) {
    const answer = this.last.then(() => this.sendNow(change));
    this.last = answer;
    return answer;
  }

  async sendNow(change) {
    const was = sameOf(this.stored.changed, change);
    for (;;) {
      const { ok, status, json } = await api('POST', '/design', { version: this.stored.version, change });
      if (ok) {
        this.arrived(json, true);
        return { was };
      }
      if (status !== 409 || !(await this.read())) return { problem: 'failed' };
      if (!isSame(was, sameOf(this.stored.changed, change))) return { problem: 'clash' };
    }
  }

  /** Get what the site has now. */
  async read() {
    const { ok, json } = await api('GET', '/design');
    if (ok) this.arrived(json);
    return ok;
  }

  /** What the site has now. Whoever tries out something that somebody else has just changed hears `overtaken`. */
  arrived(stored, isMine = false) {
    if (stored.version < this.stored.version) return;
    // It's read whenever something can have been missed. The same once more is no news, and nothing is made anew for it.
    const isKnown = isSame({ ...stored, version: 0 }, { ...this.stored, version: 0 });
    if (isKnown) {
      this.stored = stored;
      return;
    }
    const isOvertaken = !isMine && !isSame(sameOf(this.stored.changed, this.draft), sameOf(stored.changed, this.draft));
    this.stored = stored;
    if (isOvertaken) this.dispatchEvent(new Event('overtaken'));
    // What was tried out goes on top of it, when it still can.
    if (!this.bring(this.draft)) this.letGo();
  }
}
