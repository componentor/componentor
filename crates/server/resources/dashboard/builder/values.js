// Texts, pictures and links that come from the entry, a field of it, or the site (record 0005, decision 25). In a page they are a
// pattern beside the setting, such as `By {entry.author}`. What stands in the setting itself is shown when there's no value.
import { drawing } from './add.js';
import { make, newId } from './controls.js';

const FROM = 'M5 7c0-1.700 3.100-3 7-3s7 1.300 7 3-3.100 3-7 3-7-1.300-7-3ZM5 7v10c0 1.700 3.100 3 7 3s7-1.300 7-3V7M5 12c0 1.700 3.100 3 7 3s7-1.300 7-3';
const LISTS = 'core/entries';
const ROWS = 'core/rows';
const ONE = /^([^{}]*)\{([a-z._0-9-]+)\}([^{}]*)$/;

/** What can be put in a header or anywhere else where there's no entry. */
const isOfSite = (name) => name.startsWith('site.');

/** An element for each value that is used most, to drag right onto the page. */
export const READY = {
  title: { icon: 'M5 5h14M12 5v14M9 19h6', element: { type: 'core/heading', props: { level: 1, text: '' }, style: { from: { text: '{entry.title}' } } } },
  picture: { icon: 'M4 5h16v14H4ZM4 16l5-5 4 4 2-2 5 4M15 9.500h.01', element: { type: 'core/picture', style: { from: { picture: '{entry.picture}' } } } },
  date: { icon: 'M4.500 6h15v14h-15ZM4.500 10.500h15M8.500 3.500V8M15.500 3.500V8', element: { type: 'core/paragraph', props: { text: '' }, style: { from: { text: '{entry.date}' } } } },
  author: { icon: 'M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8ZM5 20c0-3.900 3.100-6 7-6s7 2.100 7 6', element: { type: 'core/paragraph', props: { text: '' }, style: { from: { text: '{entry.author}' } } } },
  start: { icon: 'M4 6h16M4 10.500h16M4 15h9M16 15h.01M19 15h.01', element: { type: 'core/paragraph', props: { text: '' }, style: { from: { text: '{entry.start}' } } } },
};
/** What stands on a tile for a field, by what takes it. */
const TILES = {
  text: 'M5 7h14M5 12h14M5 17h8',
  link: 'M10 14a4 4 0 0 0 5.700 0l3-3A4 4 0 0 0 13 5.300l-1 1M14 10a4 4 0 0 0-5.700 0l-3 3A4 4 0 0 0 11 18.700l1-1',
  picture: READY.picture.icon,
  formatted: 'M4 5h16M4 9h16M4 13h9M4 17h6M15 19l4.500-4.500M17 12.500h3.500V16',
  rows: 'M4 5h3v3H4ZM10.500 6.500H20M4 10.500h3v3H4ZM10.500 12H20M4 16h3v3H4ZM10.500 17.500H20',
};
/** In a list, a title is one of many. */
export const readyIn = (value, holder) => {
  const element = structuredClone(READY[value].element);
  if (value === 'title' && holder === LISTS) element.props.level = 3;
  return element;
};

export class Values {
  /** `part` is what kind of template it is, if it's one. `types` are those of the site, with their fields. */
  constructor({ book, catalog, say, part, type, where = [] }) {
    Object.assign(this, { book, catalog, say, part, type });
    /** The types that a template is for, if it says that. */
    this.only = where.filter(({ does, what }) => does === 'show' && what === 'type').map(({ of }) => of);
  }

  /** The elements around one, from the closest, with itself first if `isIn` it. */
  around(id, isIn = false) {
    if (id === null) return [];
    return [...this.book.above(id), ...(isIn ? [id] : [])].reverse().map((one) => this.book.find(one));
  }

  /** The types whose fields there are at a place: that of a list, those of the template, or that of the page. */
  typesAt(around) {
    const list = around.find(({ type }) => type === LISTS);
    if (!list && !this.hasEntry) return [];
    const only = list ? [list.props?.type ?? 'post'] : this.part ? this.only : [this.type];
    return this.catalog.types.filter(({ value }) => !only.length || only.includes(value));
  }

