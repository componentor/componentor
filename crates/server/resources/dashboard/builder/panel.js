// The panel beside the page: what the chosen element says, how it looks, and where it is. It's made from what the core knows
// about the element, so a new kind of element or setting is here without anything new in this file.
import { moveMarks } from './marks.js';
import { clean, toAddress } from '../editor/text.js';
import { reword } from '../media/common.js';
import { drawing } from './add.js';
import { color, icon, length, link, make, newId, number, numbers, picture, segments, rename, select, text, whole, yes } from './controls.js';
import { fill } from './fill.js';
import { isMore, saysSomething } from './more.js';
import { isNeeded, Play } from './motion.js';
import { Pressing } from '../pressing.js';
import { MOST, PENCIL } from './tree.js';

/** What isn't about the look itself, but about where something is and how much room it has. */
const ADVANCED = ['margin', 'size', 'height', 'place', 'hiding'];
/** How wide a picture is, is how it looks. */
const isAdvancedGroup = (group, { type }) => ADVANCED.includes(group) && !(group === 'size' && type === 'core/picture');
/** The kinds of values that need no more than half of the panel. */
const HALF = ['length', 'token', 'number', 'color'];
/** What is proposed for numbers that people rather choose than write. */
const STEPS = { fontWeight: [300, 400, 500, 600, 700, 800], titleWeight: [300, 400, 500, 600, 700, 800], lineHeight: [1, 1.15, 1.3, 1.5, 1.7, 2] };
/** From the narrowest: the first that says something counts. How something moves is the same on all of them. */
const FROM = { base: ['base'], tablet: ['tablet', 'base'], phone: ['phone', 'tablet', 'base'], motion: ['motion'] };

/** What a setting is written in itself, and not where it comes from otherwise. */
const OWN = ':is(select, input, textarea):not(.build-from-box *)';

/** A setting that has nothing to say now. */
const HIDDEN = [];

export class Panel {
  /** `edit` does something to the page and says whether it could, `write` puts words in an element, `pictures` knows the library,
   * and `waiting` keeps what isn't on the page. `named` has the named styles, `name` gives an element another name, and `hide`
   * says whether it's seen. `kinds` knows what a text can become, and `become` makes it that. `act` does what the keys do.
   * `values` knows what can come from the entry and the site, and `leftOut` offers to bring something back that was let go.
   * `play` shows on the page how an element moves, and `writeCss` opens the place to write CSS for an element. */
  constructor(root, { book, catalog, say, edit, write, pictures, choose, waiting, named, name, hide, leftOut, kinds, become, act, values, play, writeCss }) {
    Object.assign(this, { root, book, catalog, say, edit, write, pictures, choose, waiting, named, name, hide, leftOut, kinds, become, act, values, play, writeCss });
    /** What the choices here are for. It's another thing than the width that somebody looks at the page on. */
    this.width = 'base';
    this.tab = 'content';
    this.controls = [];
    this.turn = 0;
    this.body = root.querySelector('[data-fields]');
    this.top = root.querySelector('[data-about]');
    this.tabs = [...root.querySelectorAll('[role="tab"]')];
    for (const tab of this.tabs) tab.addEventListener('click', () => this.go(tab.dataset.tab));
    this.body.addEventListener('input', ({ target }) => 'late' in target.dataset && this.typing(true));
    for (const name of ['change', 'focusout']) this.body.addEventListener(name, () => this.typing(false));
    this.pressing = new Pressing(root, () => this.isOld && this.redesigned());
    root.querySelector('[role="tablist"]').addEventListener('keydown', (event) => {
      const by = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
      if (!by) return;
      event.preventDefault();
      const all = this.tabs.filter(({ hidden }) => !hidden);
      const next = all[(all.findIndex(({ dataset }) => dataset.tab === this.tab) + by + all.length) % all.length];
      this.go(next.dataset.tab);
      next.focus();
    });
  }

  /** Something is being typed that is only right as a whole. */
  typing(isOn) {
    if (isOn) this.waiting.set('typing', { isShort: true });
    else this.waiting.drop('typing');
  }

