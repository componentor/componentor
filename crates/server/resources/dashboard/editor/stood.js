// What somebody who writes has seen: the one place that knows it. Each save says what it stands on, for each part that it
// changes, and the site compares that with what it has. So it's certain whether they write over something that they haven't
// seen.
//
// That moves on only when the screen really shows what is new, and never for a part that they have changed since they saw it.
// Such a part is `pinned`: it stays what it was until it's saved.

/** The same value with what is in it in one order, whoever wrote it down: the site, the core in the browser, or a database. */
export const sorted = (value) => {
  if (Array.isArray(value)) return value.map(sorted);
  return value && typeof value === 'object' ? Object.fromEntries(Object.keys(value).sort().map((key) => [key, sorted(value[key])])) : value;
};

/** The parts of an entry besides its page, as pairs of a name and a value. */
export const partsOf = ({ title, slug, parent, fields }) => [
  ['title', title], ['slug', slug], ['parent', parent], ...Object.entries(fields).map(([name, value]) => [`field ${name}`, value]),
];
export const partOf = (entry, name) => (name.startsWith('field ') ? entry.fields[name.slice(6)] : entry[name]);

const PARTS = { set_title: () => 'title', set_slug: () => 'slug', set_parent: () => 'parent', set_field: ({ field }) => `field ${field}` };

/** Every element in a list of stored ones by its ID: itself without what is inside it, and the IDs of what is. */
function byId(list, found = new Map()) {
  for (const { slots, ...element } of list) {
    const inside = Object.values(slots ?? {}).flat();
    found.set(element.id, { element, inside: inside.map(({ id }) => id) });
    byId(inside, found);
  }
  return found;
}

const known = new WeakMap();
/** The same for a page, which is never changed once it's made. */
export function elementsOf(model, page) {
  if (!known.has(page)) known.set(page, byId(model.stored(page).root));
  return known.get(page);
}

function within(elements, id) {
  return [id, ...(elements.get(id)?.inside ?? []).flatMap((child) => within(elements, child))];
}

/** Which of two versions is the older one: `3`, or `3.7` with a working copy. */
function older(one, other) {
  const [[entry, copy = 0], [same, last = 0]] = [one, other].map((version) => version.split('.').map(Number));
  return entry < same || (entry === same && copy <= last) ? one : other;
}

export class Stood {
  /** `entry` is on the screen, and is `version`. */
  constructor(model, entry, version) {
    Object.assign(this, { model, shown: entry, version, parts: new Map(), elements: new Map() });
  }

  /** What was seen of a part besides the page. */
  part(name) {
    return this.parts.has(name) ? this.parts.get(name) : partOf(this.shown, name);
  }

  /** What was seen of an element, as the site had it, or undefined when it wasn't there. A setting that it didn't have is pinned as null, and isn't said: a button has
   * no marks, and the site refuses an element with a setting that it can't have. */
  element(id) {
    const { isMissing, whole, text, props, style } = this.elements.get(id) ?? {};
    if (isMissing) return undefined;
    const element = whole ?? elementsOf(this.model, this.shown.page).get(id)?.element;
    if (!element || (!text && !props && style === undefined)) return element;
    const all = Object.entries({ ...element.props, ...text, ...props }).filter(([, value]) => value !== null);
    return { ...element, props: Object.fromEntries(all), ...(style !== undefined && { style }) };
  }

  /** Remember what was seen of what an edit changes, as `seen` has it: the element, or undefined when it had none. `base` is the page
   * that the edit is made on. */
  each(edit, base, seen, pins) {
    const id = edit.block;
    const add = (one, more) => pins.set(one, { ...pins.get(one), ...more });
    if (edit.do === 'remove') {
      for (const one of within(elementsOf(this.model, base), id)) if (seen(one)) add(one, { whole: seen(one) });
      return;
    }
    if (typeof id !== 'string') return;
    const element = seen(id);
    if (!element) {
      // It wasn't there for them, and is by now: somebody has put it back. That they haven't seen it has to be remembered too.
      add(id, { isMissing: true });
      return;
    }
    const { props = {}, style = {} } = element;
    if (edit.do === 'replace_text' || edit.do === 'set_marks') add(id, { text: { text: props.text ?? null, marks: props.marks ?? null } });
    else if (edit.do === 'set') add(id, { props: { ...pins.get(id)?.props, ...Object.fromEntries(Object.keys(edit.settings).map((name) => [name, props[name] ?? null])) } });
    else if (edit.do === 'set_style') add(id, { style });
  }

