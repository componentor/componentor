// As it was released in 0.3.0. The test "words that a window of 0.3.0 kept" writes in this editor. Never change it.
// The page where someone writes: the text, the tools above it, what is known about it at the side, and saving.
import {
  at, canIndent, chosen, indent, insertText, isCaret, linkAround, move, outdent, selectedRuns, setLink, setStyle, toggleList, toggleQuote,
} from './actions.js';
import { release } from '../meanwhile.js';
import { refresh, steady } from '../refresh.js';
import { Marks } from './marks.js';
import { copyOfShot } from './dragging.js';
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
  'may-not': ['stopped-title', 'may-not-text'],
  gone: ['stopped-title', 'gone-text'],
  'in-trash': ['stopped-title', 'in-trash-text', 'try-again'],
  failed: ['not-saved', 'save-failed-text', 'try-again'],
  'too-long': ['not-saved', 'too-long'],
  'too-much': ['not-saved', 'too-much-text', 'try-again'],
};

/** Whether every version after `from`, up to `to`, is one of `made`. A version is the number of the entry, and then that of its
 * working copy if it has one: `3` or `3.7`. */
function isOnlyBy(made, from, to) {
  const [[entry, copy = 0], [same, last]] = [from, to].map((version) => version.split('.').map(Number));
  if (last === undefined ? copy : entry !== same) return from === to;
  const [first, end, name] = last === undefined ? [entry, same, (number) => `${number}`] : [copy, last, (number) => `${entry}.${number}`];
  for (let number = first + 1; number <= end; number += 1) if (!made.has(name(number))) return false;
  return true;
}

class Editor extends HTMLElement {
  connectedCallback() {
    const { entry, me, names, labels, marks, texts, uploading } = JSON.parse(this.querySelector('[type="application/json"]').textContent);
    Object.assign(this, { me, names, labels, texts });
    this.headline = this.querySelector('[data-title]');
    this.text = this.querySelector('[data-text]');
    this.pictures = new Pictures(this, uploading);
    this.fields = [...this.querySelectorAll('[data-field]')].map((element) => (element.dataset.kind === 'image' ? new PictureField(element, this) : new Field(element)));
    this.entry = entryFrom(entry);

    Object.assign(this.text, { contentEditable: 'true', role: 'textbox', ariaMultiLine: 'true', tabIndex: 0, spellcheck: true });
    this.surface = new Surface(this.text, {
      unknown: texts['cant-edit-this'],
      pictures: this.pictures,
      changed: () => this.changed(),
      looked: () => this.showLook(),
      shown: () => {
        this.marks?.layout();
        this.pictures.next();
        this.pictures.count();
      },
    });
    this.surface.pressed = (event) => this.pressed(event);
    this.surface.composed = () => this.changed();
    this.saver = new Saver({
      entry,
      me,
      now: () => this.now(),
      arrived: (next, stored) => this.arrived(next, stored),
      isBusy: () => this.surface.isComposing,
      told: (state, more) => this.told(state, more),
      overwrote: (clashes) => this.overwrote(clashes),
      refused: (part, error) => this.refused(part, error),
      isWithoutLost: () => this.pictures.isWithoutLost(),
      restored: (what) => this.restored(what),
    });
    this.pictures.learn(entry.pictures);
    this.show(this.entry);
    this.reminder = new Reminder(this.querySelector('#reminder'), this.pictures);
    this.marks = new Marks(this, marks);
    this.showLook();
    this.listen();
    if (isMac) for (const [name, key] of [['mod', '⌘'], ['alt', '⌥']]) for (const place of this.querySelectorAll(`[data-${name}]`)) place.textContent = key;
    this.begin();
  }

  async begin() {
    if (await this.saver.bringBack()) this.changed();
    // Whoever begins something new begins with its title.
    if (!this.entry.title && !this.entry.page.lines.length && page.activeElement === page.body) this.headline.focus();
    this.toggleAttribute('data-ready', true);
  }

  say(name, gaps = {}) {
    return Object.entries(gaps).reduce((text, [gap, value]) => text.replaceAll(`{${gap}}`, () => value), this.texts[name]);
  }

  // The entry on the screen.

  now() {
    const entry = { ...this.entry, title: oneLine(this.headline.value), page: this.surface.page, fields: { ...this.entry.fields } };
    for (const field of this.fields) {
      const value = field.now();
      if (field.name === 'slug' || field.name === 'parent') entry[field.name] = value;
      else if (value != null || entry.fields[field.key] != null) entry.fields[field.key] = value;
    }
    return entry;
  }

