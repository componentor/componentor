// The page where someone writes: the text, the tools above it, what is known about it at the side, and saving.
import {
  at, canIndent, chosen, indent, insertText, isCaret, linkAround, move, outdent, selectedRuns, setLink, setStyle, toggleList, toggleQuote,
} from './actions.js';
import { toast } from '../media/common.js';
import { Leads } from '../leads.js';
import { refresh, steady } from '../refresh.js';
import { Details, Field } from './details.js';
import { copyOfShot } from './dragging.js';
import { Leaving } from './leaving.js';
import { MarksInText } from './marks-in-text.js';
import { notice } from './notices.js';
import { InField, Pictures } from './pictures.js';
import { Reminder } from './reminder.js';
import { entryFrom, Saver } from './saver.js';
import { Surface } from './surface.js';
import { lookAt, toAddress } from './text.js';

const isMac = /Mac|iP(hone|ad|od)/.test(navigator.platform);
const page = document;

/** What a problem with saving is called, what to say about it, and what can be done. */
const PROBLEMS = {
  offline: ['offline-title', 'offline-text', 'try-again'],
  'no-answer': ['not-saved', 'offline-kept', 'try-again'],
  'signed-out': ['stopped-title', 'signed-out-text', 'try-again', 'sign-in'],
  'other-person': ['stopped-title', 'other-person-text', 'sign-in'],
  'may-not': ['stopped-title', 'may-not-text'],
  gone: ['stopped-title', 'gone-text'],
  'in-trash': ['stopped-title', 'in-trash-text', 'try-again'],
  failed: ['not-saved', 'save-failed-text', 'try-again'],
  'too-long': ['not-saved', 'too-long'],
  'too-much': ['not-saved', 'too-much-text', 'try-again'],
};

class Editor extends HTMLElement {
  /** What an AI tool in the browser changes this entry through, as soon as somebody can write here: see `ai/open.js`. */
  isReady = new Promise((done) => { this.ready = done; });

  connectedCallback() {
    const { entry, me, names, labels, marks, texts, uploading } = JSON.parse(this.querySelector('[type="application/json"]').textContent);
    Object.assign(this, { me, names, texts });
    this.headline = this.querySelector('[data-title]');
    this.text = this.querySelector('[data-text]');
    this.pictures = new Pictures(this, uploading);
    this.details = new Details(this, {
      labels,
      say: (...what) => this.say(...what),
      changed: () => {
        this.changed();
        this.shared();
      },
      picture: (element, details) => new PictureField(element, this, details),
    });
    this.entry = entryFrom(entry);

    Object.assign(this.text, { contentEditable: 'true', role: 'textbox', ariaMultiLine: 'true', tabIndex: 0, spellcheck: true });
    this.surface = new Surface(this.text, {
      say: (name) => this.say(name),
      pictures: this.pictures,
      changed: () => this.changed(),
      looked: () => this.showLook(),
      clashed: () => toast(this.say('undo-clashed')),
      shown: () => {
        this.marks?.layout();
        this.pictures.next();
        this.pictures.count();
      },
    });
    this.surface.pressed = (event) => this.pressed(event);
    this.surface.composed = () => {
      this.changed();
      this.isDone?.();
    };
    this.saver = new Saver({
      entry,
      me,
      now: () => this.now(),
      arrived: (next, stored) => this.arrived(next, stored),
      isBusy: () => this.surface.isComposing,
      told: (state, more) => this.told(state, more),
      overwrote: (clash, _page, read) => this.overwrote(clash, read),
      refused: (part, error) => this.details.refused(part, error),
      isWithoutLost: (read) => this.pictures.isWithoutLost(read),
      stranded: (words, letGo) => this.notice({ kind: 'stranded', title: this.say('stranded-title'), text: this.say('stranded-text'), quote: words, closed: letGo }),
    });
    this.pictures.learn(entry.pictures);
    this.show(this.entry);
    this.reminder = new Reminder(this.querySelector('#reminder'), this.pictures);
    this.marks = new MarksInText(this, marks);
    this.showLook();
    this.listen();
    if (isMac) for (const [name, key] of [['mod', '⌘'], ['alt', '⌥']]) for (const place of this.querySelectorAll(`[data-${name}]`)) place.textContent = key;
    this.begin();
  }

