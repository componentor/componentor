// What AI tools changed since a person last kept it, with an answer to each: keep it or undo it. The marks come from the site,
// which works them out from the history. Where they are shown is another matter: see `marks-in-text.js`, and `ai.js` of the
// builder.
export class Marks {
  /** `editor` is the page around it, and `marks` is what the site said when the page was made. `layer` is where they are. */
  constructor(editor, marks, layer = editor.querySelector('[data-marks]')) {
    this.editor = editor;
    this.layer = layer;
    this.template = editor.querySelector('template[data-mark]');
    this.review = editor.querySelector('[data-review]');
    this.panels = new Map();
    this.undone = [];
    /** How often someone has answered on this page. */
    this.answers = 0;
    this.seen = marks;
    this.review.querySelector('[data-undo-all]').addEventListener('click', () => this.answer('undo'));
    this.review.querySelector('[data-keep-all]').addEventListener('click', () => this.answer('keep'));
  }

  // What is up to where they are shown.

  /** Put the panels where they belong. `wanted` has what each is about, by its key. */
  arrange() {}

  /** What to remember about a place, to show there that it was undone. */
  nearOf() {
    return null;
  }

  /** Whether the words of a mark are seen where they stand, so that the panel only says what was done. */
  isInText() {
    return false;
  }

  /** Whether somebody here knows what a choice of the look is. A token says nothing to anyone but the builder. */
  get knowsLooks() {
    return false;
  }

  /** Where the keyboard goes when there's nothing left to answer. */
  get home() {
    return this.layer;
  }

  // Getting them.

  /** They may be others now. They are read when everything on the screen is saved. */
  want() {
    this.isWanted = true;
  }

  /** Everything is saved, as `version`. What someone writes in a marked text changes its marks too. */
  settled(version) {
    if (this.isWanted || (this.seen.marks.length && this.seen.version !== version)) this.read();
  }

  async read() {
    this.isWanted = true;
    if (this.reading) return;
    this.reading = true;
    while (this.isWanted) {
      // Marks from the middle of an answer don't fit what is on the screen.
      while (this.answering) await this.answering.catch(() => {});
      this.isWanted = false;
      const { answers } = this;
      const { status, body } = await this.editor.saver.send('GET', this.address('marks'));
      // Someone has answered meanwhile, so these may be from before that.
      if (answers !== this.answers) this.isWanted = true;
      else if (status === 200) this.take(body);
      else {
        // The next time that everything is saved, they are asked for again.
        this.isWanted = true;
        break;
      }
    }
    this.reading = false;
  }

  take(marks) {
    const before = new Set(this.seen.marks.map(({ place }) => place));
    const isNew = marks.marks.some(({ place }) => !before.has(place));
    this.seen = marks;
    // What was taken back and is changed again has a new mark.
    this.undone = this.undone.filter(({ place }) => !marks.marks.some((mark) => mark.place === place));
    this.editor.steady(() => this.show());
    if (isNew) this.editor.announceText(this.review.querySelector('b').textContent || this.lineOf(marks.marks[0]));
  }

  address(what) {
    return `/api/v1/entries/${this.editor.saver.id}/${what}`;
  }

  // Answering.

  /** Do `act` when what was asked for before is done. */
  alone(act) {
    const before = this.answering;
    this.answers += 1;
    const answering = (async () => {
      await before?.catch(() => {});
      this.layer.toggleAttribute('data-busy', true);
      try {
        await act();
      } finally {
        if (this.answering === answering) {
          this.answering = null;
          this.layer.removeAttribute('data-busy');
        }
      }
    })();
    this.answering = answering;
    return answering;
  }

  /** Keep or undo what is in one place, or everywhere, as it is on the screen now. It can wait for the answer before it,
   * and the site doesn't take it for anything that a tool does meanwhile. */
  answer(what, place = null) {
    const { editor, seen } = this;
    this.alone(async () => {
      // The answer before it was about the same.
      if (!this.seen.marks.some((mark) => !place || mark.place === place)) return;
      if (!(await editor.saver.flush())) return;
      const near = place && this.nearOf(place);
      const { status, body } = await this.send(`marks/${what}`, { version: seen.version, places: place && [place] });
      if (status !== 200) {
        this.refused(status, body);
        return;
      }
      if (what === 'keep') {
        this.take(body);
        editor.announce('kept');
        return;
      }
      if (body.change) {
        if (place) this.undone.push({ place, near, change: body.change });
        else this.undoneAll(body.change);
        editor.announce('undone-by-you');
      }
      this.seen = { ...this.seen, marks: this.seen.marks.filter((mark) => place && mark.place !== place) };
      editor.steady(() => this.show());
      this.want();
      await editor.saver.pull();
    });
  }

