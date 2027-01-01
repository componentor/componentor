// What stands in the panel for each kind of value. All of them have the same shape: an `element` for the page, and `show(value)`
// for a new value from anywhere. What somebody does is told to `changed(value)`, with `isDone` when it's a step of its own.
//
// What is new from others comes into a text that somebody writes in, with the cursor at the same words. Other fields show it as soon as
// they leave them.
//
// Something that is only right as a whole, such as an address, is told when somebody is done with it. What isn't right then is told
// to `wrong(typed)`, and `bring(typed)` puts it back in the field. Such a field has `data-late`, because what stands in it isn't
// on the page while somebody writes.
import { carryPart, clean } from '../editor/text.js';
import { Leads } from '../leads.js';
import { reword } from '../media/common.js';
import { drawing } from './add.js';

let count = 0;
export const newId = () => `build-field-${count += 1}`;

/** Put `wanted` in `place`, in that order. What is there already stays where it is, with what somebody writes in it, and a press on
 * it counts. */
export function arrange(place, wanted) {
  for (const one of [...place.children]) if (!wanted.includes(one)) one.remove();
  for (const [index, one] of wanted.entries()) if (place.children[index] !== one) place.insertBefore(one, place.children[index] ?? null);
}

const make = (name, more = {}, ...inside) => {
  const element = document.createElement(name);
  for (const [key, value] of Object.entries(more)) {
    if (value === undefined || value === false) continue;
    if (key.includes('-') || key === 'for' || key === 'list') element.setAttribute(key, value);
    else element[key] = value;
  }
  element.append(...inside);
  return element;
};

const ALIGN = {
  start: 'M4 5h16M4 10h9M4 15h13M4 20h7', center: 'M4 5h16M7.5 10h9M5.5 15h13M8.5 20h7', end: 'M4 5h16M11 10h9M7 15h13M13 20h7',
};
/** The drawings for choices that are easier to see than to read. */
const DRAWN = {
  textAlign: ALIGN,
  direction: { column: 'M5 5h14v5H5ZM5 14h14v5H5Z', row: 'M5 5h5v14H5ZM14 5h5v14h-5Z' },
  align: {
    stretch: 'M4 3.5h16M4 20.5h16M8 7v10M16 7v10', start: 'M4 4h16M8 8v11M16 8v6', center: 'M4 12h2.5M10.500 12h3M17.500 12H20M8.500 5v14M15.500 8v8', end: 'M4 20h16M8 5v11M16 10v6', baseline: 'M4 16h16M6.500 16 9 7l2.500 9M14 16v-4.500h4V16',
  },
  alignSelf: {
    stretch: 'M4 3.5h16M4 20.5h16M8 7v10M16 7v10', start: 'M4 4h16M12 8v9', center: 'M4 12h5M15 12h5M12 6v12', end: 'M4 20h16M12 7v9',
  },
  justify: {
    start: 'M4 4v16M8 8h4v8H8ZM15 8h4v8h-4Z', center: 'M12 3.500v17M5 8h4v8H5ZM15 8h4v8h-4Z', end: 'M20 4v16M5 8h4v8H5ZM12 8h4v8h-4Z', between: 'M4 4v16M20 4v16M7 8h3v8H7ZM14 8h3v8h-3Z',
  },
};

/** Tell about every letter, and about the end when somebody leaves the field. */
function writes(input, changed, read = () => input.value) {
  let isNew = false;
  input.addEventListener('input', () => {
    isNew = true;
    changed(read(), { isDone: false });
  });
  input.addEventListener('blur', () => {
    if (isNew) changed(read(), { isDone: true });
    isNew = false;
    input.dispatchEvent(new CustomEvent('left'));
  });
}

/** Show `value` in a field, but not while somebody writes in it. */
function keeps(input, put) {
  let latest;
  input.addEventListener('left', () => latest !== undefined && put(latest));
  return (value) => {
    latest = value ?? '';
    if (document.activeElement !== input) put(latest);
  };
}