  go(tab) {
    this.tab = tab;
    this.build();
  }

  as(width) {
    this.width = width;
    // What was typed for another width stays with that one.
    this.build();
    this.body.querySelector(`[data-for="${width}"]`)?.focus();
  }

  /** The part of a style that the fields here are about: a width, or how it moves. */
  get place() {
    return this.tab === 'motion' ? 'motion' : this.width;
  }

  /** What the choices are for: every screen, or only the smaller ones. */
  widthPicker() {
    const choices = this.catalog.widths.map(({ name }) => {
      const input = make('input', { type: 'radio', name: 'build-for', value: name, 'data-for': name, checked: name === this.width });
      input.addEventListener('change', () => this.as(name));
      return make('label', {}, input, make('span', {}, this.widthName(name)));
    });
    return make('fieldset', { className: 'build-for' }, make('legend', {}, this.say('looks-on')), make('div', { className: 'segments' }, ...choices), make('p', { className: 'help' }, this.say(`looks-on-${this.width}`)));
  }

  widthName(width) {
    return width === 'base' ? this.say('all-screens') : this.catalog.widths.find(({ name }) => name === width).label;
  }

  /** Show another element, or null for none. */
  open(id) {
    if (this.id === id && this.type === this.book.find(id)?.type) {
      this.show();
      return;
    }
    this.id = id;
    this.type = this.book.find(id)?.type;
    this.build();
  }

  /** The site has another design. What an element looks like is chosen from what the design has, so those choices are made anew, but
   * never while somebody presses one of them. */
  redesigned() {
    if (!['style', 'advanced'].includes(this.tab)) {
      this.show();
      return;
    }
    if (this.pressing.on) {
      this.isOld = true;
      return;
    }
    const had = this.root.contains(document.activeElement);
    this.build();
    if (had && !this.root.contains(document.activeElement)) [...this.root.querySelectorAll('.build-named :is(select, button)')].find((one) => one.checkVisibility())?.focus();
  }

  // What is in it.

  build() {
    this.isOld = false;
    const element = this.book.find(this.id);
    const kind = element && this.catalog.kind(element.type);
    this.controls = [];
    this.root.toggleAttribute('data-none', !element);
    if (!element) return;
    const parts = { content: kind?.settings ?? [], style: this.groups(kind, false), motion: this.catalog.motionOf(kind), advanced: this.groups(kind, true) };
    if (!parts[this.tab].length) this.tab = ['content', 'style', 'motion', 'advanced'].find((name) => parts[name].length) ?? 'content';
    for (const tab of this.tabs) {
      const isHere = tab.dataset.tab === this.tab;
      tab.hidden = !parts[tab.dataset.tab].length;
      tab.setAttribute('aria-selected', String(isHere));
      tab.tabIndex = isHere ? 0 : -1;
      if (isHere) this.body.setAttribute('aria-labelledby', tab.id);
    }
    if (!kind) {
      this.body.replaceChildren(make('p', { className: 'help' }, this.say('unknown-help')));
      this.show();
      return;
    }
    if (this.type === 'core/css') this.body.replaceChildren(make('p', { className: 'help' }, this.say('css-page-help')), this.cssButton('css-page'));
    else if (this.tab === 'content') this.body.replaceChildren(...parts.content.map((setting) => this.setting(setting)), ...this.kindOf());
    else if (this.tab === 'motion') {
      const play = new Play({ say: this.say, play: () => this.play(this.id) });
      this.body.replaceChildren(...parts.motion.map((property) => this.property(property)), play.place);
      this.controls.push({ show: () => play.show(this.book.find(this.id).style?.motion) });
    } else {
      const fields = parts[this.tab].map((group) => this.group(group));
      const named = this.tab === 'style' ? [this.named.part(this.id)] : [];
      this.controls.push(...named);
      this.body.replaceChildren(...named.map(({ place }) => place), this.widthPicker(), ...fields, ...(this.tab === 'advanced' ? this.ownCss() : []));
    }
    this.show();
  }

