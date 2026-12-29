// Texts, pictures and links that come from the entry, a field of it, or the site (record 0005, decision 25). In a page they are a
// pattern beside the setting, such as `By {entry.author}`. What stands in the setting itself is shown when there's no value.
import { drawing } from './add.js';
import { make, newId } from './controls.js';

const FROM = 'M5 7c0-1.700 3.100-3 7-3s7 1.300 7 3-3.100 3-7 3-7-1.300-7-3ZM5 7v10c0 1.700 3.100 3 7 3s7-1.300 7-3V7M5 12c0 1.700 3.100 3 7 3s7-1.300 7-3';
const LISTS = 'core/entries';
const ONE = /^([^{}]*)\{([a-z._0-9]+)\}([^{}]*)$/;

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
/** In a list, a title is one of many. */
export const readyIn = (value, holder) => {
  const element = structuredClone(READY[value].element);
  if (value === 'title' && holder === LISTS) element.props.level = 3;
  return element;
};

export class Values {
  /** `part` is what kind of template it is, if it's one. `types` are those of the site, with their fields. */
  constructor({ book, catalog, say, part, type }) {
    Object.assign(this, { book, catalog, say, part, type });
  }

  /** Whether there's an entry to take something from at all, on the page itself. */
  get hasEntry() {
    return !this.part || this.part === 'single';
  }

  /** The names that a setting of an element can have here, in groups: `[label, [[name, label]]]`. */
  namesFor(id, { type, values = [] }) {
    const list = [id, ...this.book.above(id)].slice(1).map((one) => this.book.find(one)).find((one) => one.type === LISTS);
    const hasEntry = Boolean(list) || this.hasEntry;
    const groups = [];
    if (hasEntry) groups.push([this.say(list ? 'from-each' : this.part ? 'from-entry' : 'from-this'), values.filter((name) => !isOfSite(name)).map((name) => [name, this.nameOf(name)])]);
    groups.push([this.say('from-site'), values.filter(isOfSite).map((name) => [name, this.nameOf(name)])]);
    if (hasEntry) {
      const as = { image: 'picture', link: 'link' }[type] ?? 'text';
      const only = list ? list.props?.type ?? 'post' : this.part ? null : this.type;
      for (const { value, label, fields } of this.catalog.types) {
        if (only !== null && value !== only) continue;
        const fits = fields.filter((field) => field.as === as);
        groups.push([this.say('from-fields', { kind: label }), fits.map((field) => [`field.${field.name}`, field.label])]);
      }
    }
    return groups.filter(([, names]) => names.length);
  }

  /** What people call a value. */
  nameOf(name) {
    if (name.startsWith('field.')) {
      const field = name.slice(6);
      return this.catalog.types.flatMap(({ fields }) => fields).find((one) => one.name === field)?.label ?? field;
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
