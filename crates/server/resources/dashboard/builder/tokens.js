// Where somebody changes the design of the site, beside the page: a field for each of its colors, letters and lengths. The page
// shows it at once. Visitors see it when it's saved for the whole site.
import { drawing } from './add.js';
import { arrange, make, newId, select, whole } from './controls.js';
import { Fonts } from './fonts.js';
import { contrast, shortFor } from './looks.js';
import { Pressing } from '../pressing.js';

const AWAY = 'M6.500 6.500l11 11M17.500 6.500l-11 11';
/** The order that people think of them in. */
const GROUPS = ['color', 'font', 'radius', 'size', 'space', 'width', 'shadow', 'motion', 'screen'];
/** What is one thing for people, and a few groups of tokens. */
const TOGETHER = { motion: ['pages', 'strength', 'speed', 'delay'] };
/** The groups that people can add something of their own to, and what a new one begins as. */
const ADDS = { color: { light: '#8a5a2b', dark: '#d9a066' }, radius: '2rem' };
const PARTS = ['light', 'dark', 'from', 'to', 'down', 'blur', 'strength'];
/** What most people change is open from the beginning. */
const OPEN = ['color', 'font', 'radius'];
const CHOICES = { font: ['sans', 'serif', 'system', 'mono'], pages: ['none', 'fade', 'grow'] };
/** Those that are a whole number: hundredths of what is usual, and milliseconds. */
const WHOLE = ['strength', 'speed', 'delay', 'screen'];
/** The groups with a word about what they are. */
const HELPS = ['screen'];
/** Colors that are read on each other, with the least contrast that everybody can read. */
const READ_ON = [['text', 'page'], ['soft', 'page'], ['faint', 'page'], ['text', 'surface'], ['on-accent', 'accent']];
const LEAST = 4.5;

const isLength = (value) => /^(0|(\d+\.?\d*|\.\d+)(px|rem|em|%|ch|vh|vw|svh|dvh))$/.test(value);

export class Tokens {
  /** `names` knows what the tokens are called, `waiting` keeps what isn't right yet, and `save` and `letGo` do that. `question`
   * asks somebody something: see `Named`. */
  constructor(root, { design, say, names, waiting, save, letGo, question }) {
    Object.assign(this, { root, design, say, names, waiting });
    this.place = root.querySelector('[data-tokens]');
    this.end = root.querySelector('[data-design-end]');
    this.reminders = root.querySelector('[data-hard-to-read]');
    this.fonts = new Fonts({ design, say, question });
    root.querySelector('[data-design-save]').addEventListener('click', save);
    root.querySelector('[data-design-let-go]').addEventListener('click', letGo);
    /** What is made once: the field of each token, and what stands around them in each group. */
    this.fields = new Map();
    this.groups = new Map();
    this.pressing = new Pressing(root, () => this.isOld && this.show(), true);
    this.build();
    this.show();
  }

  /** A field for each token that there is. When somebody else adds one or takes one away, all others stay as they are. */
  build() {
    const { tokens, fonts } = this.design.now;
    // Each font of the site's own is a value to choose, and nothing to change.
    const isOwn = (token) => fonts.some(({ font }) => token.name === `font.${font}`);
    const choices = JSON.stringify(fonts.map(({ font, name }) => [font, name]));
    const all = GROUPS.flatMap((group) => TOGETHER[group] ?? [group]).flatMap((group) => tokens[group].filter((token) => !isOwn(token)).map((token) => [group, token]));
    this.fields = new Map(all.map(([group, token]) => {
      const had = this.fields.get(token.name);
      const made = had && (group !== 'font' || had.choices === choices) ? had : { ...this.field(group, token), group, choices };
      return [token.name, made];
    }));
    const fieldsOf = (group) => [...this.fields.values()].filter((one) => one.group === group).map(({ field }) => field);
    for (const group of GROUPS) {
      if (!this.groups.has(group)) this.groups.set(group, this.around(group));
      const { place, before, heads, after } = this.groups.get(group);
      arrange(place, [...before, ...(TOGETHER[group]?.flatMap((one, index) => [heads[index], ...fieldsOf(one)]) ?? fieldsOf(group)), ...after]);
    }
    arrange(this.place, [...this.groups.values()].map(({ place }) => place));
    this.known = tokens;
  }