  /** What it is: what it's in, its name, and whether everybody sees it. */
  about() {
    const element = this.book.find(this.id);
    const { catalog } = this;
    const hidden = catalog.hiddenOn(element);
    const key = JSON.stringify([element.id, element.type, element.style?.called, hidden, this.book.above(element.id).slice(-3).map((id) => catalog.nameOf(this.book.find(id)))]);
    if (this.aboutKey === key || this.isNaming) return;
    this.aboutKey = key;
    const { called } = element.style ?? {};
    const { from: plugin, is_off: isOff } = catalog.kind(element.type) ?? {};
    const button = make('button', { type: 'button', className: 'build-back', title: this.say('rename'), 'aria-label': this.say('rename') }, drawing(PENCIL));
    button.addEventListener('click', () => this.rename());
    const seen = make('button', { type: 'button', className: 'link' }, this.say('show'));
    seen.addEventListener('click', () => this.hide(this.id, false));
    const where = hidden.map((name) => catalog.widths.find((width) => width.name === name).label).join(', ');
    this.top.replaceChildren(
      ...this.path(element),
      make('div', { className: 'build-label' }, make('h2', {}, drawing(catalog.iconOf(element.type)), make('span', {}, catalog.nameOf(element))), ...(catalog.kind(element.type) ? [button] : [])),
      ...(called ? [make('p', { className: 'help' }, catalog.label(element.type))] : []),
      ...(isOff ? [make('p', { className: 'build-reminder' }, this.say('plugin-off', { plugin }))] : []),
      ...(hidden.length ? [make('p', { className: 'build-reminder' }, hidden.length === catalog.widths.length ? this.say('hidden-help') : this.say('hidden-on', { where }), ' ', seen)] : []),
    );
  }

  /** Give it another name, right where the name is. */
  rename() {
    const { id } = this;
    const element = this.book.find(id);
    if (!element || this.isNaming) return;
    this.isNaming = true;
    const field = rename({
      value: element.style?.called ?? '',
      says: this.say('name-of', { name: this.catalog.label(element.type) }),
      most: MOST,
      done: (name, isByKeys) => {
        this.isNaming = false;
        if (name !== null && name !== (element.style?.called ?? '')) this.name(id, name || null);
        this.aboutKey = null;
        if (this.book.find(this.id)) this.about();
        if (isByKeys) this.top.querySelector('.build-back')?.focus();
      },
    });
    field.placeholder = this.catalog.label(element.type);
    this.top.querySelector('.build-label').replaceChildren(field);
    field.focus();
    field.select();
  }

  /** What it's in, each to press. */
  path(element) {
    const above = this.book.above(element.id).slice(-3);
    if (!above.length) return [];
    return [make('nav', { className: 'build-path', 'aria-label': this.say('is-in') }, ...above.map((id) => {
      const one = make('button', { type: 'button', className: 'link' }, this.catalog.nameOf(this.book.find(id)));
      one.addEventListener('click', () => this.choose(id));
      return one;
    }))];
  }

  /** What somebody who writes CSS has for this element: names to find it by, and CSS of its own. */
  ownCss() {
    const id = newId();
    const { say } = this;
    const field = whole({
      id,
      changed: (value, { isDone }) => this.edit([{ do: 'set_style', block: this.id, style: { class: value || null } }], { key: this.key('class', isDone), isQuiet: true }),
      wrong: (typed) => this.wrong(say('class'), 'class', typed),
    });
    const [classes] = this.field({ label: say('class'), help: say('class-help') }, { ...field, id });
    classes.dataset.setting = 'class';
    this.bringWrong('class', field);
    const button = this.cssButton('css-element');
    this.controls.push({
      show: () => {
        const { style } = this.book.find(this.id);
        field.show(style?.class);
        reword(button, say(style?.css ? 'css-element-change' : 'css-element'));
      },
    });
    return [make('fieldset', { className: 'build-fields' }, make('legend', {}, 'CSS'), classes, ...(this.catalog.mayWriteCss ? [button] : []))];
  }

  cssButton(says) {
    const button = make('button', { type: 'button', className: 'button button-line button-small' }, this.say(says));
    button.addEventListener('click', () => this.writeCss());
    return button;
  }

