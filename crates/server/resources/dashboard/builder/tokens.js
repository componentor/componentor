// Where somebody changes the design of the site, beside the page: a field for each of its colors, letters and lengths. The page
// shows it at once. Visitors see it when it's saved for the whole site.
import { drawing } from './add.js';
import { make, newId, select, whole } from './controls.js';
import { contrast } from './looks.js';

const AWAY = 'M6.500 6.500l11 11M17.500 6.500l-11 11';
/** The order that people think of them in. */
const GROUPS = ['color', 'font', 'radius', 'size', 'space', 'width', 'shadow', 'motion'];
/** What is one thing for people, and a few groups of tokens. */
const TOGETHER = { motion: ['pages', 'strength', 'speed', 'delay'] };
const PARTS = ['light', 'dark', 'from', 'to', 'down', 'blur', 'strength'];
/** What most people change is open from the beginning. */
const OPEN = ['color', 'font', 'radius'];
const CHOICES = { font: ['sans', 'serif', 'system', 'mono'], pages: ['none', 'fade', 'grow'] };
/** Those that are a whole number: hundredths of what is usual, and milliseconds. */
const WHOLE = ['strength', 'speed', 'delay'];
/** Colors that are read on each other, with the least contrast that everybody can read. */
const READ_ON = [['text', 'page'], ['soft', 'page'], ['faint', 'page'], ['text', 'surface'], ['on-accent', 'accent']];
const LEAST = 4.5;

const isLength = (value) => /^(0|(\d+\.?\d*|\.\d+)(px|rem|em|%|ch|vh|vw|svh|dvh))$/.test(value);

export class Tokens {
  /** `names` knows what the tokens are called, `waiting` keeps what isn't right yet, and `save` and `letGo` do that. */
  constructor(root, { design, say, names, waiting, save, letGo }) {
    Object.assign(this, { root, design, say, names, waiting });
    this.place = root.querySelector('[data-tokens]');
    this.end = root.querySelector('[data-design-end]');
    this.reminders = root.querySelector('[data-hard-to-read]');
    root.querySelector('[data-design-save]').addEventListener('click', save);
    root.querySelector('[data-design-let-go]').addEventListener('click', letGo);
    this.build();
    this.show();
  }

  build() {
    this.fields = [];
    const groups = GROUPS.map((group) => {
      const fieldsOf = (one) => this.design.now.tokens[one].map((token) => this.field(one, token));
      const fields = TOGETHER[group]?.flatMap((one) => [make('div', { className: 'build-token-group' }, make('h3', { className: 'field-label' }, this.say(`design-${one}`)), make('p', { className: 'help' }, this.say(`design-${one}-help`))), ...fieldsOf(one)]) ?? fieldsOf(group);
      const all = make('details', { open: OPEN.includes(group) }, make('summary', {}, this.say(`design-${group}`)), ...(group === 'color' ? [this.columns()] : []), ...fields);
      all.dataset.group = group;
      return all;
    });
    this.place.replaceChildren(...groups);
    this.known = this.design.now.tokens;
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
      inputs[0].place.querySelector('input, select').focus();
    });
    const field = make('div', { className: 'build-token', role: 'group', 'aria-label': label }, make('span', { className: 'field-label', 'aria-hidden': 'true' }, label), ...inputs.map(({ place }) => place), back);
    field.dataset.token = token;
    this.fields.push(() => {
      const now = this.tokenOf(token);
      for (const { part, made } of inputs) made.show(part ? now[part] : now);
      const isChanged = this.design.changedTo(group, name) !== null;
      field.toggleAttribute('data-changed', isChanged);
      back.style.visibility = isChanged ? '' : 'hidden';
    });
    return field;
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
      const made = select({ id, choices: CHOICES[group].map((value) => ({ value, label: this.say(`design-${group}-${value}`) })), none: '', changed: send });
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
              { label: 'waiting-let-go', run: () => { this.waiting.drop(key); this.build(); this.show(); } },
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
    // A token more or less is seldom, and then all the fields are made again.
    const names = (tokens) => Object.values(tokens).flat().map(({ name }) => name).join();
    if (names(this.known) !== names(design.now.tokens)) this.build();
    for (const show of this.fields) show();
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
