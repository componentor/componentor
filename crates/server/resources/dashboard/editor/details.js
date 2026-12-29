// What is known about an entry besides its text: its address, what it's under, and its fields. It's the same where an entry is
// written and where one is built. The template is content/details.html.
import { toAddress } from './text.js';

const isOwnPart = (name) => name === 'slug' || name === 'parent';

export class Details {
  /** `root` has the fields. `say` gives a text, `labels` has what each field is called, also those that aren't here, and
   * `changed` hears that somebody filled in something. `picture` makes the field for a picture from its element, and `where` that for
   * where a template is used. */
  constructor(root, { say, labels, changed, picture, where }) {
    Object.assign(this, { root, say, labels });
    /** Somebody filled in something, in a field that hears of it by itself. */
    this.told = () => {
      this.follow();
      changed();
    };
    this.fields = [...root.querySelectorAll('[data-field]')].map((element) => ({ image: picture, where }[element.dataset.kind]?.(element, this) ?? new Field(element)));
    for (const field of this.fields) {
      // It tells by itself, when a line of it is finished.
      if (field.kind === 'where') continue;
      field.element.addEventListener(field.name === 'slug' ? 'change' : 'input', () => {
        field.tidy();
        this.follow();
        changed();
      });
    }
    document.addEventListener('refreshed', () => this.stored && this.saved(this.stored));
  }

  /** `entry` with what is filled in here. */
  filled(entry) {
    const now = { ...entry, fields: { ...entry.fields } };
    for (const field of this.fields) {
      const value = field.now();
      if (isOwnPart(field.name)) now[field.name] = value;
      else if (value != null || now.fields[field.key] != null) now.fields[field.key] = value;
    }
    return now;
  }

  show(entry) {
    this.entry = entry;
    for (const field of this.fields) field.show(isOwnPart(field.name) ? entry[field.name] : entry.fields[field.key]);
    this.follow();
  }

  /** What follows from the others: fields that only matter for some answers, and the address up to its last part. */
  follow() {
    for (const box of this.root.querySelectorAll('[data-show-when]')) {
      const { field, is } = JSON.parse(box.dataset.showWhen);
      const value = this.at(`field:${field}`)?.now() ?? this.entry?.fields[field] ?? false;
      box.hidden = ![value].flat().some((one) => is.includes(one));
    }
    const start = this.root.querySelector('[data-start]');
    const parent = this.fields.find(({ name }) => name === 'parent');
    if (start) start.textContent = parent?.input.selectedOptions[0]?.dataset.address || start.dataset.start;
    this.find();
  }

  /** How it can look in a search engine, with what is filled in now. */
  find() {
    const found = this.root.querySelector('[data-in-search]');
    if (!found) return;
    const said = (name) => this.at(`field:${name}`)?.now();
    const put = (part, text) => { found.querySelector(`[data-found-${part}]`).textContent = text; };
    put('title', said('search_title')?.trim() || `${this.title || this.say('no-title')} · ${found.dataset.searchSite}`);
    // The front page is at the address of the site, and says what the site is about.
    const front = this.root.querySelector('[data-front-at]')?.dataset.frontAt;
    put('text', said('search_description')?.trim() || (front && found.dataset.searchAbout) || found.dataset.searchStart || found.dataset.searchNone);
    put('address', front ?? `${this.root.querySelector('[data-start]')?.textContent ?? ''}${this.at('slug')?.now() ?? ''}`);
    this.root.querySelector('[data-found-hidden]').hidden = !said('search_hidden');
  }

  /** The field at a place, as marks and the history call one: `slug`, `parent` or `field:price`. */
  at(place) {
    const key = place.startsWith('field:') ? place.slice(6) : null;
    return this.fields.find((field) => (key === null ? field.name === place : field.key === key));
  }

  labelOf(place) {
    return this.at(place)?.label ?? this.labels[place.slice(6)] ?? place.slice(6);
  }