  groups(kind, isAdvanced) {
    return (kind?.styles ?? []).filter((name) => isAdvancedGroup(name, kind) === isAdvanced).map((name) => this.catalog.styles.get(name));
  }

  group({ label, properties }) {
    const fields = properties.map((property) => this.property(property));
    // Two short ones share a row. One that is left over has the row for itself.
    const halves = fields.filter((_, index) => HALF.includes(properties[index].type));
    for (const field of halves.slice(0, halves.length - (halves.length % 2))) field.classList.add('is-half');
    const more = fields.filter((_, index) => isMore(properties[index].name));
    if (more.length) {
      const place = make('details', { className: 'build-more' }, make('summary', {}, this.say('look-more')), make('div', { className: 'build-fields' }, ...more));
      this.controls.push({ show: () => { place.hidden = more.every(({ hidden }) => hidden); } });
      return make('fieldset', { className: 'build-fields' }, make('legend', {}, label), ...fields.filter((field) => !more.includes(field)), place);
    }
    const isAlone = properties.length === 1 && properties[0].label === label;
    if (isAlone) return fields[0];
    return make('fieldset', { className: 'build-fields' }, make('legend', {}, label), ...fields);
  }

  /** A field with its label, what helps, and what is still missing. */
  field({ label, help }, control, more = []) {
    const { element, id, isLabelled, isGroup } = control;
    const words = make(isGroup ? 'span' : 'label', { className: 'field-label', id: `${id}-label`, ...(isGroup ? {} : { for: id }) }, label);
    if (isGroup) element.setAttribute('aria-labelledby', `${id}-label`);
    const under = make('div', { id: `${id}-help`, className: 'build-under' }, ...(help ? [make('p', { className: 'help' }, help)] : []));
    const missing = make('p', { className: 'build-reminder', hidden: true });
    under.prepend(missing);
    const field = make('div', { className: 'field' }, ...(isLabelled ? [element] : [make('div', { className: 'build-label' }, words, ...more), element]), under);
    field.dataset.field = label;
    return [field, missing];
  }

  /** What kind of text it is, and what else it can be. A point in a list can go in and out. */
  kindOf() {
    const { id, kinds } = this;
    if (!kinds.of(id)) return [];
    const field = newId();
    let shown = '';
    const choice = select({ id: field, choices: [], changed: (kind) => kind !== kinds.of(this.id) && this.become(this.id, kind) });
    const button = (what) => {
      const one = make('button', { type: 'button', className: 'button button-line button-small' }, this.say(what));
      one.addEventListener('click', () => this.act(what));
      return one;
    };
    const [inside, out] = [button('point-in'), button('point-out')];
    const row = make('div', { className: 'build-row' }, inside, out);
    this.controls.push({
      show: () => {
        const all = kinds.for(this.id);
        if (shown !== all.join()) choice.element.querySelector('select').replaceChildren(...all.map((kind) => new Option(this.say(`kind-${kind}`), kind)));
        shown = all.join();
        choice.show(kinds.of(this.id));
        [inside.hidden, out.hidden] = [!kinds.pointIn(this.id), !kinds.pointOut(this.id)];
        row.hidden = inside.hidden && out.hidden;
      },
    });
    return [make('div', { className: 'field' }, make('label', { className: 'field-label', for: field }, this.say('kind')), choice.element, row)];
  }

