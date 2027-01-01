// The page where someone writes: the text, the tools above it, what is known about it at the side, and saving.
import { at } from './actions.js';
import { reword, toast } from '../media/common.js';
import { pressing } from '../pressing.js';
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
import { Links, Tools } from './tools.js';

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
  'disk-full': ['disk-full-title', 'disk-full-kept', 'try-again'],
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
      stands: (name) => { this.headline.placeholder = name ?? this.headline.dataset.hint; },
      say: (...what) => this.say(...what),
      changed: () => {
        this.changed();
        this.shared();
      },
      picture: (element, details) => new PictureField(element, this, details),
      media: this.pictures.forFields(),
    });
    this.entry = entryFrom(entry);

    Object.assign(this.text, { contentEditable: 'true', role: 'textbox', ariaMultiLine: 'true', tabIndex: 0, spellcheck: true });
    this.surface = new Surface(this.text, {
      say: (name) => this.say(name),
      pictures: this.pictures,
      changed: () => this.changed(),
      looked: () => this.tools?.show(),
      clashed: () => toast(this.say('undo-clashed')),
      shown: () => {
        this.marks?.layout();
        this.pictures.next();
        this.pictures.count();
      },
    });
    this.tools = new Tools({
      bar: this.querySelector('.write-top .tools'),
      surface: this.surface,
      links: new Links(this.querySelector('[data-link]'), (name) => this.say(name)),
      say: (...what) => this.say(...what),
      tell: (name) => this.announce(name),
      more: { picture: () => this.pictures.add() },
    });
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
    this.isBeside = JSON.stringify([entry.status, entry.fields]);
    this.pictures.learn(entry.pictures);
    this.show(this.entry);
    this.reminder = new Reminder(this.querySelector('#reminder'), this.pictures);
    this.marks = new MarksInText(this, marks);
    this.tools.show();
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
      this.pictures.learn(stored.pictures);
      this.show(next);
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

  /** The words of the first heading, which it's called when nobody gives it a title. */
  heading() {
    const words = this.surface.page.lines.filter(({ type }) => type === 'heading').map(({ text }) => oneLine(text).trim());
    return words.find(Boolean);
  }

  /** What people see when someone shares it. A drawing can't be shown there. */
  shared() {
    // The one that was chosen for that, or else the main picture.
    const figures = ['search_picture', 'main_picture'].map((name) => this.details.at(`field:${name}`)?.element.querySelector('[data-picture]'));
    const figure = figures.find((one) => one?.dataset.state === 'placed');
    const isShown = figure && !figure.querySelector('.is-drawing');
    this.details.share(this.headline.value, isShown ? copyOfShot(figure) : null, this.heading());
  }

  /** Change what is on the screen, and leave what the person looks at where it is: the line with the cursor, or else
   * the first that can be seen, or what comes after the text. */
  steady(change) {
    const { surface, text } = this;
    const isSeen = (id) => {
      const { top, bottom } = surface.blockOf(id)?.getBoundingClientRect() ?? {};
      return bottom > 120 && top < innerHeight;
    };
    const at = page.activeElement === text && isSeen(surface.selection.focus.id) ? surface.selection.focus.id : surface.page.lines.find(({ id }) => isSeen(id))?.id;
    const holds = page.activeElement !== text && page.activeElement?.closest('.mark, .write-side, .write-title');
    const after = at ? null : [...this.querySelectorAll('.write-page > .write-top ~ *')].find((one) => one.getBoundingClientRect().bottom > 120);
    steady(change, () => (holds?.isConnected ? holds : surface.blockOf(at) ?? after));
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

  /** Above the entry, so everything below it moves. */
  notice(what) {
    const made = notice(this, what);
    this.rearrange(() => this.querySelector('[data-notices]').append(made));
    return made;
  }

  /** Take away what was said of this kind. */
  unsay(kind) {
    pressing.whenFree(() => {
      const said = this.querySelector(`[data-notice="${kind}"]`);
      if (said) this.steady(() => said.remove());
    });
  }

  /** Put something above the entry, or take it away. What the person looks at stays where it is, and what they are pressing isn't
   * moved before they let go. */
  rearrange(change) {
    pressing.whenFree(() => this.steady(change));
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
    const { problem } = this;
    if (problem && problem.dataset.about !== about) {
      this.problem = null;
      this.rearrange(() => problem.remove());
    }
    if (title && !this.problem) {
      this.problem = this.notice({ title: this.say(title), text: this.say(isKept || state === 'gone' || state === 'may-not' ? text : 'offline-unkept'), kind: 'saving', problem: true });
      Object.assign(this.problem.dataset, { state, about });
      for (const way of ways) this.problem.querySelector('.buttons').append(this.way(way));
    }
    if (state !== 'saved') return;
    const { version, entry } = this.saver;
    this.marks?.settled(version);
    this.leaving?.sayVersion();
    this.details.saved(entry);
    this.beside(entry);
    const isLive = entry.status === 'publish';
    const publish = page.querySelector('[data-publish]');
    if (publish) {
      publish.disabled = isLive && !entry.unpublished_changes;
      reword(publish, this.say(isLive ? 'publish-changes' : 'publish'));
    }
  }

  /** What a plugin has beside the entry says something about its fields. So it's asked again when others are saved. */
  beside({ status, fields }) {
    if (!page.querySelector('[data-live="panel"]')) return;
    const about = JSON.stringify([status, fields]);
    if (this.isBeside !== about) refresh();
    this.isBeside = about;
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
    return () => this.rearrange(() => notice.remove());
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
    this.leaving = new Leaving(this.saver, {
      isDone: () => this.saver.isSaved() && !this.pictures.onTheirWay().length,
      leave: (...what) => this.leave(...what),
    });
  }

  /** Do `go` when everything is on the site. Before publishing, it asks for the descriptions that are missing. For a plugin, which
   * answers with a page of its own, it asks the site for the entry first: without an answer, the person stays here and is told. */
  async leave(go, isPublishing, isForPlugin) {
    // The page would take the files with it.
    if (this.pictures.onTheirWay().length) this.notice({ kind: 'waiting', text: this.say('waiting-for-pictures') });
    const isUploaded = await this.pictures.finish();
    this.unsay('waiting');
    if (!isUploaded) {
      this.announce('picture-not-uploaded');
      return;
    }
    if (isPublishing && !(await this.reminder.ask())) return;
    if (isForPlugin) await this.saver.pull();
    if (await this.saver.flush()) go();
    else (this.querySelector('[aria-invalid="true"]') ?? this.querySelector('[data-notices]')).focus();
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