  /** What there is in a row at a place, in an element that shows each of them. `null` outside of those. */
  rowAt(around) {
    const at = around.findIndex(({ type }) => type === ROWS || type === LISTS);
    if (at < 0 || around[at].type === LISTS) return null;
    const { field } = around[at].props ?? {};
    const outer = around.slice(at + 1);
    const all = field?.startsWith('row.') ? this.rowAt(outer) ?? [] : this.typesAt(outer).flatMap(({ fields }) => fields);
    return all.find(({ name }) => name === field)?.row ?? [];
  }

  /** The fields that go as they are to somewhere inside an element, or to the page itself: `[label, tiles]`. */
  tilesIn(holder) {
    const around = this.around(holder, true);
    const row = this.rowAt(around);
    const tiles = (fields) => fields.filter(({ element }) => element).map((field) => ({ value: field.name, label: this.labelOf(field), icon: TILES[field.as], type: field.element.type }));
    return [
      ...(row ? [[this.say('from-row'), tiles(row)]] : []),
      ...this.typesAt(around).map(({ label, fields }) => [this.say('from-fields', { kind: label }), tiles(fields)]),
    ].filter(([, all]) => all.length);
  }

  /** The element that shows a field, wherever it goes: `holder` is what it's put in. Without one, any that is called so. */
  elementFor(name, holder) {
    if (holder === undefined) return this.find(name)?.element;
    const around = this.around(holder, true);
    const all = name.startsWith('row.') ? this.rowAt(around) ?? [] : this.typesAt(around).flatMap(({ fields }) => fields);
    return all.find((field) => field.name === name)?.element;
  }

  /** What a field can be put in: each element whose place has it, and null for the page itself. Nothing for what isn't a field. */
  holdersOf(name) {
    if (!/^(field|row)\./.test(name)) return undefined;
    return [null, ...this.book.found.keys()].filter((id) => this.elementFor(name, id));
  }

  /** The first with this name in any type. */
  find(name, all = this.catalog.types.flatMap(({ fields }) => fields)) {
    for (const field of all) {
      if (field.name === name) return field;
      const inside = field.row && this.find(name, field.row);
      if (inside) return inside;
    }
    return undefined;
  }

  /** What people call a field, or a part of it. */
  labelOf({ label, part }) {
    if (!label) return this.say(`from-row-${part}`);
    return part ? this.say(`from-part-${part}`, { name: label }) : label;
  }

  /** What a setting for a whole field can be: the lists, or the texts with formatting, that there are at the element's place. */
  wholeFor(id, as) {
    const around = this.around(id);
    const row = this.rowAt(around) ?? [];
    const all = [...row, ...this.typesAt(around).flatMap(({ fields }) => fields)];
    const seen = new Set();
    return all.filter((field) => field.as === as && !seen.has(field.name) && seen.add(field.name)).map((field) => ({ value: field.name, label: this.labelOf(field) }));
  }

  /** Whether there's an entry to take something from at all, on the page itself. */
  get hasEntry() {
    return !this.part || this.part === 'single';
  }

  /** The names that a setting of an element can have here, in groups: `[label, [[name, label]]]`. */
  namesFor(id, { type, values = [] }) {
    const around = this.around(id);
    const list = around.find((one) => one.type === LISTS);
    const hasEntry = Boolean(list) || this.hasEntry;
    const groups = [];
    const as = { image: 'picture', link: 'link' }[type] ?? 'text';
    const fits = (fields) => fields.filter((field) => field.as === as).map((field) => [field.name, this.labelOf(field)]);
    groups.push([this.say('from-row'), fits(this.rowAt(around) ?? [])]);
    if (hasEntry) groups.push([this.say(list ? 'from-each' : this.part ? 'from-entry' : 'from-this'), values.filter((name) => !isOfSite(name)).map((name) => [name, this.nameOf(name)])]);
    groups.push([this.say('from-site'), values.filter(isOfSite).map((name) => [name, this.nameOf(name)])]);
    for (const { label, fields } of this.typesAt(around)) groups.push([this.say('from-fields', { kind: label }), fits(fields)]);
    return groups.filter(([, names]) => names.length);
  }