  setting(setting) {
    const id = newId();
    const { type, name, required: isNeeded, min, max } = setting;
    const choices = this.filterFor(setting) ?? setting.choices;
    if (choices === HIDDEN) return '';
    const send = (value, { isDone }) => this.set(name, value, isDone);
    const common = { id, name, changed: name === 'text' ? (value, { isDone, before }) => this.writeText(value, isDone, before) : send, wrong: (typed) => this.wrong(setting.label, name, typed), isNeeded, none: this.say('none') };
    const made = {
      text: () => (choices ? select({ ...common, choices }) : text({ ...common, max })),
      rich_text: () => text({ ...common, type }),
      true_false: () => yes({ ...common, label: setting.label }),
      select: () => (choices.length <= 3 ? segments({ ...common, choices, isNeeded: true }) : select({ ...common, choices })),
      number: () => (setting.whole === false ? number({ ...common, min, max, step: 'any' }) : max - min <= 5 ? segments({ ...common, choices: Array.from({ length: max - min + 1 }, (_, index) => ({ value: min + index, label: String(min + index) })), isNeeded: true }) : number({ ...common, min, max, whole: true })),
      link: () => link({ ...common, placeholder: this.say('menu-add-find'), found: this.say('leads-list'), read: (value) => (value ? toAddress(value) ?? undefined : '') }),
      video: () => whole({ ...common, inputMode: 'url', placeholder: 'https://', read: (value) => value || undefined }),
      icon: () => icon({ ...common, icons: this.catalog.icons, own: this.catalog.own, say: this.say }),
      menu: () => select({ ...common, choices: this.catalog.menus, isNeeded: true }),
      entry_type: () => select({ ...common, choices: this.catalog.types, isNeeded: true }),
      ...Object.fromEntries([['entry_rows', 'rows'], ['entry_text', 'formatted']].map(([kind, as]) => [kind, () => select({ ...common, choices: this.wholeFields(as), none: this.say('choose-field') })])),
      image: () => picture({ ...common, clear: !isNeeded && { words: this.say('take-away'), act: () => send(null, { isDone: true }) }, words: this.say('other-picture'), shotOf: (value) => this.pictures.shotOf(value), choose: () => this.choosePicture() }),
    }[type]?.() ?? text({ ...common, max });
    const value = this.values.beside(this.id, setting, { label: setting.label, changed: (pattern, { isDone }) => this.from(name, pattern, isDone) });
    const [field, missing] = this.field(setting, { ...made, id }, value ? [value.button] : []);
    if (value) made.element.before(...value.before);
    field.dataset.setting = name;
    const as = { entry_rows: 'rows', entry_text: 'formatted' }[type];
    if (as && !this.wholeFields(as).length) field.append(make('p', { className: 'help' }, this.say(`from-no-${as}`)));
    this.bringWrong(name, made);
    this.controls.push({
      show: () => {
        const { props = {}, style = {} } = this.book.find(this.id);
        value?.show(style.from?.[name]);
        const held = name === 'text' ? this.waiting.get(`words ${this.id}`)?.held?.text : undefined;
        made.show(held ?? props[name] ?? ({ select: choices?.[0].value, menu: 'header', entry_type: 'post' })[type]);
        const lacks = this.lacks(name);
        missing.hidden = !lacks;
        // It says what the help says, and why.
        if (missing.nextElementSibling) missing.nextElementSibling.hidden = Boolean(lacks);
        missing.textContent = lacks ? this.say(`lacks-${lacks}`) : '';
      },
    });
    return field;
  }

  /** The fields that an element can show all of, and the one that it shows now, also when the type doesn't have it any more. */
  wholeFields(as) {
    const { field } = this.book.find(this.id).props ?? {};
    const all = this.values.wholeFor(this.id, as);
    return field && !all.some(({ value }) => value === field) ? [...all, { value: field, label: this.values.nameOf(field) }] : all;
  }

  /** What a list can choose by: the fields of the type that it shows, and what those can be. */
  filterFor({ name }) {
    if (this.type !== 'core/entries' || !['field', 'is'].includes(name)) return undefined;
    const { type = 'post', field } = this.book.find(this.id).props ?? {};
    this.filteredBy = `${type} ${field}`;
    const filters = this.catalog.types.find(({ value }) => value === type)?.filters ?? [];
    if (name === 'field') return filters.length || field ? [...filters, ...(field && !filters.some(({ value }) => value === field) ? [{ value: field, label: field }] : [])] : HIDDEN;
    if (!field) return HIDDEN;
    return filters.find(({ value }) => value === field)?.choices?.map(({ value, label }) => ({ value, label: label ?? this.say(`value-${value}`) }));
  }