  /** What the site answered, with what was written meanwhile. */
  arrived(next, stored) {
    this.steady(() => {
      this.show(next);
      this.pictures.learn(stored.pictures);
    });
    this.stored = stored;
  }

  show(entry) {
    this.entry = entry;
    // Not the space that was typed last, though the site leaves it out.
    if (oneLine(this.headline.value).trim() !== entry.title.trim()) this.headline.value = entry.title;
    this.surface.show(entry.page);
    for (const field of this.fields) field.show(field.name === 'slug' || field.name === 'parent' ? entry[field.name] : entry.fields[field.key]);
    this.showFields();
  }

  /** What people see when someone shares it. A drawing can't be shown there. */
  shared() {
    const place = this.querySelector('[data-shared]');
    const field = this.fieldAt('field:main_picture');
    this.querySelector('[data-shared-title]').textContent = this.headline.value || this.say('no-title');
    const figure = field?.element.querySelector('[data-picture]');
    const isShown = figure?.dataset.state === 'placed' && !figure.querySelector('.is-drawing');
    const copy = isShown ? copyOfShot(figure) : null;
    if (place.firstElementChild?.src === copy?.src && place.childElementCount === Number(Boolean(copy))) return;
    if (copy?.alt) copy.alt = '';
    place.replaceChildren(...(copy ? [copy] : []));
  }