export function text({ id, type, max, say, changed }) {
  const isLong = type === 'rich_text' || max > 300;
  const input = make(isLong ? 'textarea' : 'input', { id, className: 'input', rows: isLong ? 3 : undefined, maxLength: max ?? undefined, 'aria-describedby': `${id}-help` });
  /** What stands in it, as it was shown or told last. */
  let stood = '';
  let isComposing = false;
  for (const name of ['compositionstart', 'compositionend']) input.addEventListener(name, () => { isComposing = name === 'compositionstart'; });
  writes(input, (value, more) => {
    const before = stood;
    stood = value;
    changed(value, { ...more, before });
  });
  const put = (value) => {
    if (input.value !== value) input.value = value;
    stood = value;
  };
  const show = keeps(input, put);
  return {
    element: input,
    say,
    show(value) {
      show(value);
      // From somebody else, while the cursor is in it: it stays at the same words.
      if (document.activeElement !== input || isComposing || clean(input.value) === (value ?? '')) return;
      const [from, to] = carryPart(input.value, value ?? '', input.selectionStart, input.selectionEnd);
      put(value ?? '');
      input.setSelectionRange(from, to);
    },
  };
}

/** Tell what a late field says when somebody is done with it. `read` gives undefined for what isn't right. */
function late(input, { read, changed, wrong }) {
  input.dataset.late = '';
  let isWrong = false;
  const mark = (is) => {
    isWrong = is;
    if (is) input.setAttribute('aria-invalid', 'true');
    else input.removeAttribute('aria-invalid');
  };
  input.addEventListener('change', () => {
    const value = read(input.value.trim());
    mark(value === undefined || changed(value, { isDone: true }) === false);
    wrong(isWrong ? input.value : null);
  });
  input.addEventListener('blur', () => isWrong || input.dispatchEvent(new CustomEvent('left')));
  return {
    /** Whether a new value can be shown here now. */
    get isFree() {
      return !isWrong && document.activeElement !== input;
    },
    bring(typed) {
      input.value = typed;
      mark(true);
    },
  };
}

/** Something that is only right as a whole, such as an address. It's told when somebody is done. */
export function whole({ id, inputMode, placeholder, changed, wrong, read = (value) => value }) {
  const input = make('input', { id, className: 'input', inputMode, placeholder, autocapitalize: 'none', spellcheck: false, 'aria-describedby': `${id}-help` });
  let latest = '';
  const told = late(input, { read, wrong, changed: (value, more) => (value === latest ? true : changed(value, more)) });
  const put = () => { if (told.isFree) input.value = latest; };
  input.addEventListener('left', () => setTimeout(put));
  return {
    element: input,
    bring: told.bring,
    show(value) {
      latest = value ?? '';
      put();
    },
  };
}

/** Where something leads: an address, that is written or found by the name of what is there. */
export function link({ placeholder, found, ...more }) {
  const { element: input, bring, show } = whole({ ...more, inputMode: 'url', placeholder });
  const leads = new Leads(input, found);
  return {
    element: make('div', {}, input, ...leads.under),
    bring,
    show(value) {
      show(value);
      leads.show(value ?? '');
    },
  };
}

export function yes({ id, label, changed }) {
  const input = make('input', { id, type: 'checkbox', className: 'switch', role: 'switch', 'aria-describedby': `${id}-help` });
  input.addEventListener('change', () => changed(input.checked, { isDone: true }));
  return { element: make('label', { className: 'choice' }, input, make('span', {}, label)), isLabelled: true, show: (value) => { input.checked = value === true; } };
}