  /** The text, the picture or the link comes from the entry or the site, or no longer does. */
  from(name, pattern, isDone) {
    if ((this.book.find(this.id)?.style?.from?.[name] ?? null) === pattern) return this.turn += Number(isDone);
    return this.edit([{ do: 'set_style', block: this.id, style: { from: { [name]: pattern } } }], { key: this.key(`from ${name}`, isDone) });
  }

  /** What was typed in a field and isn't right stays there, also when somebody has been at another element meanwhile. */
  wrong(label, name, typed) {
    const { id, width, tab } = this;
    const key = `field ${id} ${tab === 'content' ? '' : width} ${name}`;
    if (typed === null) {
      this.waiting.drop(key);
      return;
    }
    const element = this.book.find(id);
    if (!element) return;
    this.waiting.set(key, {
      typed,
      title: this.say('field-wrong', { field: label }),
      text: this.say('field-wrong-text', { typed, name: this.catalog.label(element.type) }),
      acts: [
        { label: 'waiting-show', run: () => this.goTo(id, tab, width, name) },
        { label: 'waiting-let-go', run: () => {
          const back = this.waiting.leave(key);
          this.build();
          this.leftOut(() => { back(); this.build(); });
        } },
      ],
    });
  }

  bringWrong(name, made) {
    const typed = this.waiting.get(`field ${this.id} ${this.tab === 'content' ? '' : this.width} ${name}`)?.typed;
    if (typed !== undefined) made.bring?.(typed);
  }

  goTo(id, tab, width, name) {
    if (!this.book.find(id)) return;
    this.choose(id);
    this.width = width;
    this.go(tab);
    this.body.querySelector(`[data-setting="${name}"] :is(input, textarea)[aria-invalid="true"]`)?.focus();
  }

  /** The picture goes where it was asked for, however long it takes, and wherever somebody works by then. */
  choosePicture() {
    const { id } = this;
    this.pictures.choose((props, pictures) => {
      const element = this.book.find(id);
      if (!element) return false;
      const { description, decorative } = element.props ?? {};
      const isSaid = this.catalog.kind(element.type)?.settings.some(({ name }) => name === 'description');
      return this.edit([{ do: 'set', block: id, settings: { picture: props.picture, ...(isSaid && !description && !decorative && { description: props.description }) } }], { about: [id], pictures });
    });
  }

  /** What is missing that this setting is the place for. */
  lacks(name) {
    const found = this.book.reminders.find(({ element }) => element === this.id)?.lacks;
    if (found === 'description' && name === 'description') return found;
    if (found === 'words' && name === 'text') return found;
    return found === 'name' && name === 'text' ? found : null;
  }