  async begin() {
    if (await this.saver.bringBack()) {
      this.notice({ text: this.say('restored-text'), kind: 'restored' });
      this.changed();
    }
    // Whoever begins something new begins with its title.
    if (!this.entry.title && !this.entry.page.lines.length && page.activeElement === page.body) this.headline.focus();
    this.toggleAttribute('data-ready', true);
    this.ready({ saver: this.saver, put: (entry, { pictures }) => this.putByTool(entry, pictures) });
  }

  /** An AI tool in this browser made the entry into this. The text is one step to undo, as what somebody writes themselves. */
  putByTool(entry, pictures) {
    // There's something new to look through, as soon as it's stored.
    this.marks.want();
    this.pictures.learn(pictures);
    this.steady(() => {
      this.surface.put(entry.page);
      this.show(entry);
    });
  }

  say(name, gaps = {}) {
    return Object.entries(gaps).reduce((text, [gap, value]) => text.replaceAll(`{${gap}}`, () => value), this.texts[name]);
  }

  // The entry on the screen.

  now() {
    return this.details.filled({ ...this.entry, title: oneLine(this.headline.value), page: this.surface.page });
  }

  /** What the site answered, with what was written meanwhile. */
  arrived(next, stored) {
    this.steady(() => {
      this.show(next);
      this.pictures.learn(stored.pictures);
    });
    this.stored = stored;
    // Until an input method is done, the text it's in still says what it said.
    return this.surface.isComposing ? new Promise((done) => { this.isDone = done; }) : null;
  }

  show(entry) {
    this.entry = entry;
    // Not the space that was typed last, though the site leaves it out.
    if (oneLine(this.headline.value).trim() !== entry.title.trim()) this.headline.value = entry.title;
    this.surface.show(entry.page);
    this.details.show(entry);
  }

  /** What people see when someone shares it. A drawing can't be shown there. */
  shared() {
    // The one that was chosen for that, or else the main picture.
    const figures = ['search_picture', 'main_picture'].map((name) => this.details.at(`field:${name}`)?.element.querySelector('[data-picture]'));
    const figure = figures.find((one) => one?.dataset.state === 'placed');
    const isShown = figure && !figure.querySelector('.is-drawing');
    this.details.share(this.headline.value, isShown ? copyOfShot(figure) : null);
  }

  /** Change what is on the screen, and leave what the person looks at where it is: the line with the cursor, or else
   * the first that can be seen. */
  steady(change) {
    const { surface, text } = this;
    const isSeen = (id) => {
      const { top, bottom } = surface.blockOf(id)?.getBoundingClientRect() ?? {};
      return bottom > 120 && top < innerHeight;
    };
    const at = page.activeElement === text && isSeen(surface.selection.focus.id) ? surface.selection.focus.id : surface.page.lines.find(({ id }) => isSeen(id))?.id;
    const holds = page.activeElement !== text && page.activeElement?.closest('.mark, .write-side, .write-title');
    steady(change, () => (holds?.isConnected ? holds : surface.blockOf(at)));
  }

  changed() {
    this.saver.changed();
  }

  // What others do.

  /** `news` from the live connection. */
  heard({ name, entry, picture, version, action, by, why }) {
    if (name === 'end' && why === 'signed_out') {
      this.saver.stop('signed-out');
      return;
    }
    // A picture was replaced, or came to the trash or back.
    if (name === 'news' && picture) {
      if (this.pictures.uses(picture)) this.saver.pull();
      return;
    }
    if (name === 'news') {
      if (entry !== this.saver.id) return;
      // Whoever came to the site after this page was opened has a name too.
      if (by?.name) this.names[by.user] = by.name;
      const isMe = by?.kind === 'user' && by.user === this.me;
      // This page did it, and knows, also when a tool did it here.
      if (action === 'edit' && this.saver.made.has(version)) return;
      if (!isMe) this.announceText(this.say('heard-change', { name: this.whoIs(by) }));
      if (!['edit', 'keep'].includes(action)) {
        this.saver.made.clear();
        refresh();
      }
    } else {
      refresh();
    }
    this.marks.want();
    this.saver.pull();
  }