  /** Someone else may be writing at the same moment. Then nothing is done, and it can be tried again at once. */
  async send(where, json) {
    for (let tries = 0; ; tries += 1) {
      const answer = await this.editor.saver.send('POST', this.address(where), json);
      if (answer.body?.error?.code !== 'busy' || tries >= 5) return answer;
    }
  }

  /** It says which change it is about, so it can wait for its turn. */
  redo(undone) {
    if (undone.isAsked) return;
    undone.isAsked = true;
    this.alone(async () => {
      try {
        if (!(await this.editor.saver.flush())) return;
        const { status, body } = await this.send('undo', { change: undone.change });
        if (status !== 200) {
          this.refused(status, body);
          return;
        }
        this.close(undone);
        this.editor.announce('redone-step');
        this.want();
        await this.editor.saver.pull();
      } finally {
        undone.isAsked = false;
      }
    });
  }

  close(undone) {
    this.undone = this.undone.filter((one) => one !== undone);
    this.editor.steady(() => this.show());
  }

  undoneAll(change) {
    this.undone = [];
    this.editor.querySelector('[data-notice="undone"]')?.remove();
    const notice = this.editor.notice({ kind: 'undone', text: this.editor.say('undone-by-you') });
    const button = this.button('redo', () => {
      notice.remove();
      this.redo({ change });
    });
    notice.querySelector('.buttons').prepend(button);
    button.focus();
  }

  refused(status, body) {
    const { editor } = this;
    if ([0, 401, 403, 404, 429, 507].includes(status)) {
      editor.saver.stop(status, body);
      return;
    }
    // Someone changed the same thing since. Nothing was done, and what is there now is shown.
    const [clash] = body?.error?.clashes ?? [];
    editor.querySelector('[data-notice="clash"]')?.remove();
    editor.notice({
      kind: 'clash',
      title: editor.say(status === 409 ? 'mark-clash-title' : 'not-saved'),
      text: editor.say(status === 409 ? 'mark-clash-text' : 'save-failed-text'),
      quote: clash?.theirs == null ? undefined : editor.words(clash.theirs),
      link: status === 409,
    });
    this.want();
    editor.saver.pull();
  }

  /** Show them. Whoever answers with the keyboard stays on the same button, or goes on to the next. */
  show() {
    const { activeElement } = document;
    const all = [...this.editor.querySelectorAll('.mark')];
    const index = all.findIndex((panel) => panel.contains(activeElement));
    const place = all[index]?.place;
    const isHere = index >= 0 || this.review.contains(activeElement);
    this.draw();
    if (!isHere || (activeElement.isConnected && activeElement.checkVisibility())) return;
    const panel = this.panels.get(`mark ${place}`) ?? this.panels.get(`undone ${place}`) ?? [...this.editor.querySelectorAll('.mark')][index] ?? this.panels.values().next().value;
    const same = panel?.querySelector(`[data-answer="${activeElement.dataset.answer}"]`);
    (same && panel.place === place ? same : panel?.querySelector('button') ?? this.home).focus({ preventScroll: !panel });
  }

  // Showing.

  draw() {
    const wanted = new Map();
    for (const mark of this.seen.marks) wanted.set(`mark ${mark.place}`, mark);
    for (const undone of this.undone) wanted.set(`undone ${undone.place}`, undone);
    for (const [key, panel] of this.panels) {
      if (wanted.has(key)) continue;
      panel.remove();
      this.panels.delete(key);
    }
    for (const [key, about] of wanted) {
      let panel = this.panels.get(key);
      if (!panel) {
        panel = this.template.content.firstElementChild.cloneNode(true);
        this.panels.set(key, panel);
      }
      const now = JSON.stringify(about);
      if (panel.about === now) continue;
      panel.about = now;
      panel.place = about.place;
      if (about.did) this.fill(panel, about);
      else this.fillUndone(panel, about);
    }
    this.arrange(wanted);
    const count = this.seen.marks.length;
    this.review.hidden = !count || (count === 1 && this.seen.marks[0].place === 'entry');
    this.review.querySelector('b').textContent = count ? this.editor.say(count === 1 ? 'review-one' : 'review-many', { count }) : '';
  }

  /** `Claude: changed the text`. */
  lineOf({ place, by, did }) {
    const { editor } = this;
    const tools = [...new Set(by.map(({ tool }) => (editor.names[tool] ?? tool) || editor.say('ai')))].join(', ');
    const isLink = (one) => one.links && (!one.words || (one.words.every(({ what }) => what === 'same') && !this.isUnknown(one)));
    const what = did.map((one) => editor.say(`mark-${/^(setting|style):/.test(one.what) ? 'setting' : ['text', 'value'].includes(one.what) && isLink(one) ? 'link' : one.what}`));
    const line = `${tools}: ${[...new Set(what)].join(', ')}`;
    const label = editor.labelOf(place);
    return label ? `${label}. ${line}` : line;
  }

