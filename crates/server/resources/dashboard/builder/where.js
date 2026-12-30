// Where a template is used: a few places that it's on, or not on (record 0005, decision 23). It's a field of the template as any
// other, so it's saved and published with the rest.
import { Field } from '../editor/details.js';
import { api } from '../media/api.js';
import { drawing } from './add.js';
import { make, newId } from './controls.js';

const MOST = 8;
const isDone = ({ what, of }) => Boolean(what && (of || !['entry', 'type', 'language'].includes(what)));

export class WhereField extends Field {
  /** `part` is what kind of template it is. `places` has the languages and what the entries in the rules are called, and `types` the
   * types of the site. `changed` hears what somebody did here. */
  constructor(element, { say, changed, part, types, places }) {
    super(element);
    Object.assign(this, { say, changed, part, types, languages: places.languages, titles: new Map(Object.entries(places.entries)), rows: [] });
    this.list = element.querySelector('[data-rules]');
    this.everywhere = element.querySelector('[data-everywhere]');
    this.input = element.querySelector('[data-add-rule]');
    this.input.addEventListener('click', () => {
      this.rows.push({ does: 'show', what: this.choices()[0][0].split(':')[0], of: this.choices()[0][0].split(':')[1] });
      this.build();
      this.changed();
      this.list.lastElementChild.querySelector('select').focus();
    });
  }

  /** The places that there are for this kind of template. */
  choices() {
    const { say, part, types, languages } = this;
    const isAround = ['header', 'footer'].includes(part);
    const hasEntries = isAround || part === 'single';
    return [
      ...(hasEntries ? types.map(({ value, label }) => [`type:${value}`, label]) : []),
      ...(hasEntries ? [['entry', say('where-one')]] : []),
      ...(isAround ? [['front', say('where-front')], ['not_found', say('where-not-found')], ['site', say('where-site')]] : []),
      ...(languages.length > 1 ? languages.map(([tag, name]) => [`language:${tag}`, say('where-language', { name })]) : []),
    ];
  }

  value() {
    // A line that somebody is in the middle of still says what it said before.
    const said = this.rows.map((row) => (isDone(row) ? row : row.was && { ...row.was, does: row.does }));
    const rules = said.filter(Boolean).map(({ does, what, of }) => ({ does, what, ...(of && { of }) }));
    return rules.length ? rules : null;
  }

  /** What is stored, while it says the same. */
  now() {
    return this.isSame(this.shown) ? this.shown : this.value();
  }

  isSame(value) {
    const all = (rules) => JSON.stringify((rules ?? []).map(({ does, what, of }) => [does, what, of ?? null]));
    return all(value) === all(this.value());
  }

  show(value) {
    // A line that somebody hasn't finished stays.
    const isSame = this.shown !== undefined && this.isSame(value);
    this.shown = value ?? null;
    if (isSame) return;
    this.rows = (value ?? []).map((rule) => ({ ...rule }));
    this.build();
  }

  build() {
    this.everywhere.hidden = this.rows.some(({ does, what }) => does === 'show' && what !== 'language');
    this.list.replaceChildren(...this.rows.map((row) => this.row(row)));
  }

  row(row) {
    const { say } = this;
    const pick = (label, choices, value, act) => {
      const select = make('select', { className: 'input', 'aria-label': label }, ...choices.map(([one, words]) => new Option(words, one)));
      // Something that is gone since still says what it was.
      if (!choices.some(([one]) => one === value)) select.append(new Option(row.of ?? value, value));
      select.value = value;
      select.addEventListener('change', () => act(select.value));
      return make('span', { className: 'input-icon' }, select, drawing('m7 10 5 5 5-5'));
    };
    const keep = () => {
      if (isDone(row)) row.was = { what: row.what, of: row.of };
    };
    const does = pick(say('where-does'), [['show', say('where-show')], ['hide', say('where-hide')]], row.does, (value) => {
      row.does = value;
      this.told();
    });
    const what = pick(say('where-what'), this.choices(), row.of && row.what !== 'entry' ? `${row.what}:${row.of}` : row.what, (value) => {
      const [name, of] = value.split(':');
      keep();
      Object.assign(row, { what: name, of });
      one.hidden = name !== 'entry';
      if (name === 'entry') one.querySelector('input').focus();
      this.told();
    });
    const one = this.entry(row, keep);
    one.hidden = row.what !== 'entry';
    const remove = make('button', { type: 'button', className: 'build-back', title: say('where-remove'), 'aria-label': say('where-remove') }, drawing('M6.500 6.500l11 11M17.500 6.500l-11 11'));
    remove.addEventListener('click', () => {
      this.rows.splice(this.rows.indexOf(row), 1);
      this.build();
      this.input.focus();
      this.changed();
    });
    return make('div', { className: 'build-rule' }, does, what, remove, one);
  }

  /** One page or post, found by its title. */
  entry(row, keep) {
    const id = newId();
    const found = make('datalist', { id });
    const field = make('input', { className: 'input', type: 'text', list: id, placeholder: this.say('where-find'), 'aria-label': this.say('where-find'), autocomplete: 'off', value: row.of ? this.titles.get(row.of) ?? this.say('where-gone') : '' });
    const known = new Map();
    const wrong = make('p', { className: 'help', hidden: Boolean(row.of) }, this.say('where-find-help'));
    let asked = '';
    field.addEventListener('input', async () => {
      const words = field.value.trim();
      asked = words;
      const group = known.get(words);
      if (group || row.of) {
        keep();
        row.of = group;
        if (group) this.titles.set(group, words);
        this.told();
      }
      wrong.hidden = Boolean(group);
      if (!words || group) return;
      const answers = await Promise.all(this.types.map(async ({ value, label }) => [label, await api('GET', `/content/${value}?limit=${MOST}&status=publish&search=${encodeURIComponent(words)}`)]));
      if (asked !== words) return;
      const all = answers.flatMap(([label, { ok, json }]) => (ok ? json.entries.map((entry) => [label, entry]) : []));
      known.clear();
      for (const [label, { title, translation_group: of }] of all) {
        const is = title.trim() || this.say('no-title');
        // Two with the same title are told apart by what they are.
        known.set(known.has(is) && known.get(is) !== of ? `${is} (${label})` : is, of);
      }
      found.replaceChildren(...[...known.keys()].map((title) => make('option', { value: title })));
      const same = known.get(words);
      if (same) field.dispatchEvent(new Event('input'));
    });
    return make('div', { className: 'build-rule-one' }, field, found, wrong);
  }

  told() {
    this.everywhere.hidden = this.rows.some(({ does, what }) => does === 'show' && what !== 'language');
    this.changed();
  }

  /** Rules as people read them. */
  words(rules) {
    const names = new Map(this.choices());
    return [rules].flat().map(({ does, what, of }) => {
      const place = what === 'entry' ? this.titles.get(of) ?? this.say('where-one') : names.get(of ? `${what}:${of}` : what) ?? of ?? what;
      return does === 'hide' ? this.say('where-left-out', { where: place }) : place;
    }).join(', ');
  }
}