/** One of a few, all in view. A second press on what is chosen takes it away again, when nothing is an answer too. */
export function segments({ id, choices, name, isNeeded, changed }) {
  const drawn = DRAWN[name];
  const buttons = choices.map(({ value, label }) => {
    const path = drawn?.[value];
    const button = make('button', { type: 'button', title: path ? label : undefined, 'aria-label': path ? label : undefined, 'aria-pressed': 'false' }, path ? drawing(path) : label);
    button.addEventListener('click', () => {
      const isOn = button.getAttribute('aria-pressed') === 'true' && button.dataset.is === 'own';
      if (!isOn) changed(value, { isDone: true });
      else if (!isNeeded) changed(null, { isDone: true });
    });
    return [value, button];
  });
  return {
    element: make('div', { id, className: 'build-segments', role: 'group' }, ...buttons.map(([, button]) => button)),
    isGroup: true,
    show(value, isOwn = true) {
      for (const [one, button] of buttons) {
        button.setAttribute('aria-pressed', String(one === value));
        button.dataset.is = isOwn ? 'own' : 'from';
      }
    },
  };
}

export function select({ id, choices, none, isNeeded, changed, read = (value) => value }) {
  const input = make('select', { id, className: 'input', 'aria-describedby': `${id}-help` }, ...(isNeeded ? [] : [new Option(none, '')]), ...choices.map(({ value, label }) => new Option(label, value)));
  input.addEventListener('change', () => changed(input.value ? read(input.value) : null, { isDone: true }));
  return { element: make('span', { className: 'input-icon' }, input, drawing('m7 10 5 5 5-5')), show: (value) => { input.value = value ?? ''; } };
}

export function number({ id, min, max, whole: isWhole, step = isWhole ? 1 : 0.05, none, changed }) {
  const input = make('input', { id, className: 'input', type: 'number', min, max, step, placeholder: none, 'aria-describedby': `${id}-help` });
  const read = () => (input.value === '' ? null : Math.min(max ?? Infinity, Math.max(min ?? -Infinity, Number(input.value))));
  writes(input, changed, read);
  return { element: input, show: keeps(input, (value) => { input.value = value; }) };
}

/** What a token is, for people: its name and what it stands for. */
export const tokenName = (name) => name.slice(name.indexOf('.') + 1);
const inPixels = (value) => {
  const rem = /^([\d.]+)rem$/.exec(value);
  return rem ? `${Math.round(Number(rem[1]) * 16)}` : value;
};
const said = (value) => (typeof value === 'string' && value.length < 24 ? ` · ${inPixels(value)}` : '');

/** One of a few steps, or a value of one's own behind them. `choices` have the `value`, the `label`, and in `begins` what one's own
 * begins as from there. `read` gives undefined for what isn't right. */
function steps({ id, choices, own, none, such, read, changed, wrong }) {
  const input = make('input', { className: 'input', id: `${id}-own`, 'aria-label': own, placeholder: such, autocapitalize: 'none', spellcheck: false, hidden: true });
  const select = make('select', { id, className: 'input', 'aria-describedby': `${id}-help` }, new Option(none, ''), ...choices.map(({ value, label }) => new Option(label, value)), new Option(own, 'own'));
  const choiceOf = (value) => choices.find((one) => String(one.value) === String(value));
  let shown = '';
  const open = (isOpen) => { input.hidden = !isOpen; };
  select.addEventListener('change', () => {
    const isOwn = select.value === 'own';
    open(isOwn);
    if (isOwn) {
      input.value = choiceOf(shown)?.begins ?? shown;
      input.focus();
      input.select();
    } else changed(choiceOf(select.value)?.value ?? null, { isDone: true });
  });
  const told = late(input, { changed, wrong, read: (typed) => (typed ? read(typed) : null) });
  const element = make('div', { className: 'build-length' }, make('span', { className: 'input-icon' }, select, drawing('m7 10 5 5 5-5')), input);
  if (!choices.length) {
    select.parentElement.hidden = true;
    input.hidden = false;
    input.id = id;
    input.removeAttribute('aria-label');
    select.id = `${id}-choices`;
  }
  return {
    element,
    bring(typed) {
      select.value = 'own';
      open(true);
      told.bring(typed);
    },
    show(value) {
      shown = value ?? '';
      if (!told.isFree) return;
      const choice = choiceOf(shown);
      select.value = shown === '' ? '' : choice?.value ?? 'own';
      input.value = choice ? '' : shown;
      open(!choices.length || select.value === 'own');
    },
  };
}