  fill(panel, mark) {
    const { editor } = this;
    const people = [...new Set(mark.by.map(({ user }) => editor.names[user] || editor.say('overwritten-someone')))].join(', ');
    const line = this.lineOf(mark);
    panel.setAttribute('aria-label', line);
    panel.querySelector('[data-did]').textContent = line;
    panel.querySelector('[data-by]').textContent = editor.say(mark.by.every(({ tool }) => tool in editor.names) ? 'mark-by-in-browser' : 'mark-by', { name: people });
    const words = panel.querySelector('.words');
    words.replaceChildren(...this.wordsOf(mark));
    words.classList.toggle('hide', this.isInText(mark));
    panel.querySelector('.mark-links').replaceChildren(...mark.did.flatMap(({ links = [] }) => links).map((link) => this.linkOf(link)));
    const buttons = panel.querySelector('.buttons');
    buttons.replaceChildren(
      this.button('undo', () => this.answer('undo', mark.place), line),
      this.button('keep', () => this.answer('keep', mark.place), line),
    );
  }

  fillUndone(panel, undone) {
    const { editor } = this;
    panel.classList.add('is-undone');
    panel.setAttribute('aria-label', editor.say('undone-by-you'));
    panel.querySelector('[data-did]').textContent = editor.say('undone-by-you');
    panel.querySelector('.buttons').replaceChildren(
      this.button('redo', () => this.redo(undone)),
      this.button('close', () => this.close(undone)),
    );
  }

  button(name, does, about) {
    const button = Object.assign(document.createElement('button'), { className: 'button button-line button-small', type: 'button', textContent: this.editor.say(name) });
    button.dataset.answer = name;
    if (about) button.setAttribute('aria-label', `${button.textContent}. ${about}`);
    button.addEventListener('click', does);
    return button;
  }

  /** Where a link went and where it goes, as text. The website stands out: the rest can be made to look like another one. */
  linkOf({ text, shown }) {
    const { editor } = this;
    const item = document.createElement('li');
    const on = Object.assign(document.createElement('bdi'), { textContent: `“${text}”` });
    item.append(...(text ? [editor.say('link-on'), ' ', on] : [editor.say('format-link')]), ': ');
    for (const [side, tag] of [['was', 'del'], ['now', 'ins']]) {
      const to = shown[side];
      const node = document.createElement(tag);
      if (to) {
        const address = Object.assign(document.createElement('span'), { className: 'link-address', dir: 'ltr' });
        address.append(to.before, Object.assign(document.createElement('b'), { textContent: to.host }), to.after);
        node.append(address, to.goes_to ? ` ${editor.say('link-goes-to', { host: to.goes_to })}` : '');
      } else if (side === 'now') node.append(editor.say('link-none'));
      if (node.childNodes.length) item.append(node, ' ');
    }
    return item;
  }

  /** Whether a text was changed and nobody knows who wrote which words, so that no word says that it's new or gone. */
  isUnknown({ was, now, words }) {
    return Boolean(words?.every(({ what }) => what === 'same')) && this.editor.words(was) !== this.editor.words(now);
  }

  /** All of a text, in a box of its own that a long one is scrolled in. */
  wholeOf(name, text) {
    const box = Object.assign(document.createElement('span'), { className: 'words-whole', tabIndex: 0 });
    box.setAttribute('role', 'group');
    box.setAttribute('aria-label', this.editor.say(name));
    box.append(text);
    return box;
  }

  /** What was there and what is there now: new words in `ins`, and old ones in `del`. */
  wordsOf({ place, did }) {
    const { editor } = this;
    const nodes = [];
    const add = (tag, text) => {
      if (!text) return;
      const node = tag ? document.createElement(tag) : null;
      if (node) node.textContent = text;
      nodes.push(node ?? text);
    };
    for (const one of did) {
      const { what, was, now, words, links, withheld } = one;
      // A field that is a link is shown as one.
      if (withheld || (what.startsWith('style:') && !this.knowsLooks) || (links && !words && what === 'value')) continue;
      if (nodes.length) nodes.push(document.createElement('br'));
      if (this.isUnknown(one)) {
        const gone = Object.assign(document.createElement('del'), { textContent: editor.words(was) });
        if (gone.textContent) nodes.push(this.wholeOf('was', gone));
        if (editor.words(now)) nodes.push(this.wholeOf('is-now', editor.words(now)));
      } else if (words) for (const word of words) add({ added: 'ins', removed: 'del' }[word.what], word.text);
      else if (what === 'removed') add('del', editor.words(was));
      else if (was !== undefined || now !== undefined) {
        add('del', editor.words(was, place, what));
        if (nodes.at(-1)?.nodeName === 'DEL') nodes.push(' ');
        add('ins', editor.words(now, place, what));
      }
    }
    return nodes;
  }

}