  /** What to call whoever did something: a person, or the tool that they used. */
  whoIs(by) {
    const tool = by?.kind !== 'user' && by?.tool;
    return (tool && (this.names[tool] ?? tool)) || this.names[by?.user] || by?.name || this.say('overwritten-someone');
  }

  /** The box at the side, or above the text, where a mark that isn't in the text goes. */
  boxOf(place) {
    if (place === 'entry' || place === 'title') return this.querySelector(`[data-marks-for="${place}"]`);
    return this.details.at(place)?.element ?? this.querySelector('[data-marks-for="more"]');
  }

  /** What to call a place that isn't an element of the text. */
  labelOf(place) {
    if (place.startsWith('block:') || place === 'entry') return '';
    if (place === 'title') return this.headline.getAttribute('aria-label');
    return this.details.labelOf(place);
  }

  words(...what) {
    return this.details.words(...what);
  }

  notice(what) {
    return notice(this, what);
  }

  // Saving.

  told(state, { isKept = true } = {}) {
    const [title, text, ...ways] = PROBLEMS[state] ?? [];
    const place = page.querySelector('[data-save]');
    // It isn't there while the entry is in the trash.
    if (place) {
      place.textContent = this.say(state === 'offline' ? 'offline-title' : title ? 'not-saved' : state);
      place.dataset.save = state;
    }
    if (state === 'saving') return;
    const about = `${state} ${isKept}`;
    if (this.querySelector('[data-notice="saving"]')?.dataset.about !== about) this.querySelector('[data-notice="saving"]')?.remove();
    if (title && !this.querySelector('[data-notice="saving"]')) {
      const notice = this.notice({ title: this.say(title), text: this.say(isKept || state === 'gone' || state === 'may-not' ? text : 'offline-unkept'), kind: 'saving', problem: true });
      Object.assign(notice.dataset, { state, about });
      for (const way of ways) notice.querySelector('.buttons').append(this.way(way));
    }
    if (state !== 'saved') return;
    const { version, entry } = this.saver;
    this.marks?.settled(version);
    this.leaving?.sayVersion();
    this.details.saved(entry);
    const isLive = entry.status === 'publish';
    const publish = page.querySelector('[data-publish]');
    if (publish) {
      publish.disabled = isLive && !entry.unpublished_changes;
      publish.textContent = this.say(isLive ? 'publish-changes' : 'publish');
    }
  }

  way(name) {
    if (name === 'sign-in') {
      const link = Object.assign(page.createElement('a'), { className: 'button button-line button-small', href: '/dashboard/sign-in', target: '_blank', textContent: this.say(name) });
      return link;
    }
    const button = Object.assign(page.createElement('button'), { className: 'button button-line button-small', type: 'button', textContent: this.say(name) });
    button.addEventListener('click', () => {
      this.text.focus();
      this.saver.again();
    });
    return button;
  }

  /** Someone else had changed the same thing. What they wrote is shown, and it's in the history. */
  overwrote({ theirs, by, what, isUnsaved }, read) {
    const isMine = by?.kind === 'user' && by.user === this.me;
    const isAi = by && by.kind !== 'user';
    const name = this.whoIs(by);
    const notice = this.notice({
      kind: 'overwritten',
      title: this.say('overwritten-title'),
      text: isMine ? this.say('overwritten-own') : this.say(isAi ? 'overwritten-ai' : 'overwritten-text', { name }),
      quote: theirs === null ? this.say('overwritten-removed') : what === 'setting:width' ? this.say(`width-${theirs}`) : this.words(theirs) || this.say('value-empty'),
      // What was never saved isn't in the history.
      link: !isUnsaved,
      closed: read,
    });
    return () => notice.remove();
  }

  // Writing.