const LENGTH = /^-?(\d+\.?\d*|\.\d+)(px|rem|em|%|ch|vh|vw|svh|dvh)$/;

/** One of the site's values, or one's own. */
export function length({ tokens, negative, such = '16px', ...more }) {
  return steps({
    ...more,
    such,
    choices: tokens.map(({ name, value }) => ({ value: name, label: tokenName(name) + said(value), begins: value })),
    read(typed) {
      // A number without a unit is pixels.
      const value = typed.replace(/^(-?[\d.]+)$/, '$1px').replace(',', '.');
      return (LENGTH.test(value) && (negative || !value.startsWith('-'))) || value === '0' || value === 'auto' ? value : undefined;
    },
  });
}

/** A number: one of `all`, or one's own, which can be a length too when `or_length` says so. */
export function numbers({ all, min, max, whole: isWhole, or_length: orLength, ...more }) {
  return steps({
    ...more,
    such: orLength ? '1.45 / 24px' : String(all[0]),
    choices: all.map((value) => ({ value, label: String(value), begins: value })),
    read(typed) {
      const value = typed.replace(',', '.');
      if (orLength && LENGTH.test(value) && !value.startsWith('-')) return value;
      const number = Number(value);
      return number >= min && number <= max && (!isWhole || Number.isInteger(number)) ? number : undefined;
    },
  });
}

/** What a color is on a light page and on a dark one. */
const colorsOf = (value) => (typeof value === 'object' ? value : { light: value, dark: value });

const paint = (swatch, value) => {
  const { light, dark } = colorsOf(value ?? {});
  swatch.style.background = light ? `linear-gradient(135deg, ${light} 50%, ${dark} 50%)` : '';
  swatch.classList.toggle('is-none', !light);
};

