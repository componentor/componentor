// What is known about an entry besides its text: its address, what it's under, and its fields. It's the same where an entry is
// written and where one is built. The template is content/details.html.
import { showColor } from '../colors.js';
import { Leads } from '../leads.js';
import { follow, Form, holderOf, ownIn, wordsOf } from './holders.js';
import { toAddress } from './text.js';

const isOwnPart = (name) => name === 'slug' || name === 'parent';

export class Details {
  /** `root` has the fields. `say` gives a text, `labels` has what each field is called, also those that aren't here, and
   * `changed` hears that somebody filled in something. `picture` makes the field for a picture from its element, `where` that for
   * where a template is used, and `media` is what `Form` in `holders.js` says. */
  constructor(root, { say, labels, changed, picture, where, media, stands }) {
    Object.assign(this, { root, say, labels, stands });
    /** What the site doesn't take, with the fields that say so. */
    this.wrong = new Map();
    /** Somebody filled in something, in a field that hears of it by itself. */
    this.told = () => {
      this.follow();
      changed();
    };
    this.form = new Form({
      root, say, media,
      make: (element) => holderOf(element, this.form) ?? { image: picture, where }[element.dataset.kind]?.(element, this) ?? new Field(element),
      changed: this.told,
    });
    this.fields = ownIn(root, '[data-field]').map((element) => this.form.make(element));
    for (const field of this.fields) {
      // It tells by itself, when a line of it is finished.
      if (field.kind === 'where') continue;
      field.element.addEventListener(field.name === 'slug' ? 'change' : 'input', () => {
        field.tidy();
        this.follow();
        changed();
      });
    }
    document.addEventListener('refreshed', () => {
      if (this.stored) this.saved(this.stored);
      this.find();
    });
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
    follow(this.root, (field) => this.at(`field:${field}`)?.now() ?? this.entry?.fields[field]);
    const start = this.root.querySelector('[data-start]');
    const parent = this.fields.find(({ name }) => name === 'parent');
    if (start) start.textContent = parent?.input.selectedOptions[0]?.dataset.address || start.dataset.start;
    this.find();
  }

  /** What it's called without a title: what the first heading says, and for the front page what the site is called. Null when there's
   * neither, and then there's only the site. */
  get instead() {
    return this.root.querySelector('[data-front-at]') ? document.querySelector('title').dataset.site : this.heading || null;
  }

  /** How it can look in a search engine, with what is filled in now. */
  find() {
    this.stands?.(this.instead);
    const found = this.root.querySelector('[data-in-search]');
    if (!found) return;
    const said = (name) => this.at(`field:${name}`)?.now();
    const put = (part, text) => { found.querySelector(`[data-found-${part}]`).textContent = text; };
    put('title', said('search_title')?.trim() || [...new Set([this.title || this.instead, found.dataset.searchSite])].filter(Boolean).join(' · '));
    // The front page is at the address of the site, and says what the site is about.
    const front = this.root.querySelector('[data-front-at]')?.dataset.frontAt;
    put('text', said('search_description')?.trim() || (front && found.dataset.searchAbout) || found.dataset.searchStart || found.dataset.searchNone);
    put('address', front ?? `${this.root.querySelector('[data-start]')?.textContent ?? ''}${this.at('slug')?.now() ?? ''}`);
    this.root.querySelector('[data-found-hidden]').hidden = !said('search_hidden');
  }

  /** The field at a place, as marks and the history call one: `slug`, `parent`, `field:price`, or `field:steps.#k3v9x2m7qa.text`. What is in a
   * row that is folded or gone is found as what it's in. */
  at(place) {
    return this.way(place).at(-1);
  }

  /** Everything that a place goes through, from the outside. */
  way(place) {
    const isField = /^(field|order):/.test(place);
    const [key, ...rest] = isField ? place.slice(6).split('.') : [];
    const field = this.fields.find((one) => (isField ? one.key === key : one.name === place));
    return field ? [field, ...(rest.length ? field.way?.(rest) ?? [] : [])] : [];
  }

  labelOf(place) {
    const way = this.way(place);
    return way.length ? way.map(({ label }) => label).join(', ') : this.labels[place.slice(6)] ?? place.slice(6);
  }