  /** Fields that only matter for some answers, and the address up to its last part. */
  showFields() {
    const now = this.now();
    for (const box of this.querySelectorAll('[data-show-when]')) {
      const { field, is } = JSON.parse(box.dataset.showWhen);
      const value = now.fields[field] ?? false;
      box.hidden = ![value].flat().some((one) => is.includes(one));
    }
    const start = this.querySelector('[data-start]');
    const parent = this.fields.find(({ name }) => name === 'parent');
    if (start) start.textContent = parent?.input.selectedOptions[0]?.dataset.address || start.dataset.start;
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
      // This page did it, and knows.
      if (isMe && action === 'edit' && this.saver.made.has(version)) return;
      if (!isMe) this.announceText(this.say('heard-change', { name: (by?.kind !== 'user' && by?.tool) || this.names[by?.user] || this.say('overwritten-someone') }));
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

  /** The box at the side, or above the text, where a mark that isn't in the text goes. */
  boxOf(place) {
    if (place === 'entry' || place === 'title') return this.querySelector(`[data-marks-for="${place}"]`);
    return this.fieldAt(place)?.element ?? this.querySelector('[data-marks-for="more"]');
  }

  fieldAt(place) {
    const key = place.startsWith('field:') ? place.slice(6) : null;
    return this.fields.find((field) => (key === null ? field.name === place : field.key === key));
  }

  /** What to call a place that isn't an element of the text. */
  labelOf(place) {
    if (place.startsWith('block:') || place === 'entry') return '';
    if (place === 'title') return this.headline.getAttribute('aria-label');
    return this.fieldAt(place)?.label ?? this.labels[place.slice(6)] ?? place.slice(6);
  }

  /** A stored value as people know it. */
  words(value, place = '', what = '') {
    if (value === null || value === undefined || value === '') return '';
    if (what === 'setting:level') return this.say('style-level', { level: value });
    if (typeof value === 'boolean') return this.say(value ? 'value-yes' : 'value-no');
    const { element } = (place && this.fieldAt(place)) || {};
    if (!element) return textOf(value);
    return [value].flat().map((one) => {
      const option = [...element.querySelectorAll('option')].find((choice) => choice.value === one);
      const box = [...element.querySelectorAll('.check')].find((choice) => choice.value === one);
      return option?.textContent ?? box?.closest('label').textContent.trim() ?? textOf(one);
    }).join(', ');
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
    this.querySelector('[data-notice="saving"]')?.dataset.state !== state && this.querySelector('[data-notice="saving"]')?.remove();
    if (title && !this.querySelector('[data-notice="saving"]')) {
      const notice = this.notice({ title: this.say(title), text: this.say(isKept || state === 'gone' || state === 'may-not' ? text : 'offline-unkept'), kind: 'saving', problem: true });
      notice.dataset.state = state;
      for (const way of ways) notice.querySelector('.buttons').append(this.way(way));
    }
    if (state !== 'saved') return;
    const { version, entry } = this.saver;
    this.marks?.settled(version);
    this.sayVersion();
    const isLive = entry.status === 'publish';
    const publish = page.querySelector('[data-publish]');
    if (publish) {
      publish.disabled = isLive && !entry.unpublished_changes;
      publish.textContent = this.say(isLive ? 'publish-changes' : 'publish');
    }
    if (!isLive) return;
    const now = entry.unpublished_changes ? 'changed' : 'published';
    // Until the side is brought up to date, it only knows what the entry was.
    const states = [...this.querySelectorAll('[data-status]')];
    if (states.some(({ dataset }) => dataset.status === now)) for (const status of states) status.hidden = status.dataset.status !== now;
    for (const discard of page.querySelectorAll('[data-discard]')) discard.hidden = now !== 'changed';
  }

  /** Tell the buttons which version they are about. A question that is open was asked about what was there then: it only
   * goes along with what this page itself has saved since. */
  sayVersion() {
    const { version, made } = this.saver;
    for (const input of page.querySelectorAll('[data-version]')) {
      if (!input.closest('dialog[open], form[data-answered]') || isOnlyBy(made, input.value, version)) input.value = version;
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

  /** Tell someone something above the text, until it's no longer true or they have read it. */
  notice({ title, text, quote, link, kind, problem = false }) {
    const notice = this.querySelector('template[data-notice-line]').content.firstElementChild.cloneNode(true);
    notice.dataset.notice = kind;
    notice.classList.toggle('notice-danger', problem);
    notice.querySelector('b').textContent = title ?? '';
    notice.querySelector('p').textContent = text;
    const said = notice.querySelector('blockquote');
    if (quote === undefined) said.remove();
    else said.textContent = quote;
    const history = notice.querySelector('a');
    if (!link) history.remove();
    const close = notice.querySelector('button');
    if (problem) close.remove();
    else close.addEventListener('click', () => notice.remove());
    this.querySelector('[data-notices]').append(notice);
    return notice;
  }

  /** Someone else had changed the same thing. What they wrote is shown, and it's in the history. */
  overwrote(clashes) {
    for (const { theirs, by, what, isUnsaved } of clashes) {
      const isMine = by?.kind === 'user' && by.user === this.me;
      const isAi = by && by.kind !== 'user';
      const name = (isAi ? by.tool : this.names[by?.user]) || this.say('overwritten-someone');
      this.notice({
        kind: 'overwritten',
        title: this.say('overwritten-title'),
        text: isMine ? this.say('overwritten-own') : this.say(isAi ? 'overwritten-ai' : 'overwritten-text', { name }),
        quote: theirs === null ? this.say('overwritten-removed') : what === 'setting:width' ? this.say(`width-${theirs}`) : this.words(theirs) || this.say('value-empty'),
        // What was never saved isn't in the history.
        link: !isUnsaved,
      });
    }
  }

  /** What closed windows had kept is back, or some of it has to wait. */
  restored({ isBack, isMore }) {
    this.querySelector('[data-notice="restored"]')?.remove();
    const texts = [isBack && 'restored-text', isMore && 'restored-more'].filter(Boolean);
    if (texts.length) this.notice({ text: texts.map((name) => this.say(name)).join(' '), kind: 'restored' });
  }

  refused(part, error) {
    const field = this.fields.find(({ name, key }) => (part.startsWith('field ') ? key === part.slice(6) : name === part));
    if (!field) return;
    const name = !error ? null
      : error.code === 'taken' ? (error.free ? 'address-taken' : 'address-taken-now')
        : part === 'slug' ? 'address-wrong' : part === 'parent' ? 'not-possible' : 'field-wrong';
    field.error(name && this.say(name, { free: error.free, field: field.label }));
  }

  // Writing.

  listen() {
    page.addEventListener('close', () => this.sayVersion(), { capture: true });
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
    for (const field of this.fields) {
      field.element.addEventListener(field.name === 'slug' ? 'change' : 'input', () => {
        field.tidy();
        this.showFields();
        this.changed();
      });
    }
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
    // Everything that leaves this page waits until it's saved.
    page.addEventListener('click', (event) => {
      const link = event.target.closest?.('a[data-after-save]');
      if (!link || event.metaKey || event.ctrlKey || event.shiftKey || (this.saver.isSaved() && !this.pictures.onTheirWay().length)) return;
      event.preventDefault();
      this.leave(() => location.assign(link.href));
    });
    page.addEventListener('submit', (event) => {
      const form = event.target.closest('form[data-after-save]');
      if (!form) return;
      event.preventDefault();
      const { submitter } = event;
      // From here on it's about what the person saw, whatever others do until it's sent.
      form.dataset.answered = '';
      submitter?.closest('dialog')?.close();
      let isGone = false;
      this.leave(() => {
        isGone = true;
        form.action = submitter?.getAttribute('formaction') ?? form.action;
        form.submit();
      }, submitter?.matches('[data-publish]')).finally(() => {
        if (isGone) return;
        delete form.dataset.answered;
        release(form);
        this.sayVersion();
      });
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
  }

  link(href, words) {
    this.surface.selection = this.linked;
    this.surface.act(isCaret(this.linked) && href ? (written, selection) => insertText(written, selection, [{ text: words, href }]) : (written, selection) => setLink(written, selection, href));
    this.dialog.close();
  }
}

/** Something to fill in at the side. */
class Field {
  constructor(element) {
    this.element = element;
    [this.name, this.key] = element.dataset.field.split(' ');
    this.kind = element.dataset.kind;
    this.label = element.dataset.label;
    this.input = element.querySelector('input, select, textarea');
  }

  value() {
    const { input } = this;
    const text = input.value;
    switch (this.kind) {
      case 'slug': return text;
      case 'yes': return input.checked;
      case 'number': return text === '' ? null : Number(text);
      case 'moment': return text === '' ? null : new Date(text).toISOString().replace(/\.\d+Z$/, 'Z');
      case 'color': return text === '' ? null : text;
      case 'several': {
        const values = [...this.element.querySelectorAll('input:checked')].map(({ value }) => value);
        return values.length ? values : null;
      }
      case 'link': {
        if (!text.trim()) return null;
        const words = this.element.querySelector('[data-words]').value.trim();
        const link = { url: toAddress(text) ?? text.trim() };
        if (words) link.text = words;
        if (this.shown?.new_tab) link.new_tab = true;
        return link;
      }
      default: return text === '' ? null : text;
    }
  }

  /** What is filled in. It's the stored value itself until someone changes it, also when that says more than the
   * part can show, such as seconds. */
  now() {
    const value = this.value();
    return JSON.stringify(value) === this.drawn ? this.shown : value;
  }

  show(value) {
    // Not under the hands of someone who is writing in it, when only space at the end differs.
    const isWriting = this.drawn && JSON.stringify(this.value()) !== this.drawn && this.element.contains(page.activeElement);
    if (isWriting && typeof value === 'string' && value.trim() === this.input.value.trim()) return;
    this.draw(value);
    this.shown = value ?? (this.kind === 'slug' ? '' : this.kind === 'yes' ? value : null);
    this.drawn = JSON.stringify(this.value());
  }

  draw(value) {
    const { input } = this;
    if (this.kind === 'yes') input.checked = Boolean(value);
    else if (this.kind === 'several') for (const box of this.element.querySelectorAll('input')) box.checked = [value].flat().includes(box.value);
    else if (this.kind === 'link') {
      input.value = value?.url ?? '';
      this.element.querySelector('[data-words]').value = value?.text ?? '';
    } else if (this.kind === 'moment') input.value = value ? local(new Date(value)) : '';
    else input.value = value ?? '';
  }

  /** An address as someone types it, made into one that works. */
  tidy() {
    if (this.kind !== 'slug') return;
    this.input.value = this.input.value.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, '-').replace(/^-+|-+$/g, '').slice(0, 200);
  }

  error(text) {
    this.input.setAttribute('aria-invalid', String(Boolean(text)));
    const place = this.element.querySelector('.error');
    place.hidden = !text;
    place.querySelector('span').textContent = text ?? '';
  }
}

/** A picture to fill in: the main one, or one at the side. */
class PictureField extends Field {
  constructor(element, editor) {
    super(element);
    this.input = element.querySelector('[data-picture]');
    this.place = new InField(this.key, { changed: () => {
      this.draw();
      editor.showFields();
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

/** A time for `datetime-local`, which has no time zone. */
const local = (time) => new Date(time - time.getTimezoneOffset() * 60_000).toISOString().slice(0, 16);

/** What a part of an entry says, as text. */
function textOf(value) {
  if (typeof value !== 'object') return String(value);
  if (Array.isArray(value)) return value.map(textOf).join(', ');
  const said = value.props ?? value;
  const own = said.text ?? value.url ?? [said.description, said.caption].filter(Boolean).join('\n');
  return [own, ...Object.values(value.slots ?? {}).flat().map(textOf)].filter(Boolean).join('\n');
}

customElements.define('c-editor', Editor);