  listen() {
    page.addEventListener('live', (event) => {
      event.preventDefault();
      this.heard(event.detail);
    });
    this.headline.addEventListener('input', () => {
      this.changed();
      this.shared();
    });
    this.headline.addEventListener('keydown', (event) => {
      if (event.key !== 'Enter' || event.isComposing) return;
      event.preventDefault();
      this.text.focus();
      this.surface.selection = at(this.surface.page.lines[0].id);
      this.surface.select();
    });
    // Whoever leaves a chosen picture for the text goes where they clicked, and not back to it.
    this.text.addEventListener('focus', () => this.surface.chosenPicture() || this.surface.select());
    for (const button of this.querySelectorAll('[data-do]')) {
      // The text keeps the cursor when a tool is pressed.
      button.addEventListener('pointerdown', (event) => event.preventDefault());
      button.addEventListener('mousedown', (event) => event.preventDefault());
      button.addEventListener('click', () => this.do(button.dataset.do));
    }
    this.styles = this.querySelector('[data-style]');
    this.styles.addEventListener('change', () => {
      this.surface.act(setStyle, Number(this.styles.value));
      this.text.focus();
    });
    this.listenToLink();
    this.leaving = new Leaving(this.saver, {
      isDone: () => this.saver.isSaved() && !this.pictures.onTheirWay().length,
      leave: (go, isPublishing) => this.leave(go, isPublishing),
    });
  }

  /** Do `go` when everything is on the site. Before publishing, it asks for the descriptions that are missing. */
  async leave(go, isPublishing = false) {
    // The page would take the files with it.
    if (this.pictures.onTheirWay().length) this.notice({ kind: 'waiting', text: this.say('waiting-for-pictures') });
    const isUploaded = await this.pictures.finish();
    this.querySelector('[data-notice="waiting"]')?.remove();
    if (!isUploaded) {
      this.announce('picture-not-uploaded');
      return;
    }
    if (isPublishing && !(await this.reminder.ask())) return;
    if (await this.saver.flush()) go();
    else (this.querySelector('[aria-invalid="true"]') ?? this.querySelector('[data-notices]')).focus();
  }

  do(name) {
    const { surface } = this;
    const actions = {
      bold: () => surface.mark('bold'),
      italic: () => surface.mark('italic'),
      link: () => this.openLink(),
      list: () => surface.act(toggleList, false),
      numbers: () => surface.act(toggleList, true),
      quote: () => surface.act(toggleQuote),
      in: () => surface.act(indent),
      out: () => surface.act(outdent),
      up: () => this.move(false),
      down: () => this.move(true),
      picture: () => this.pictures.add(),
      undo: () => surface.undo() && this.announce('undone-step'),
      redo: () => surface.redo() && this.announce('redone-step'),
    };
    actions[name]();
  }

  move(down) {
    const before = this.surface.page;
    this.surface.act(move, down);
    if (before === this.surface.page) return;
    this.announce(down ? 'moved-down' : 'moved-up');
    this.surface.scroll();
  }

  /** Say it to those who don't see it. */
  announce(name) {
    this.announceText(this.say(name));
  }

  announceText(text) {
    const place = this.querySelector('[data-announce]');
    // The same words twice are news too.
    place.textContent = text + (place.textContent.endsWith('\u00a0') ? '' : '\u00a0');
  }

  pressed(event) {
    const { key, altKey, shiftKey } = event;
    if (event.isComposing) return;
    const isMod = isMac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
    let name = null;
    if (isMod && !altKey) {
      const letter = key.toLowerCase();
      name = { b: 'bold', i: 'italic', k: 'link', z: shiftKey ? 'redo' : 'undo', y: isMac ? null : 'redo', ']': 'in', '[': 'out' }[letter];
    } else if (altKey && shiftKey) {
      name = { ArrowUp: 'up', ArrowDown: 'down' }[key];
    }
    if (!name) return;
    event.preventDefault();
    this.do(name);
  }