  /** What stands around the fields of a group. */
  around(group) {
    const place = make('details', { open: OPEN.includes(group) });
    place.dataset.group = group;
    return {
      place,
      before: [
        make('summary', {}, this.say(`design-${group}`)),
        ...(group === 'color' ? [this.columns()] : []),
        ...(HELPS.includes(group) ? [make('p', { className: 'help' }, this.say(`design-${group}-help`))] : []),
      ],
      heads: TOGETHER[group]?.map((one) => make('div', { className: 'build-token-group' }, make('h3', { className: 'field-label' }, this.say(`design-${one}`)), make('p', { className: 'help' }, this.say(`design-${one}-help`)))),
      after: [...(ADDS[group] ? [this.adds(group)] : []), ...(group === 'font' ? [this.fonts.place] : [])],
    };
  }

  /** A field to give a color or a corner of one's own a name. It's a token like the others from then on. */
  adds(group) {
    const id = newId();
    const input = make('input', { id, className: 'input', maxLength: 30, placeholder: this.say(`design-add-${group}-such`), autocomplete: 'off' });
    const button = make('button', { type: 'button', className: 'button button-line button-small' }, this.say('design-add'));
    const add = () => {
      const name = input.value.trim();
      if (!name) return input.focus();
      const known = this.design.now.tokens[group].map((token) => token.name.slice(group.length + 1));
      const short = shortFor(name, known);
      if (!this.design.attempt(group, short, ADDS[group])) return undefined;
      input.value = '';
      return this.root.querySelector(`[data-token="${group}.${short}"] input`)?.focus();
    };
    button.addEventListener('click', add);
    input.addEventListener('keydown', (event) => {
      if (event.key !== 'Enter') return;
      event.preventDefault();
      add();
    });
    return make('div', { className: 'build-token-add' }, make('label', { className: 'field-label', for: id }, this.say(`design-add-${group}`)), make('div', { className: 'build-row' }, input, button));
  }

  /** Which of the two fields of a color is for light pages and which for dark. Each field says it by itself to those who hear it. */
  columns() {
    const heads = ['light', 'dark'].map((part) => make('small', { className: 'build-token-part' }, this.say(`design-short-${part}`)));
    return make('div', { className: 'build-token build-token-heads', 'aria-hidden': 'true' }, make('span', { className: 'field-label' }), ...heads, make('span', { className: 'build-back' }));
  }

  tokenOf(name) {
    return Object.values(this.design.now.tokens).flat().find((token) => token.name === name)?.value;
  }

  /** One token, with everything that it's made of: a color has one for light pages and one for dark. */
  field(group, { name: token, value }) {
    const name = token.slice(group.length + 1);
    const label = this.nameOf(group, token);
    const parts = value && typeof value === 'object' ? PARTS.filter((part) => part in value) : [null];
    const inputs = parts.map((part) => {
      const id = newId();
      const says = part ? `${label}: ${this.say(`design-${part}`)}` : label;
      const send = (typed) => {
        const now = this.tokenOf(token);
        return this.design.attempt(group, name, part ? { ...now, [part]: typed } : typed);
      };
      const made = this.input({ group, part, id, says, send, token });
      made.show(part ? value[part] : value);
      const place = make('span', { className: 'build-token-part' }, made.element, ...(part && group !== 'color' ? [make('small', { 'aria-hidden': 'true' }, this.say(`design-${part}`))] : []));
      return { part, made, place };
    });
    const back = make('button', { type: 'button', className: 'build-back', title: this.say('design-as-from-start'), 'aria-label': `${this.say('design-as-from-start')}: ${label}` }, drawing(AWAY));
    back.addEventListener('click', () => {
      for (const { part } of inputs) this.waiting.drop(this.keyOf(token, part));
      this.design.attempt(group, name, null);
      // One of somebody's own is gone then.
      (field.isConnected ? inputs[0].place : this.root).querySelector('input, select').focus();
    });
    const field = make('div', { className: 'build-token', role: 'group', 'aria-label': label }, make('span', { className: 'field-label', 'aria-hidden': 'true' }, label), ...inputs.map(({ place }) => place), back);
    field.dataset.token = token;
    return {
      field,
      show: () => {
        const now = this.tokenOf(token);
        for (const { part, made } of inputs) made.show(part ? now[part] : now);
        const isChanged = this.design.changedTo(group, name) !== null;
        field.toggleAttribute('data-changed', isChanged);
        back.style.visibility = isChanged ? '' : 'hidden';
      },
    };
  }