/** The site's colors, and one's own after them. */
export function color({ id, tokens, own, none, names, changed, wrong }) {
  const swatch = make('i', { className: 'build-swatch' });
  const words = make('span');
  const window = make('div', { id: `${id}-colors`, className: 'menu build-colors', popover: 'auto' });
  const button = make('button', { id, type: 'button', className: 'input build-color', 'aria-describedby': `${id}-help`, 'aria-haspopup': 'dialog' }, swatch, words);
  button.popoverTargetElement = window;
  const choices = tokens.map(({ name, value }) => {
    const mark = make('i', { className: 'build-swatch' });
    paint(mark, value);
    const choice = make('button', { type: 'button', 'aria-pressed': 'false' }, mark, make('span', {}, names(name)));
    choice.dataset.value = name;
    return choice;
  });
  const input = make('input', { className: 'input', id: `${id}-own`, placeholder: '#7a4a21', autocapitalize: 'none', spellcheck: false });
  const picker = make('input', { type: 'color', 'aria-label': own });
  const clear = make('button', { type: 'button', className: 'button button-quiet button-small' }, none);
  window.append(make('div', { className: 'build-swatches', role: 'group' }, ...choices), make('label', { className: 'build-own', for: `${id}-own` }, make('span', {}, own), make('span', { className: 'build-own-color' }, input, picker)), clear);
  window.addEventListener('click', ({ target }) => {
    const { value } = target.closest('[data-value]')?.dataset ?? {};
    if (!value && target.closest('button') !== clear) return;
    changed(value ?? null, { isDone: true });
    window.hidePopover();
  });
  const told = late(input, { changed, wrong, read: (value) => (!value ? null : /^#([\da-f]{3,4}|[\da-f]{6}|[\da-f]{8})$/i.test(value) ? value.toLowerCase() : undefined) });
  picker.addEventListener('input', () => changed(picker.value, { isDone: false }));
  picker.addEventListener('change', () => changed(picker.value, { isDone: true }));
  return {
    element: make('div', {}, button, window),
    bring: told.bring,
    show(value) {
      const token = tokens.find(({ name }) => name === value);
      paint(swatch, token?.value ?? (value || undefined));
      reword(words, token ? names(token.name) : value || none);
      for (const choice of choices) choice.setAttribute('aria-pressed', String(choice.dataset.value === value));
      if (told.isFree) input.value = token ? '' : value ?? '';
      const { light } = colorsOf(token?.value ?? value ?? {});
      if (/^#[\da-f]{6}$/i.test(light ?? '') && document.activeElement !== picker) picker.value = light;
    },
  };
}

/** The icons, all to be seen, and to be found by the words about them. Those of the site's own come first, in their sets: `own`
 * knows them. After them are the built-in ones, `icons`. */
export function icon({ id, icons, own, say, none, isNeeded, changed }) {
  const now = make('span', { className: 'build-icon-now' });
  const words = make('span');
  const find = say('find-icon');
  const window = make('div', { id: `${id}-icons`, className: 'menu build-icons', popover: 'auto', 'aria-label': find });
  let chosen;
  const button = make('button', { id, type: 'button', className: 'input build-color', 'aria-describedby': `${id}-help` }, now, words);
  button.popoverTargetElement = window;
  const choices = icons.map(({ name, label, words: about, path }) => {
    const choice = make('button', { type: 'button', title: label, 'aria-label': label, 'aria-pressed': 'false' }, drawing(path));
    choice.dataset.value = name;
    choice.dataset.words = about.toLowerCase();
    return choice;
  });
  const mark = (choice) => choice.setAttribute('aria-pressed', String(choice.dataset.value === chosen));
  const group = (name, inside, more = false) => make('section', { 'aria-label': name }, make('h3', {}, name), make('div', { className: 'build-icon-grid', role: 'group', 'aria-label': name }, ...inside), ...(more ? [make('p', { className: 'help' }, say('menu-add-more'))] : []));
  const [ours, theirs] = [group(say('menu-icons-ours'), choices), make('div')];
  const nothing = make('p', { className: 'help', hidden: true }, say('menu-add-found-nothing'));
  let shown;
  /** The sets of the site's own. What is there already stays, with whoever is on it. */
  const put = (sets) => {
    const now = JSON.stringify(sets.map(({ icons: all, ...set }) => [set, all.map((one) => own.known.get(one))]));
    if (now !== shown) {
      shown = now;
      const at = theirs.contains(document.activeElement) && document.activeElement.dataset.value;
      theirs.replaceChildren(...sets.map(({ id: set, name: title, icons: all, more }) => {
        const section = group(title, all.map((one) => {
          const label = own.nameOf(one);
          const choice = make('button', { type: 'button', title: label, 'aria-label': label }, own.drawing(one));
          choice.dataset.value = one;
          mark(choice);
          return choice;
        }), more);
        section.dataset.set = set;
        return section;
      }));
      if (at) (theirs.querySelector(`[data-value="${at}"]`) ?? field).focus();
    }
    // Where there are only these, there's nothing to tell them from.
    ours.querySelector('h3').hidden = !sets.length;
    nothing.hidden = Boolean(sets.length) || choices.some(({ hidden }) => !hidden);
  };
  const field = make('input', { type: 'search', className: 'input', 'aria-label': find, placeholder: find, autocomplete: 'off', autocapitalize: 'off', spellcheck: 'false' });
  let asked;
  const look = async () => {
    const parts = field.value.toLowerCase().split(/\s+/).filter(Boolean);
    for (const choice of choices) choice.hidden = !parts.every((part) => choice.dataset.words.split(/[,\s-]+/).some((word) => word.startsWith(part)));
    ours.hidden = choices.every(({ hidden }) => hidden);
    // Only the answer to what stands there now counts.
    asked?.abort();
    const { signal } = asked = new AbortController();
    const sets = await own.find(field.value.trim(), signal);
    if (sets && !signal.aborted) put(sets);
  };
  const bringing = own.bringing({
    over: (isOver) => window.classList.toggle('is-over', isOver),
    came: async (set) => {
      field.value = '';
      await look();
      if (set) theirs.querySelector(`[data-set="${set}"]`)?.scrollIntoView({ block: 'nearest' });
    },
  });
  field.addEventListener('input', look);
  window.addEventListener('toggle', ({ newState }) => {
    if (newState === 'open') {
      look();
      return;
    }
    bringing?.quiet();
    field.value = '';
    for (const choice of choices) choice.hidden = false;
    ours.hidden = false;
    put(own.sets ?? []);
  });
  const clear = make('button', { type: 'button', className: 'button button-quiet button-small', hidden: isNeeded }, none);
  const sets = make('a', { className: 'link', href: '/dashboard/icons', target: '_blank' }, say('menu-icons-manage'));
  window.append(...(bringing ? [bringing.place] : []), field, make('div', { className: 'build-icon-found' }, theirs, ours, nothing), make('div', { className: 'build-icon-end' }, clear, sets));
  put(own.sets ?? []);
  window.addEventListener('click', ({ target }) => {
    const { value } = target.closest('[data-value]')?.dataset ?? {};
    if (!value && target.closest('button') !== clear) return;
    changed(value ?? '', { isDone: true });
    window.hidePopover();
  });
  return {
    element: make('div', {}, button, window),
    show(value) {
      chosen = value;
      const found = icons.find(({ name }) => name === value);
      const drawn = found ? drawing(found.path) : own.drawing(value);
      // Only when it's another one: somebody may be pressing it.
      if (!drawn || !now.firstElementChild?.isEqualNode(drawn)) now.replaceChildren(...(drawn ? [drawn] : []));
      reword(words, found?.label ?? own.nameOf(value) ?? (own.isGone(value) ? say('menu-icon-gone') : value || none));
      for (const choice of window.querySelectorAll('[data-value]')) mark(choice);
    },
  };
}

/** A picture of the library. `choose` opens it, and `shotOf` gives a small one. One that nobody needs can be taken away: see `clear`. */
export function picture({ id, words, choose, shotOf, clear }) {
  const shot = make('span', { className: 'build-picture' });
  // Its name is that of the field and what it says, for whoever asks for it by either.
  const button = make('button', { id, type: 'button', className: 'button button-line button-small', 'aria-labelledby': `${id}-label ${id}` }, words);
  button.addEventListener('click', choose);
  const away = make('button', { type: 'button', className: 'button button-quiet button-small', hidden: true }, clear?.words ?? '');
  away.addEventListener('click', () => {
    clear.act();
    button.focus();
  });
  return {
    element: make('div', { className: 'build-picture-field' }, shot, make('div', { className: 'buttons' }, button, ...(clear ? [away] : []))),
    show(value) {
      shot.replaceChildren(...[shotOf(value)].filter(Boolean));
      shot.hidden = Boolean(clear) && !value;
      away.hidden = !value;
    },
  };
}

/** A field to give something another name, in the place of the name. `done` gets the new one, or null, and whether the keyboard
 * goes on where the name was. */
export function rename({ value, says, most, done }) {
  const input = make('input', { className: 'input build-rename', value, maxLength: most, 'aria-label': says, autocomplete: 'off' });
  input.dataset.late = '';
  let isDone = false;
  const end = (name, isByKeys) => {
    if (isDone) return;
    isDone = true;
    done(name, isByKeys);
  };
  input.addEventListener('keydown', (event) => {
    event.stopPropagation();
    // The key is for this field, and not for the button that has the focus after it.
    if (['Enter', 'Escape'].includes(event.key)) event.preventDefault();
    if (event.key === 'Enter') end(input.value.trim(), true);
    if (event.key === 'Escape') end(null, true);
  });
  input.addEventListener('blur', () => end(input.value.trim(), false));
  return input;
}

export { make };