  /** A stored value as people know it. */
  words(value, place = '', what = '') {
    if (value === null || value === undefined || value === '') return '';
    if (what === 'setting:level') return this.say('style-level', { level: value });
    if (typeof value === 'boolean') return this.say(value ? 'value-yes' : 'value-no');
    const field = place ? this.at(place) : null;
    const { element, source } = field ?? {};
    // A row, or what has rows.
    if (field?.list && typeof value === 'object') return field.list.words(value);
    if (field?.words) return field.words(value);
    if (source) return wordsOf(source, value, this.form) || textOf(value);
    if (!element) return textOf(value);
    return [value].flat().map((one) => {
      const option = [...element.querySelectorAll('option')].find((choice) => choice.value === one);
      const box = [...element.querySelectorAll('.check')].find((choice) => choice.value === one);
      return option?.textContent ?? box?.closest('label').textContent.trim() ?? textOf(one);
    }).join(', ');
  }

  /** The site doesn't take a part, or takes it again when there is no `error`. */
  refused(part, error) {
    const isField = /^(field|order) /.test(part);
    let way = this.way(isField ? `field:${part.slice(6)}` : part);
    for (const one of this.wrong.get(part) ?? []) one.error(null);
    this.wrong.delete(part);
    if (!way.length || !error) return;
    // The site counts rows, and says which one it is about.
    const [, ...inside] = isField ? (error.fields?.[0]?.field ?? '').split('.').slice(part.slice(6).split('.').length - 1) : [];
    way = [...way, ...wayTo(way.at(-1), inside)];
    const field = way.findLast((one) => one.error && !one.source);
    const name = error.code === 'taken' ? (error.free ? 'address-taken' : 'address-taken-now')
        : part === 'slug' ? 'address-wrong' : part === 'parent' ? 'not-possible' : field.kind === 'color' ? 'color-wrong' : 'field-wrong';
    // Not where nobody sees it.
    field.element.closest('details')?.setAttribute('open', '');
    field.error(this.say(name, { free: error.free, field: field.label }));
    const rows = way.filter((one) => one.list && one !== field);
    for (const row of rows) row.error(this.say('row-wrong'));
    this.wrong.set(part, [field, ...rows]);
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

  /** What others see where somebody shares it. `picture` is an element, or null, and `heading` the first one on the page. */
  share(title, picture, heading) {
    this.title = title.trim();
    this.heading = heading;
    this.find();
    this.root.querySelector('[data-shared-title]').textContent = this.at('field:search_title')?.now()?.trim() || title || this.instead || document.querySelector('title').dataset.site || this.say('no-title');
    const place = this.root.querySelector('[data-shared]');
    if (place.firstElementChild?.src === picture?.src && place.childElementCount === Number(Boolean(picture))) return;
    if (picture?.alt) picture.alt = '';
    place.replaceChildren(...(picture ? [picture] : []));
  }
}

/** The way from a field to one inside it, where rows are counted. */
function wayTo(field, [name, ...rest]) {
  if (!field || name === undefined) return [];
  const next = /^\d+$/.test(name) ? field.rows?.[Number(name)] : field.inside?.fields.find(({ key }) => key === name);
  return next ? [next, ...wayTo(next, rest)] : [];
}

/** Something to fill in at the side. */
export class Field {
  constructor(element) {
    this.element = element;
    [this.name, this.key] = element.dataset.field.split(' ');
    this.kind = element.dataset.kind;
    this.label = element.dataset.label;
    this.input = element.querySelector('input, select, textarea');
    if (this.kind !== 'link') return;
    this.leads = new Leads(this.input, this.label);
    this.input.after(...this.leads.under);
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
        // Words to find something with aren't an address.
        if (this.leads.isFinding) return this.shown;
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
    if (this.leads?.isFinding) {
      this.shown = value ?? null;
      return;
    }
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
      this.leads.show(input.value);
      this.element.querySelector('[data-words]').value = value?.text ?? '';
    } else if (this.kind === 'moment') input.value = value ? local(new Date(value)) : '';
    else input.value = value ?? '';
    if (this.kind === 'color') showColor(input);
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