  keyOf(token, part) {
    return `token ${token} ${part ?? ''}`;
  }

  input({ group, part, id, says, send, token }) {
    if (group === 'color') {
      const input = make('input', { id, type: 'color', 'aria-label': says, title: says });
      let rest = '';
      input.addEventListener('input', () => send(input.value + rest));
      return {
        element: input,
        show(value) {
          // The field has no place for how much is seen through a color, and that stays.
          rest = value.slice(7);
          if (input.value !== value.slice(0, 7)) input.value = value.slice(0, 7);
        },
      };
    }
    if (CHOICES[group]) {
      const own = group === 'font' ? this.design.now.fonts.map(({ font: value, name: label }) => ({ value, label })) : [];
      const made = select({ id, choices: [...own, ...CHOICES[group].map((value) => ({ value, label: this.say(`design-${group}-${value}`) }))], none: '', changed: send });
      const input = made.element.querySelector('select');
      input.options[0].remove();
      input.setAttribute('aria-label', says);
      return made;
    }
    const isWhole = part === 'strength' || WHOLE.includes(group);
    const key = this.keyOf(token, part);
    const made = whole({
      id,
      changed: send,
      read: (typed) => (isWhole ? (/^\d+$/.test(typed) ? Number(typed) : undefined) : isLength(typed.replace(',', '.')) ? typed.replace(',', '.') : undefined),
      wrong: (typed) => {
        if (typed === null) this.waiting.drop(key);
        else {
          this.waiting.set(key, {
            title: this.say('field-wrong', { field: says }),
            text: this.say('design-wrong', { typed }),
            acts: [
              { label: 'waiting-show', run: () => made.element.focus() },
              { label: 'waiting-let-go', run: () => { this.waiting.drop(key); this.fields.delete(token); this.build(); this.show(); } },
            ],
          });
        }
      },
    });
    made.element.setAttribute('aria-label', says);
    return { element: made.element, show: (value) => made.show(String(value)) };
  }

  nameOf(group, token) {
    const name = token.slice(group.length + 1);
    if (group === 'color') return this.names.colorName(token);
    return this.say(group === 'font' ? `design-of-${name}` : `token-${group}-${name}`) || name;
  }

  show() {
    const { design } = this;
    const names = (tokens) => Object.values(tokens).flat().map(({ name }) => name).join();
    if (names(this.known) !== names(design.now.tokens)) {
      // A field more or less moves what is below it, also what somebody presses.
      this.isOld = Boolean(this.pressing.on);
      if (this.isOld) return;
      this.build();
    }
    this.isOld = false;
    this.fonts.show();
    for (const { show } of this.fields.values()) show();
    this.end.hidden = !design.isTried;
    this.reminders.replaceChildren(...this.hardToRead().map((words) => make('p', { className: 'build-reminder' }, words)));
  }

  /** The colors that not everybody can read on each other. */
  hardToRead() {
    return READ_ON.flatMap(([words, on]) => ['light', 'dark'].flatMap((part) => {
      const [one, other] = [words, on].map((name) => this.tokenOf(`color.${name}`)[part]);
      if (contrast(one, other) >= LEAST) return [];
      return [this.say(`design-hard-on-${part}`, { words: this.names.colorName(`color.${words}`), on: this.names.colorName(`color.${on}`) })];
    }));
  }
}
