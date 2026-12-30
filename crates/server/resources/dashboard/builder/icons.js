// The icons of the site's own (record 0014): those on the page, and those that can be chosen. The core draws them, so they look
// the same here as on the page.
import { bring, say } from '../icons-sending.js';
import { dropping } from '../media/drop.js';

/** What names an icon of the site's own. The built-in ones have names that people can read. */
const IS_ID = /^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/;
let count = 0;

export class OwnIcons {
  /** `ask` is the core, and `template` has the part for bringing new ones, for those who may. */
  constructor(ask, { template }) {
    Object.assign(this, { ask, template });
    /** What each is called, and its drawing. Of one that is deleted there's nothing. */
    this.known = new Map();
    /** The sets as they were last seen, before anybody searched in them. */
    this.sets = null;
    /** What takes the files that are brought in each window, by its part for that. */
    this.takers = new WeakMap();
    // Fields take files too, whoever may bring icons.
    dropping((event) => this.taker?.over(Boolean(event)), (files) => this.taker.take(files), () => Boolean(this.taker));
  }

  /** The one of the window that is open just now, if any. */
  get taker() {
    return this.takers.get(document.querySelector('.build-icons:popover-open .build-icon-bring'));
  }

  /** What the site says about some of them. Whether the page looks different now. */
  learn(icons = []) {
    if (!icons.length) return false;
    const { drawn, is_different: isDifferent } = this.ask({ do: 'know', icons });
    for (const { id, name = '' } of icons) this.known.set(id, drawn[id] ? { name, html: drawn[id] } : null);
    return isDifferent;
  }

  /** What the icon `value` of the site's own is called, or null when it isn't one, or isn't there. */
  nameOf(value) {
    return this.known.get(value)?.name ?? null;
  }

  /** Every one that can be chosen, as far as it's known: its id and what it's called. */
  all() {
    return [...this.known].filter(([, icon]) => icon).map(([id, { name }]) => [id, name]);
  }

  /** Whether `value` was an icon that is deleted. */
  isGone(value) {
    return IS_ID.test(value) && !this.known.get(value);
  }

  /** It as an element, or null. The names inside it are other ones each time, so that two drawings never take each other's. */
  drawing(value) {
    const { html } = this.known.get(value) ?? {};
    if (!html) return null;
    const holder = document.createElement('template');
    holder.innerHTML = html.replaceAll(`choose-${value}`, `own-icon-${count += 1}`);
    return holder.content.firstElementChild;
  }

  /** The sets with those that these words are about. Null when the site didn't answer. */
  async find(words, signal) {
    const answer = await fetch(`/dashboard/icons/found?${new URLSearchParams({ find: words })}`, { signal })
      .then((answer) => (answer.ok ? answer.json() : null))
      .catch(() => null);
    if (!answer) return null;
    const { sets } = answer;
    this.learn(sets.flatMap(({ icons }) => icons));
    const found = sets.map(({ icons, ...set }) => ({ ...set, icons: icons.map(({ id }) => id).filter((id) => this.known.get(id)) }));
    if (!words) this.sets = found;
    return found;
  }

  /** The part for bringing new ones, for one window. `over` hears whether files are dragged over the page, and `came` which set
   * they are in. Null for those who may not. */
  bringing({ over, came }) {
    if (!this.template) return null;
    const place = document.createElement('div');
    place.className = 'build-icon-bring';
    place.append(this.template.content.cloneNode(true));
    const take = async (files) => files.length && came(await bring(place, files));
    place.addEventListener('change', ({ target }) => {
      take([...target.files]);
      target.value = '';
    });
    this.takers.set(place, { over, take });
    return { place, quiet: () => say(place) };
  }
}
