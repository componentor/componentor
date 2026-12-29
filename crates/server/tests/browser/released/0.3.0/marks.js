// As it was released in 0.3.0. The test "words that a window of 0.3.0 kept" writes in this editor. Never change it.
// What AI tools changed since a person last kept it, shown on the page, with an answer to each: keep it or undo it.
//
// The marks come from the site, which works them out from the history. Nothing of them is in the text: they lie over it,
// in a layer of their own, and the text only makes room for them. So they can't be typed in, copied or saved.
import { carry } from './text.js';

/** The frame begins this far above the text it's around, and what comes after it this far below. */
const ABOVE = 10;
const BETWEEN = 22;
/** How far the frame is wider than the text. An item has its bullet inside. */
const BESIDE = 14;
const BULLET = 30;

const HIGHLIGHT = 'by-ai';

export class Marks {
  /**
   * `editor` is the page around it, `surface` the text, and `marks` what the site said when the page was made.
   */
  constructor(editor, marks) {
    this.editor = editor;
    this.surface = editor.surface;
    this.layer = editor.querySelector('[data-marks]');
    this.template = editor.querySelector('template[data-mark]');
    this.review = editor.querySelector('[data-review]');
    this.panels = new Map();
    this.undone = [];
    /** How often someone has answered on this page. */
    this.answers = 0;
    this.roomed = new Set();
    this.seen = marks;
    this.resized = new ResizeObserver(() => requestAnimationFrame(() => this.layout()));
    this.resized.observe(this.surface.root);
    this.review.querySelector('[data-undo-all]').addEventListener('click', () => this.answer('undo'));
    this.review.querySelector('[data-keep-all]').addEventListener('click', () => this.answer('keep'));
    this.show();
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
    if ([0, 401, 403, 404, 429].includes(status)) {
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
    (same && panel.place === place ? same : panel?.querySelector('button') ?? this.surface.root).focus({ preventScroll: !panel });
  }

  // Showing.

  draw() {
    const wanted = new Map();
    for (const mark of this.seen.marks) wanted.set(`mark ${mark.place}`, mark);
    for (const undone of this.undone) wanted.set(`undone ${undone.place}`, undone);
    for (const [key, panel] of this.panels) {
      if (wanted.has(key)) continue;
      this.resized.unobserve(panel);
      panel.remove();
      this.panels.delete(key);
    }
    for (const [key, about] of wanted) {
      let panel = this.panels.get(key);
      if (!panel) {
        panel = this.template.content.firstElementChild.cloneNode(true);
        this.panels.set(key, panel);
        this.resized.observe(panel);
      }
      const now = JSON.stringify(about);
      if (panel.about === now) continue;
      panel.about = now;
      panel.place = about.place;
      if (about.did) this.fill(panel, about);
      else this.fillUndone(panel, about);
    }
    // In the order of the page, for the keyboard and for those who hear it.
    const { lines } = this.surface.page;
    const order = new Map(lines.map(({ id }, index) => [id, index]));
    const index = (about) => {
      const { below, above } = this.placeOf(about);
      return below ? order.get(below.id) : above ? -1 : lines.length;
    };
    const inText = [...wanted].filter(([, { place }]) => place.startsWith('block:'));
    inText.sort(([, one], [, other]) => index(one) - index(other)).forEach(([key], at) => {
      const panel = this.panels.get(key);
      if (this.layer.children[at] !== panel) this.layer.insertBefore(panel, this.layer.children[at] ?? null);
    });
    for (const [key, { place }] of wanted) {
      if (place.startsWith('block:')) continue;
      const panel = this.panels.get(key);
      panel.classList.add('mark-below');
      const box = this.editor.boxOf(place);
      if (panel.parentNode !== box) box.append(panel);
    }
    const count = this.seen.marks.length;
    this.review.hidden = !count || (count === 1 && this.seen.marks[0].place === 'entry');
    this.review.querySelector('b').textContent = count ? this.editor.say(count === 1 ? 'review-one' : 'review-many', { count }) : '';
    this.layout();
  }

  /** `Claude: changed the text`. */
  lineOf({ place, by, did }) {
    const { editor } = this;
    const tools = [...new Set(by.map(({ tool }) => tool || editor.say('ai')))].join(', ');
    const isLink = (one) => one.links && (!one.words || (one.words.every(({ what }) => what === 'same') && !this.isUnknown(one)));
    const what = did.map((one) => editor.say(`mark-${one.what.startsWith('setting:') ? 'setting' : ['text', 'value'].includes(one.what) && isLink(one) ? 'link' : one.what}`));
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
    panel.querySelector('[data-by]').textContent = editor.say('mark-by', { name: people });
    const words = panel.querySelector('.words');
    words.replaceChildren(...this.wordsOf(mark));
    // In the text itself, new words are marked where they are.
    const isInText = mark.place.startsWith('block:') && mark.did.every((did) => !did.words?.some(({ what }) => what === 'removed') && did.was === undefined);
    words.classList.toggle('hide', isInText);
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
      if (withheld || (links && !words && what === 'value')) continue;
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

  // Where they are.

  /** The line above an element, for when the element itself is gone. */
  nearOf(place) {
    const { lines } = this.surface.page;
    const id = place.split(':')[1];
    const index = lines.findIndex((line) => isIn(line, id));
    return index < 0 ? this.anchor(this.seen.marks.find((mark) => mark.place === place)?.did[0].at)?.id : lines[index - 1]?.id;
  }

  /** The line that something is after or before, from the place it had in the page. */
  anchor(at = {}) {
    const { lines } = this.surface.page;
    const { after, before, end_of: owner } = at;
    return (after && lines.findLast((line) => isIn(line, after)))
      || (owner && lines.findLast((line) => isIn(line, owner)))
      || (before === undefined && after === undefined ? lines.at(-1) : null);
  }

  /** The line that a panel goes below, and where its frame begins, if it has one. */
  placeOf({ place, did, near }) {
    const { lines } = this.surface.page;
    const [, id] = place.split(':');
    const inside = lines.filter((line) => isIn(line, id));
    if (inside.length) {
      const [own] = inside;
      const isLine = own.id === id;
      return { below: isLine ? own : inside.at(-1), from: did && (isLine ? this.surface.blockOf(id) : this.surface.boxes.get(id)), first: own, depth: isLine ? 0 : 20 - own.lists.indexOf(id) };
    }
    const removed = did?.find(({ what }) => what === 'removed');
    const below = did ? this.anchor(removed?.at) : lines.find((line) => line.id === near);
    // Only the empty line to write in is there.
    const isBlank = lines.length === 1 && !lines[0].text && lines[0].type === 'paragraph';
    return below && !isBlank ? { below } : { above: lines[0] };
  }

  /** Make room in the text, and put every frame and panel where it belongs. */
  layout() {
    if (!this.layer.childElementCount && !this.roomed.size) {
      this.highlight();
      return;
    }
    const { surface, layer } = this;
    const all = [...this.panels].filter(([, panel]) => panel.parentNode === layer).map(([key, panel]) => {
      const about = key.startsWith('mark ') ? this.seen.marks.find(({ place }) => key === `mark ${place}`) : this.undone.find(({ place }) => key === `undone ${place}`);
      return { panel, ...this.placeOf(about) };
    });
    const origin = layer.getBoundingClientRect();
    const phone = matchMedia('(max-width: 40rem)').matches;
    for (const one of all) {
      const beside = phone ? 8 : BESIDE;
      const left = one.from ? one.from.getBoundingClientRect().left - origin.left - (one.first.lists.length && one.from.dataset.block ? BULLET - BESIDE + beside : beside) : -beside;
      // In parts of the text's own width, so that nothing sticks out before this runs again in a narrower window.
      const style = { left: `${left}px`, width: `calc(100% + ${beside - left}px)` };
      if (one.panel.style.left !== style.left || one.panel.style.width !== style.width) Object.assign(one.panel.style, style);
      one.room = one.panel.querySelector('.mark-room');
      one.end = one.panel.querySelector('.mark-end');
    }
    for (const one of all) one.height = one.end.offsetHeight;
    // First the element's own answer, then what was after it, then what is around it.
    all.sort((one, other) => (one.from ? one.depth : 1) - (other.from ? other.depth : 1));
    const rooms = new Map();
    const roomFor = (line) => {
      const element = surface.blockOf(line.id);
      if (!rooms.has(element)) rooms.set(element, { above: 0, below: 0 });
      return rooms.get(element);
    };
    for (const one of all) {
      if (one.above) {
        const room = roomFor(one.above);
        one.up = room.above + BETWEEN + one.height;
        room.above = one.up;
        continue;
      }
      const room = roomFor(one.below);
      if (!one.from) room.below += BETWEEN;
      one.down = room.below;
      room.below += one.height;
      if (one.from) roomFor(one.first).isFramed = true;
    }
    for (const element of this.roomed) if (!rooms.has(element)) element.style.marginTop = element.style.marginBottom = '';
    for (const [element, { above, below, isFramed }] of rooms) {
      const margins = [above || isFramed ? `${above + BETWEEN}px` : '', below ? `${below + BETWEEN}px` : ''];
      if (element.style.marginTop !== margins[0]) [element.style.marginTop] = margins;
      if (element.style.marginBottom !== margins[1]) [, element.style.marginBottom] = margins;
    }
    this.roomed = new Set(rooms.keys());
    // Everything is read before anything is written, so the browser works out the page once.
    const now = layer.getBoundingClientRect();
    for (const one of all) {
      const line = surface.blockOf((one.below ?? one.above).id).getBoundingClientRect();
      if (one.above) one.top = line.top - now.top - one.up;
      else if (one.from) {
        one.top = one.from.getBoundingClientRect().top - now.top - ABOVE;
        one.space = line.bottom - now.top + one.down - one.top;
      } else one.top = line.bottom - now.top + one.down;
    }
    for (const { panel, room, top, space = 0 } of all) {
      panel.style.top = `${top}px`;
      room.style.height = `${space}px`;
      panel.classList.toggle('is-around', space > 0);
    }
    this.highlight();
  }

  /** Mark the words themselves. */
  highlight() {
    if (!globalThis.Highlight) return;
    const lines = new Map(this.surface.page.lines.map((line) => [line.id, line]));
    const ranges = [];
    const add = ({ id }, from, to) => {
      if (from >= to) return;
      const range = document.createRange();
      range.setStart(...this.surface.pointAt({ id, offset: from }));
      range.setEnd(...this.surface.pointAt({ id, offset: to }));
      ranges.push(range);
    };
    for (const { place, did, inside } of this.seen.marks) {
      if (!place.startsWith('block:')) continue;
      const id = place.slice(6);
      if (did.some(({ what }) => what === 'added')) {
        for (const one of [id, ...inside]) {
          const line = lines.get(one);
          if (line) add(line, 0, line.text.length);
        }
      }
      const words = did.find((one) => one.words)?.words.filter(({ what }) => what !== 'removed');
      const line = lines.get(id);
      if (!words || !line) continue;
      // What the person has written since moves the words along.
      const said = words.map(({ text }) => text).join('');
      let at = 0;
      for (const { what, text } of words) {
        if (what === 'added') add(line, carry(said, line.text, at), carry(said, line.text, at + text.length));
        at += text.length;
      }
    }
    if (ranges.length) CSS.highlights.set(HIGHLIGHT, new Highlight(...ranges));
    else CSS.highlights.delete(HIGHLIGHT);
  }
}

/** Whether a line is this element, or in it. */
const isIn = (line, id) => line.id === id || line.quote === id || line.lists.includes(id);