  /** What the site is told that `edits` stand on. They're made on the page `base`. */
  under(edits, base) {
    const seen = {};
    const elements = new Map();
    const here = elementsOf(this.model, base);
    for (const edit of edits) {
      const name = PARTS[edit.do]?.(edit);
      if (name?.startsWith('field ')) (seen.fields ??= {})[name.slice(6)] = this.part(name) ?? null;
      else if (name) seen[name] = this.part(name) ?? null;
      else if (typeof edit.block === 'string') {
        for (const id of edit.do === 'remove' ? within(here, edit.block) : [edit.block]) {
          const element = this.element(id);
          if (element) elements.set(id, element);
        }
      }
    }
    return { ...seen, elements: [...elements.values()] };
  }

  /** Whether something that `edits` put on a page is on this one. */
  isOn(edits, page) {
    const there = elementsOf(this.model, page);
    return edits.some((edit) => edit.do === 'insert' && there.has(edit.block.id));
  }

  /** Whether something that was changed from `before` to `after` is in the entry `now`. A save is done as a whole or not at all, so
   * one trace of it is enough. It's for saves that had no number yet. */
  isIn(before, after, now) {
    const [was, made, is] = [before, after, now].map((entry) => new Map([
      ...partsOf(entry), ...[...elementsOf(this.model, entry.page)].map(([id, { element }]) => [`block ${id}`, element]),
    ].map(([name, value]) => [name, JSON.stringify(sorted(value ?? null))])));
    return [...made].some(([name, value]) => value !== was.get(name) && value === is.get(name))
      || [...was.keys()].some((name) => name.startsWith('block ') && !made.has(name) && !is.has(name));
  }

  /** The site has what `edits` made: from here on that is what was seen, whatever others make of it. */
  has(edits, goal) {
    const now = elementsOf(this.model, goal.page);
    const seen = (id) => now.get(id)?.element;
    for (const edit of edits) {
      const name = PARTS[edit.do]?.(edit);
      if (name) this.parts.set(name, partOf(goal, name));
      else if (edit.do === 'insert') for (const id of byId([edit.block]).keys()) seen(id) && this.elements.set(id, { whole: seen(id) });
      else if (this.elements.get(edit.block)?.isMissing) {
        if (seen(edit.block)) this.elements.set(edit.block, { whole: seen(edit.block) });
      } else if (edit.do !== 'remove') this.each(edit, goal.page, seen, this.elements);
    }
  }

  /** The same, to go back to when something goes wrong halfway. */
  copy() {
    return Object.assign(new Stood(this.model, this.shown, this.version), { parts: new Map(this.parts), elements: new Map(this.elements) });
  }

  /** Somebody has just changed an element that was `element` for them, and is something else by now. */
  pin(element) {
    this.elements.set(element.id, { whole: element, ...this.elements.get(element.id) });
  }

  /** Somebody is about to write in an element that wasn't there for them. */
  miss(id) {
    this.elements.set(id, { isMissing: true });
  }

  /** What was seen of everything that waits to be saved: `edits` on the page `base`, the names of other `parts`, and the elements
   * whose words are `held`. `isMore` when there's something else too, such as half-written code. */
  pinned({ edits, parts, held, isMore, base }) {
    const elements = new Map();
    const seen = (id) => this.element(id);
    for (const edit of edits) this.each(edit, base, seen, elements);
    for (const id of held) this.each({ do: 'replace_text', block: id }, base, seen, elements);
    return { parts: new Map(parts.map((name) => [name, this.part(name)])), elements, isAny: isMore || Boolean(edits.length || parts.length || held.length) };
  }

  /** The screen shows `entry` now, with what waits on top of it. */
  moveTo(entry, version, waiting) {
    const { parts, elements, isAny } = this.pinned(waiting);
    Object.assign(this, { parts, elements, shown: entry });
    // The site finds out from here who did what, so it's the oldest that anything stands on.
    if (!isAny) this.version = version;
  }

  /** What to keep of it in the browser. */
  keep(waiting) {
    const { parts, elements } = this.pinned(waiting);
    return { version: this.version, parts: [...parts], elements: [...elements] };
  }

  /** What another window kept is written on top of this one. Without `parts` and `elements` it had seen all of `base`. */
  bring(stood, base) {
    const { version, parts = partsOf(base), elements = [...elementsOf(this.model, base.page)].map(([id, { element }]) => [id, { whole: element }]) } = stood;
    if (version) this.version = older(version, this.version);
    for (const [name, value] of parts) if (!this.parts.has(name)) this.parts.set(name, value);
    for (const [id, pin] of elements) this.elements.set(id, { ...pin, ...this.elements.get(id) });
  }
}