  /** What people call a value. */
  nameOf(name) {
    if (/^(field|row)\./.test(name)) {
      const field = this.find(name);
      return field ? this.labelOf(field) : name.replace(/^\w+\./, '');
    }
    return this.say(`from-${name.replace('.', '-')}`) || name;
  }

  /** A pattern as people read it: "By Author". */
  words(pattern) {
    return pattern.replace(/\{([^{}]+)\}/g, (_, name) => this.nameOf(name.trim()));
  }

  /** Beside a setting: where it comes from. `control` is what the setting is written in otherwise, and is what is shown when there's
   * no value then. `changed` hears the pattern, or null. Gives the button, what goes before the control, and `show`. */
  beside(id, setting, { changed, label }) {
    const groups = this.namesFor(id, setting);
    if (!groups.length) return null;
    const isText = !['image', 'link'].includes(setting.type);
    const ids = [newId(), newId(), newId()];
    const button = make('button', { type: 'button', className: 'build-back build-value', title: this.say('from'), 'aria-label': `${this.say('from')}: ${label}`, 'aria-expanded': 'false' }, drawing(FROM));
    const choice = make('select', { className: 'input', id: ids[0] }, new Option(this.say('from-nothing'), ''));
    for (const [words, names] of groups) {
      const group = make('optgroup', { label: words });
      group.append(...names.map(([name, says]) => new Option(says, name)));
      choice.append(group);
    }
    const own = new Option('', '-');
    own.hidden = true;
    choice.append(own);
    const [before, after] = [make('input', { className: 'input', id: ids[1], maxLength: 100, autocomplete: 'off' }), make('input', { className: 'input', id: ids[2], maxLength: 100, autocomplete: 'off' })];
    const labelled = (words, element) => make('div', { className: 'field' }, make('label', { className: 'field-label', for: element.id }, this.say(words)), element);
    const around = make('div', { className: 'build-two', hidden: true }, labelled('from-before', before), labelled('from-after', after));
    const otherwise = make('p', { className: 'field-label', hidden: true }, this.say(isText ? 'from-otherwise' : 'from-otherwise-this'));
    const box = make('div', { className: 'build-from-box', hidden: true }, make('div', { className: 'field' }, make('label', { className: 'field-label', for: ids[0] }, this.say('from')), make('span', { className: 'input-icon' }, choice, drawing('m7 10 5 5 5-5'))), around);
    let now = null;
    let isOpen = false;
    const draw = () => {
      box.hidden = !isOpen && !now;
      button.setAttribute('aria-expanded', String(!box.hidden));
      around.hidden = !isText || !now || !ONE.test(now);
      otherwise.hidden = !now;
    };
    const tell = (isDone) => {
      if (choice.value === '-') return;
      changed(choice.value ? `${isText ? before.value : ''}{${choice.value}}${isText ? after.value : ''}` : null, { isDone });
    };
    button.addEventListener('click', () => {
      if (now) return choice.focus();
      isOpen = !isOpen;
      draw();
      if (isOpen) choice.focus();
    });
    choice.addEventListener('change', () => {
      isOpen = Boolean(choice.value);
      tell(true);
    });
    for (const field of [before, after]) {
      field.addEventListener('input', () => tell(false));
      field.addEventListener('blur', () => tell(true));
    }
    return {
      button, before: [box, otherwise],
      show: (pattern) => {
        now = pattern ?? null;
        const [, start, name, end] = ONE.exec(now ?? '') ?? [];
        const isKnown = name && [...choice.options].some(({ value }) => value === name);
        // More than one value, or one that isn't for this place, is written in the code.
        own.text = now ? this.words(now) : '';
        if (document.activeElement !== choice) choice.value = isKnown ? name : now ? '-' : '';
        for (const [field, words = ''] of [[before, start], [after, end]]) if (document.activeElement !== field && field.value !== words) field.value = words;
        draw();
      },
    };
  }
}