  /** The tools say how the text at the cursor looks. */
  showLook() {
    const { page: written, selection } = this.surface;
    if (!selection || !this.styles) return;
    const lines = chosen(written, selection);
    const [first] = lines;
    if (!first) return;
    const look = isCaret(selection) ? this.surface.look ?? lookAt(first, selection.focus.offset) : null;
    const runs = look ? [look] : selectedRuns(written, selection);
    const list = first.lists.at(-1);
    const isOn = {
      bold: runs.length > 0 && runs.every((run) => run.bold),
      italic: runs.length > 0 && runs.every((run) => run.italic),
      link: runs.some((run) => run.href),
      list: Boolean(list) && !written.ordered[list],
      numbers: Boolean(list) && written.ordered[list],
      quote: Boolean(first.quote),
    };
    for (const [name, on] of Object.entries(isOn)) this.tool(name).setAttribute('aria-pressed', String(on));
    this.tool('in').hidden = this.tool('out').hidden = !list;
    this.tool('in').disabled = !canIndent(written, selection);
    // There is nothing to write in a picture.
    const isPicture = Boolean(this.surface.chosenPicture());
    this.styles.disabled = isPicture;
    for (const name of Object.keys(isOn)) this.tool(name).disabled = isPicture;
    this.tool('undo').disabled = !this.surface.past.length;
    this.tool('redo').disabled = !this.surface.future.length;
    const level = first.type === 'heading' ? first.level : 0;
    if (![...this.styles.options].some(({ value }) => value === String(level))) {
      const option = new Option(this.say('style-level', { level }), level);
      this.styles.append(option);
    }
    this.styles.value = level;
  }

  tool(name) {
    return this.querySelector(`[data-do="${name}"]`);
  }

  // Links.

  listenToLink() {
    this.dialog = this.querySelector('[data-link]');
    const form = this.dialog.querySelector('form');
    const { address, words } = form.elements;
    this.leads = new Leads(address, this.say('leads-list'));
    address.after(...this.leads.under);
    form.addEventListener('submit', (event) => {
      event.preventDefault();
      const href = toAddress(address.value);
      address.setAttribute('aria-invalid', String(!href));
      form.querySelector('.error').hidden = Boolean(href);
      if (!href) {
        address.focus();
        return;
      }
      this.link(href, words.value.trim() || address.value.trim());
    });
    form.querySelector('[data-close]').addEventListener('click', () => this.dialog.close());
    form.querySelector('[data-unlink]').addEventListener('click', () => this.link(null));
    this.dialog.addEventListener('close', () => this.text.focus());
  }

  openLink() {
    const { surface } = this;
    surface.sync();
    const around = linkAround(surface.page, surface.selection);
    this.linked = isCaret(surface.selection) && around ? around.selection : surface.selection;
    const form = this.dialog.querySelector('form');
    const { address, words } = form.elements;
    address.value = around?.href ?? selectedRuns(surface.page, this.linked).find(({ href }) => href)?.href ?? '';
    address.removeAttribute('aria-invalid');
    words.value = '';
    form.querySelector('.error').hidden = true;
    form.querySelector('[data-words]').hidden = !isCaret(this.linked);
    form.querySelector('[data-unlink]').hidden = !address.value;
    this.dialog.showModal();
    address.select();
    this.leads.show(address.value);
    this.leads.look('');
  }

  link(href, words) {
    this.surface.selection = this.linked;
    this.surface.act(isCaret(this.linked) && href ? (written, selection) => insertText(written, selection, [{ text: words, href }]) : (written, selection) => setLink(written, selection, href));
    this.dialog.close();
  }
}

/** A picture to fill in: the main one, or one at the side. */
class PictureField extends Field {
  constructor(element, editor, details) {
    super(element);
    this.input = element.querySelector('[data-picture]');
    this.place = new InField(this.key, { changed: () => {
      this.draw();
      details.follow();
      editor.changed();
    } });
    this.pictures = editor.pictures;
    this.pictures.places.set(this.input, this.place);
  }

  now() {
    return this.place.value;
  }

  show(value) {
    // What is said about one that is on its way stays.
    if (JSON.stringify(value ?? null) !== JSON.stringify(this.now())) this.place.value = value;
    this.draw();
  }

  draw() {
    this.pictures.draw(this.input, this.place, this.place.settings);
    this.pictures.count();
  }
}

const oneLine = (text) => text.replace(/\s+/g, ' ');

customElements.define('c-editor', Editor);