  /** A stored value as people know it. */
  words(value, place = '', what = '') {
    if (value === null || value === undefined || value === '') return '';
    if (what === 'setting:level') return this.say('style-level', { level: value });
    if (typeof value === 'boolean') return this.say(value ? 'value-yes' : 'value-no');
    const field = place && this.at(place);
    if (field?.says) return field.says(value);
    const { element } = field || {};
    if (!element) return textOf(value);
    return [value].flat().map((one) => {
      const option = [...element.querySelectorAll('option')].find((choice) => choice.value === one);
      const box = [...element.querySelectorAll('.check')].find((choice) => choice.value === one);
      return option?.textContent ?? box?.closest('label').textContent.trim() ?? textOf(one);
    }).join(', ');
  }

  /** The site doesn't take a part, or takes it again when there is no `error`. */
  refused(part, error) {
    const field = this.fields.find(({ name, key }) => (part.startsWith('field ') ? key === part.slice(6) : name === part));
    if (!field) return;
    const name = !error ? null
      : error.code === 'taken' ? (error.free ? 'address-taken' : 'address-taken-now')
        : part === 'slug' ? 'address-wrong' : part === 'parent' ? 'not-possible' : 'field-wrong';
    // Not where nobody sees it.
    if (name) field.element.closest('details')?.setAttribute('open', '');
    field.error(name && this.say(name, { free: error.free, field: field.label }));
  }

  /** Where the entry stands, right after it was saved. Until the side is brought up to date, it only knows what the entry was. */
  saved(stored) {
    this.stored = stored;
    this.named(stored.title);
    const found = this.root.querySelector('[data-in-search]');
    if (found) {
      found.dataset.searchStart = stored.start ?? '';
      this.find();
    }
    const { status, unpublished_changes: isChanged } = stored;
    if (status !== 'publish') return;
    const now = isChanged ? 'changed' : 'published';
    const states = [...this.root.querySelectorAll('[data-status]')];
    if (states.some(({ dataset }) => dataset.status === now)) for (const state of states) state.hidden = state.dataset.status !== now;
    for (const discard of document.querySelectorAll('[data-discard]')) discard.hidden = now !== 'changed';
  }

  /** What it's called where the page and the window say it: as it's stored, also when that was just now. */
  named(title) {
    const name = title.trim() || this.say('no-title');
    // The builder has no trail.
    const here = document.querySelector('.crumbs [aria-current="page"]');
    if (here) here.textContent = name;
    const { site } = document.querySelector('title').dataset;
    document.title = site ? `${name} · ${site}` : name;
  }

  /** What others see where somebody shares it. `picture` is an element, or null. */
  share(title, picture) {
    this.title = title.trim();
    this.find();
    this.root.querySelector('[data-shared-title]').textContent = this.at('field:search_title')?.now()?.trim() || title || this.say('no-title');
    const place = this.root.querySelector('[data-shared]');
    if (place.firstElementChild?.src === picture?.src && place.childElementCount === Number(Boolean(picture))) return;
    if (picture?.alt) picture.alt = '';
    place.replaceChildren(...(picture ? [picture] : []));
  }
}

/** Something to fill in at the side. */
export class Field {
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
    const isWriting = this.drawn && JSON.stringify(this.value()) !== this.drawn && this.element.contains(document.activeElement);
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

/** A time for `datetime-local`, which has no time zone. */
const local = (time) => new Date(time - time.getTimezoneOffset() * 60_000).toISOString().slice(0, 16);


/** What a part of an entry says, as text. */
export function textOf(value) {
  if (typeof value !== 'object') return String(value);
  if (Array.isArray(value)) return value.map(textOf).join(', ');
  const said = value.props ?? value;
  const own = said.text ?? value.url ?? [said.description, said.caption].filter(Boolean).join('\n');
  return [own, ...Object.values(value.slots ?? {}).flat().map(textOf)].filter(Boolean).join('\n');
}