  property(property) {
    const id = newId();
    const { name, label, type, tokens: group, choices, may_be_negative: negative } = property;
    const tokens = this.catalog.tokens[group] ?? [];
    const send = (value, { isDone }) => this.style(name, value, isDone);
    const isMotion = this.tab === 'motion';
    const common = { id, name, changed: send, wrong: (typed) => this.wrong(label, name, typed), none: this.say(!isMotion ? 'as-it-is' : group ? 'motion-usual' : 'motion-none'), own: this.say('own-value') };
    const made = ['fill', 'picture', 'video', 'icon'].includes(type) ? this.whole(property, common) : type === 'color' ? color({ ...common, tokens, names: (token) => this.colorName(token) })
      : type === 'length' ? length({ ...common, tokens, negative, such: name === 'letterSpacing' ? '1px' : undefined })
        : type === 'token' ? select({ ...common, choices: tokens.map(({ name: value }) => ({ value, label: this.tokenName(value) })) })
          : type === 'number' ? (STEPS[name] ? numbers({ ...common, ...property, id, all: STEPS[name] }) : number({ ...common, ...property }))
            : type === 'true_false' ? yes({ ...common, label, changed: (is, more) => send(is || null, more) })
              : choices.length <= 5 && (choices.length <= 2 || ['textAlign', 'align', 'justify', 'alignSelf'].includes(name)) ? segments({ ...common, choices }) : select({ ...common, choices });
    const from = make('span', { className: 'build-from' });
    const back = make('button', { type: 'button', className: 'build-back', title: this.say('take-away'), 'aria-label': `${this.say('take-away')}: ${label}` }, drawing('M6.500 6.500l11 11M17.500 6.500l-11 11'));
    back.addEventListener('click', () => {
      this.style(name, null, true);
      field.querySelector('input, select, button')?.focus();
    });
    const [field] = this.field(property, { ...made, id }, [from, back]);
    field.dataset.setting = name;
    this.bringWrong(name, made);
    // A switch is turned off to take it away. It only says where it comes from.
    const beside = made.isLabelled ? make('div', { className: 'build-label' }, from) : null;
    if (beside) field.append(beside);
    this.controls.push({
      show: () => {
        const [value, where, by] = this.styleOf(name);
        const isOwn = by === 'own';
        const isHere = isOwn && where === this.place;
        if (!isMotion) field.hidden = !isHere && !saysSomething(name, (other) => this.styleOf(other)[0], this.width);
        if (isMotion) field.hidden = !isNeeded(name, this.book.find(this.id).style?.motion);
        made.show(value, isHere);
        field.dataset.from = isHere ? 'here' : isOwn ? 'wider' : by;
        // A smaller screen can have its own, and then nothing that is chosen here is seen there.
        const other = this.narrower(name);
        from.textContent = isOwn && !isHere ? this.widthName(where) : by === 'named' ? this.named.styleOf(this.book.find(this.id)).name : other ? this.say('has-its-own', { width: this.widthName(other) }) : '';
        from.title = isOwn && !isHere ? this.say('from-width', { width: this.widthName(where) }) : '';
        back.hidden = !isHere;
        if (beside) beside.hidden = !from.textContent;
      },
    });
    return field;
  }

  /** What a look can have that isn't one value from a list: a gradient, a picture, a video or an icon. */
  whole({ name, type }, common) {
    const { say } = this;
    if (type === 'fill') return fill({ ...common, say, tokens: this.catalog.tokens.color, names: (token) => this.colorName(token), ...(name === 'overlay' && { kinds: ['plain', 'linear', 'glow'] }) });
    if (type === 'icon') return icon({ ...common, icons: this.catalog.icons, own: this.catalog.own, say, changed: (value, more) => common.changed(value || null, more) });
    if (type === 'video') return this.film(name, common);
    return picture({ ...common, clear: { words: say('take-away'), act: () => this.style(name, null, true) }, words: say('choose-picture'), shotOf: (value) => this.pictures.shotOf(value), choose: () => this.chooseBehind(name) });
  }

  /** A video of the site's own is chosen or sent, and one from another website has its address in the field. */
  film(name, common) {
    const { say } = this;
    const field = whole({ ...common, inputMode: 'url', placeholder: 'https://', read: (value) => value || null });
    const file = make('input', { type: 'file', accept: 'video/mp4,video/quicktime,.mp4,.mov', hidden: true });
    const button = (words, act) => {
      const one = make('button', { type: 'button', className: 'button button-line button-small' }, say(words));
      one.addEventListener('click', act);
      return one;
    };
    const { id, place } = this;
    const put = (props, pictures) => {
      if (!this.book.find(id)) return false;
      return this.edit([{ do: 'set_style', block: id, style: { [place]: { [name]: props.picture } } }], { about: [id], pictures });
    };
    file.addEventListener('change', () => {
      const [chosen] = file.files;
      file.value = '';
      if (chosen) this.pictures.sendFilm(chosen, put);
    });
    const buttons = make('div', { className: 'build-row' }, button('film-send', () => file.click()), button('film-choose', () => this.pictures.chooseFilm(put)), file);
    return { ...field, element: make('div', { className: 'build-length' }, field.element, buttons) };
  }

  /** The same for a picture behind something, on the width that somebody asked for it on. */
  chooseBehind(name) {
    const { id, place } = this;
    this.pictures.choose((props, pictures) => {
      if (!this.book.find(id)) return false;
      return this.edit([{ do: 'set_style', block: id, style: { [place]: { [name]: props.picture } } }], { about: [id], pictures });
    });
  }

