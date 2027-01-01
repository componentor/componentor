// The page that somebody builds. Whatever they do, on the page, in the panel, in the tree or as text, goes through `edit` or
// `write` here, and everybody who shows it hears `changed`. So there's one truth, and one way to change it.

/** Every element of a page, with what it's in. */
function* walk(elements, owner = null) {
  for (const element of elements) {
    yield [element, owner];
    yield* walk(element.slots?.default ?? [], element.id);
  }
}

/** The same page is the same, in whatever order a database keeps what is in it. */
const inOrder = (_, value) => (value && typeof value === 'object' && !Array.isArray(value) ? Object.fromEntries(Object.entries(value).sort(([one], [other]) => (one < other ? -1 : 1))) : value);
export const isSame = (one, other) => JSON.stringify(one, inOrder) === JSON.stringify(other, inOrder);

export class Book extends EventTarget {
  /** `packs` has the elements of the site's plugins. `ask` is the core, `speaks` is the language of whoever works here, `site` has what the page can show of the site it's on, `given` what it can show of its entry and of others, and `refused` hears what couldn't be done. With `noCss`, whoever works here may write none. `parted` hears what of somebody's work isn't where they put
   * it, because others have changed the page meanwhile: see `merged`. `wroteOver` hears which elements somebody changed as they saw them, when
   * others have changed them since. */
  constructor(ask, { page, pictures, language, speaks, packs, site, given, noCss, refused, parted, wroteOver }) {
    super();
    Object.assign(this, { ask, refused, parted, wroteOver });
    this.take(this.ask({ do: 'open', page, pictures, language, speaks, packs, site, given, no_css: noCss }), 'open');
  }

  /** What the core says that the page is now. `by` says where it was changed. */
  take({ page, reminders, undo, redo, wants, unseen, is_text_old: isTextOld }, by) {
    /** The page before this change: what is gone now is there. */
    this.before = { page: this.page, found: this.found };
    Object.assign(this, { page, reminders, wants, unseen, undoes: undo, redoes: redo, isTextOld });
    this.found = new Map();
    this.owners = new Map();
    for (const [element, owner] of walk(page.root)) {
      this.found.set(element.id, element);
      this.owners.set(element.id, owner);
    }
    this.dispatchEvent(new CustomEvent('changed', { detail: { by } }));
  }

  /** What is in the lists that it `wants`. The page is the same, and shows more. */
  give({ given, pictures }) {
    const { wants, unseen } = this.ask({ do: 'give', given, pictures });
    Object.assign(this, { wants, unseen });
    this.dispatchEvent(new CustomEvent('given'));
  }

  find(id) {
    return this.found.get(id) ?? null;
  }

  /** What an element is in: the id of another one, or null for the page. */
  ownerOf(id) {
    return this.owners.get(id) ?? null;
  }

  /** What is in an element, or on the page itself. */
  inside(id) {
    return (id === null ? this.page.root : this.find(id)?.slots?.default) ?? [];
  }

  /** What an element is in, from the page to the element that it's right in. */
  above(id) {
    const owner = this.ownerOf(id);
    return owner ? [...this.above(owner), owner] : [];
  }

  /** The elements before and after it. */
  beside(id) {
    const all = this.inside(this.ownerOf(id)).map((element) => element.id);
    const at = all.indexOf(id);
    return [all[at - 1] ?? null, all[at + 1] ?? null];
  }

  /** Do `edits`. With the same `key` as the one before, both are one step to undo. Gives the ids of what is new, or null when
   * it couldn't be done. Whoever says so themselves asks for it to be `isQuiet`, and `wrong` hears all that there is to say. */
  edit(edits, { key, about = [], pictures, by, isQuiet = false, wrong } = {}) {
    const answer = this.ask({ do: 'edit', edits, key, about, pictures });
    if (answer.error) {
      if (!isQuiet) this.refused(answer.error);
      wrong?.(answer);
      return null;
    }
    this.take(answer, by);
    return answer.inserted;
  }

  /** Give these elements the look of the first element in `text`, as far as they can have it. Whether there was one. */
  wear(blocks, text) {
    const answer = this.ask({ do: 'wear', blocks, text, about: blocks });
    if (answer.error) return false;
    this.take(answer, 'panel');
    return true;
  }

  /** The page as somebody wrote it. Gives the lines of each element, or `{ error, line }`, and then nothing has happened. */
  write(text, key) {
    const answer = this.ask({ do: 'write', text, key });
    if (answer.error) return answer;
    if (answer.over.length) this.wroteOver(answer.over);
    this.take(answer, 'code');
    this.merged(answer, answer.mine);
    return answer;
  }

  /** Put elements of the page `from` back that somebody took away. Whether all of them are there. */
  putBack(from, blocks) {
    const answer = this.ask({ do: 'put_back', from, blocks, about: blocks });
    if (answer.error) return false;
    this.take(answer, 'back');
    return !answer.left_out.length;
  }

  /** Two people's changes were put together. `mine` is the page of the one who works here. */
  merged({ left_out: leftOut = [], elsewhere = [] }, mine) {
    if (leftOut.length || elsewhere.length) this.parted({ mine, leftOut, elsewhere });
  }

  /** Take back the last step, or do it again. Gives what it was about, null when there's nothing, and false when somebody
   * else has changed the same since. */
  turn(what) {
    const answer = this.ask({ do: what });
    this.take(answer, what);
    if (answer.about) return answer.about;
    return answer.clashed ? false : null;
  }

  /** What the site has now. */
  arrived(page, pictures) {
    if (isSame(page, this.page)) {
      // The page is the same, and what somebody wrote the id of can be shown now.
      if (this.unseen.some((id) => pictures?.some((one) => one.id === id))) this.give({ pictures });
      return;
    }
    const answer = this.ask({ do: 'take', page, pictures });
    if (answer.error) this.refused(answer.error);
    else this.take(answer, 'site');
  }
}

/** What the saver has to know about such a page: see `LINES` in `saver.js`. */
export const modelFor = (ask) => {
  const written = new WeakMap();
  const text = (page) => {
    if (!written.has(page)) written.set(page, JSON.stringify(page));
    return written.get(page);
  };
  const same = (one, other) => one === other || text(one) === text(other);
  return {
    from: (content) => content,
    stored: (page) => page,
    same,
    worthSaving: (page) => page,
    isTooLong: () => false,
    finished: (page) => page,
    merge(base, mine, theirs, apart) {
      if (same(mine, base) || same(mine, theirs)) return theirs;
      if (same(theirs, base)) return mine;
      const answer = ask({ do: 'merge', base, mine, theirs });
      if (answer.error) return mine;
      apart?.push({ mine, leftOut: answer.left_out, elsewhere: answer.elsewhere });
      return answer.page;
    },
    plan(from, to, most) {
      if (same(from, to)) return { edits: [], page: from };
      return ask({ do: 'steps', from, to, most });
    },
  };
};