  /** Other fields are to be there now. Whoever is in one of them stays there. */
  rebuild() {
    const at = this.body.contains(document.activeElement) ? document.activeElement.closest('[data-setting]')?.dataset.setting : null;
    this.build();
    if (at) this.body.querySelector(`[data-setting="${at}"] ${OWN}`)?.focus();
  }

  colorName(token) {
    return this.say(`color-${token.slice(6)}`) || token.slice(6);
  }

  tokenName(token) {
    const own = token.startsWith('font.') && this.catalog.fontName(token.slice(5));
    return own || this.say(`token-${token.replace('.', '-')}`) || token.split('.')[1];
  }

  /** The value of a property on this width: what it is, for which width that was said, and by what: the element's `own`, its
   * `named` style, or what it has from the `start`. The nearest of the three counts, also when it's for a wider screen. Columns
   * are the exception, as in the core. */
  styleOf(name) {
    const element = this.book.find(this.id);
    const { starts = {} } = this.catalog.kind(element.type);
    const both = /^(padding|margin)(Block|Inline)/.exec(name)?.[0];
    const from = FROM[this.place];
    const by = { own: element.style ?? {}, named: this.named.styleOf(element)?.style ?? {}, start: starts };
    const places = name === 'columns' ? from.flatMap((width) => Object.keys(by).map((one) => [one, width])) : Object.keys(by).flatMap((one) => from.map((width) => [one, width]));
    for (const [one, width] of places) {
      const value = by[one][width]?.[name] ?? (both && by[one][width]?.[both]);
      if (value !== undefined) return [value, width, one];
    }
    return [undefined, 'base', 'start'];
  }

  /** The smaller screen that has a value of its own for a property, when the choices are for a wider one. */
  narrower(name) {
    if (this.tab === 'motion') return undefined;
    const { style = {} } = this.book.find(this.id);
    return FROM.phone.slice(0, FROM.phone.indexOf(this.width)).find((width) => style[width]?.[name] !== undefined);
  }

  show() {
    if (!this.book.find(this.id)) return;
    this.about();
    if (this.tab === 'content' && this.type === 'core/entries') {
      const { type = 'post', field } = this.book.find(this.id).props ?? {};
      if (this.filteredBy !== `${type} ${field}`) return this.rebuild();
    }
    for (const { show } of this.controls) show();
  }

  // What somebody does.

  /** Everything that is written without leaving the field is one step to undo. */
  key(name, isDone) {
    const key = `panel ${this.id} ${this.place} ${name} ${this.turn}`;
    if (isDone) this.turn += 1;
    return key;
  }

  set(name, value, isDone) {
    if (this.book.find(this.id)?.props?.[name] === value) return this.turn += Number(isDone);
    return this.edit([{ do: 'set', block: this.id, settings: { [name]: value } }], { key: this.key(name, isDone) });
  }

  writeText(typed, isDone, stood) {
    const value = clean(typed);
    const { text: before = '', marks = [] } = this.waiting.get(`words ${this.id}`)?.held ?? this.book.find(this.id)?.props ?? {};
    if (before === value) return this.turn += Number(isDone);
    // An input method kept the field as it was, while somebody else wrote in it.
    const element = this.book.find(this.id);
    if (element && stood !== undefined && clean(stood) !== before) this.book.wroteOver([{ ...element, slots: undefined, props: { ...element.props, text: clean(stood), marks: [] } }]);
    return this.write({ id: this.id, text: value, marks: moveMarks(marks, before, value) }, { key: this.key('text', isDone), by: 'panel' });
  }

  style(name, value, isDone) {
    const isDoneSo = this.edit([{ do: 'set_style', block: this.id, style: { [this.place]: { [name]: value } } }], { key: this.key(name, isDone) });
    // Whoever chooses how something moves sees it.
    if (isDoneSo && this.tab === 'motion' && value !== null) this.play(this.id);
    return isDoneSo;
  }

  /** Go to the field where something is missing. */
  remind(name) {
    this.go('content');
    this.body.querySelector('.build-reminder:not([hidden])')?.closest('.field').querySelector(OWN)?.focus();
    return name;
  }
}
