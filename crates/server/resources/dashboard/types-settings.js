// The settings of the chosen field, and those of the type itself. Each is saved as soon as somebody has changed it.
//
// What the server sends is what a setting says, but never over something that is being typed or is on its way.
import { showColor } from './colors.js';
import { made as make, lineAt, sorting } from './dragging.js';
import { $ } from './menus-sending.js';
import { cardOf, edit, sendNow, text } from './types-sending.js';

const settings = () => $('[data-settings]');
const listOf = (node) => $('[data-choices]', node.closest('[data-set]') ?? node);

/** The settings that somebody is changing, or that are on their way: what they saw of each when they began, and how often they've
 * changed it since. */
const begun = new Map();
const rowNow = () => JSON.parse($('[data-row]', settings())?.dataset.row ?? '{}');

/** A setting changes: from now on it's theirs, until it's saved. */
function begin(control) {
  const field = control.closest('[data-field-settings]')?.dataset.fieldSettings;
  if (!begun.has(control)) begun.set(control, { field, seen: rowNow(), times: 0 });
  begun.get(control).times += 1;
}

const labelsIn = (list) => [...list.children].map((row) => ({ value: row.dataset.choice, label: $('input', row).value.trim() || row.dataset.was || '' })).filter(({ label }) => label);

/** What a control says, as settings. Nothing when it can't be read. */
function read(control) {
  const { set, as } = control.dataset;
  const one = (value) => ({ [set]: value });
  switch (as) {
    case 'yes': return one(control.checked || (['hierarchical', 'only_inside'].includes(set) ? false : null));
    case 'number': return control.validity.badInput ? null : one(control.value === '' ? null : Number(control.value));
    case 'json': return one(control.value ? JSON.parse(control.value) : null);
    case 'settings': return JSON.parse(control.value);
    case 'list': {
      const all = [...control.querySelectorAll('input:checked')].map(({ value }) => value);
      return one(all.length ? all : null);
    }
    case 'choices': return one(labelsIn(listOf(control)).map(({ value, label }) => (value ? { value, label } : { label })));
    case 'name': return control.value.trim() ? one(control.value.trim()) : null;
    default: return one(control.value.trim() || (set === 'label' ? '' : null));
  }
}

/** The edits that save a control, for when it's their turn. Nothing when it says nothing. */
function editsOf(control) {
  const set = read(control);
  if (!set) return null;
  if (control.closest('[data-type-settings]')) return set.label === '' ? null : () => [{ do: 'set_type', ...set }];
  const mine = begun.get(control);
  if (!mine?.field) return null;
  return () => [{ do: 'change_field', field: mine.field, set, seen: Object.fromEntries(Object.keys(set).map((key) => [key, mine.seen[key] ?? null])) }];
}

function save(control) {
  const edits = editsOf(control);
  const mine = begun.get(control);
  if (!edits) {
    begun.delete(control);
    settle();
    return null;
  }
  const { times } = mine;
  return edit(edits, ({ now = {} }) => {
    // What was typed after it was sent goes on from what this saved.
    for (const other of begun.values()) if (now[other.field]) for (const key of Object.keys(edits()[0].set)) other.seen[key] = now[other.field][key];
    if (begun.get(control) === mine && mine.times === times) begun.delete(control);
  });
}

/** Whoever wants to see all there is about one field wants it about the next. */
let isAllShown = false;
document.addEventListener('click', ({ target }) => {
  const line = target.closest('[data-settings] summary');
  if (line) isAllShown = !line.parentElement.open;
});

/** Show what the server says in every setting that nobody is changing. */
export function settle() {
  const all = $('details', settings());
  if (all) all.open = isAllShown;
  settings().inert = false;
  for (const control of settings().querySelectorAll('[data-set]')) {
    if (begun.has(control)) continue;
    if (control.dataset.as === 'choices') showChoices(control);
    else if (control.dataset.as === 'list') for (const box of control.querySelectorAll('input')) box.checked = box.defaultChecked;
    else if (control.type === 'checkbox') control.checked = control.defaultChecked;
    else if (control.tagName === 'SELECT') for (const option of control.options) option.selected = option.defaultSelected;
    else if (control.value !== control.defaultValue) control.value = control.defaultValue;
    if (control.closest('.color-field')) showColor(control);
  }
}

/** The setting that this is, or that it writes in. */
const controlOf = (target) => target.closest?.('[data-settings] [data-set]') ?? (target.matches?.('[data-settings] [data-picker]') ? target.previousElementSibling : null);

document.addEventListener('input', ({ target }) => {
  const control = controlOf(target);
  if (!control) return;
  begin(control);
  // The card says what is typed as it's typed.
  const card = control.dataset.set === 'label' && cardOf(control.closest('[data-field-settings]')?.dataset.fieldSettings ?? '');
  const label = card && $('.card-face :is([data-its-label], label:not(.choice), .field-label, legend, .choice > span)', card);
  const words = label && [...label.childNodes].find((node) => node.nodeType === Node.TEXT_NODE && node.nodeValue.trim());
  if (words && target.value.trim()) words.nodeValue = target.value;
});

document.addEventListener('change', ({ target }) => {
  const control = controlOf(target);
  if (!control) return;
  begin(control);
  save(control);
});

// Leaving the page while something is still being typed doesn't lose it.
addEventListener('pagehide', () => {
  const control = document.activeElement && controlOf(document.activeElement);
  const edits = control && begun.has(control) && editsOf(control);
  if (edits) sendNow(edits());
});

// The choices of a field. What is on the page is drawn here, from what the server says they are.

const newRow = () => $('[data-choice-new]').content.firstElementChild.cloneNode(true);

function fill(row, { value = '', label = '' }) {
  Object.assign(row.dataset, { choice: value, was: label });
  $('input', row).value = label;
  $('[data-grip]', row).setAttribute('aria-label', text('menu-move', { name: label }));
  $('[data-choice-remove]', row).setAttribute('aria-label', text('type-choice-remove', { name: label }));
}

function showChoices(control) {
  const list = listOf(control);
  const now = rowNow().choices ?? [];
  // A new one that has no words yet stays where somebody is about to write them.
  const rows = [...list.children].filter((row) => row.dataset.choice || $('input', row).value.trim());
  now.forEach((choice, index) => {
    const row = rows[index] ?? newRow();
    if (!rows[index]) {
      if (rows[index - 1]) rows[index - 1].after(row);
      else list.prepend(row);
      rows[index] = row;
    }
    if (row.dataset.choice !== choice.value || $('input', row).value !== choice.label) fill(row, choice);
  });
  for (const row of rows.slice(now.length)) row.remove();
  if (!list.children.length) list.append(newRow());
}

function addChoice(after, list) {
  const row = newRow();
  if (after) after.after(row);
  else list.append(row);
  $('input', row).focus();
  row.scrollIntoView({ block: 'nearest' });
  return row;
}

document.addEventListener('click', ({ target }) => {
  const add = target.closest('[data-choice-add]');
  if (add) {
    const list = listOf(add);
    const empty = [...list.children].find((row) => !$('input', row).value);
    if (empty) $('input', empty).focus();
    else addChoice(null, list);
  }
  const remove = target.closest('[data-choice-remove]');
  if (!remove) return;
  const row = remove.closest('.choice-row');
  const control = row.closest('[data-set]');
  const next = row.nextElementSibling ?? row.previousElementSibling;
  const isKept = Boolean(row.dataset.choice);
  begin(control);
  row.remove();
  if (next) $('input', next).focus();
  else $('[data-choice-add]', control).focus();
  if (isKept) save(control);
});

document.addEventListener('keydown', (event) => {
  const row = event.target.closest?.('.choice-row');
  if (!row || event.isComposing) return;
  if (event.key === 'Enter' && event.target.matches('input')) {
    event.preventDefault();
    const control = row.closest('[data-set]');
    // The next one first, because leaving this one saves it.
    if (event.target.value.trim()) addChoice(row, row.parentElement);
    else save(control);
  }
  if (event.target.matches('[data-grip]') && ['ArrowUp', 'ArrowDown'].includes(event.key)) {
    event.preventDefault();
    const other = event.key === 'ArrowUp' ? row.previousElementSibling : row.nextElementSibling;
    if (!other) return;
    begin(row.closest('[data-set]'));
    if (event.key === 'ArrowUp') other.before(row);
    else other.after(row);
    event.target.focus();
    save(row.closest('[data-set]'));
  }
});

// Several lines that are pasted are several choices.
document.addEventListener('paste', (event) => {
  const row = event.target.closest?.('.choice-row');
  const lines = event.clipboardData?.getData('text/plain').split(/\r?\n/).map((line) => line.trim()).filter(Boolean) ?? [];
  if (!row || lines.length < 2) return;
  event.preventDefault();
  const control = row.closest('[data-set]');
  begin(control);
  let last = row;
  lines.forEach((line, index) => {
    if (index || $('input', row).value.trim()) last = addChoice(last, row.parentElement);
    $('input', last).value = line;
  });
  save(control);
});

/** Where a choice lands: between two others of the same field. */
class ChoiceLanding {
  constructor(row) {
    this.row = row;
    this.list = row.parentElement;
    this.along = 0;
    this.name = $('input', row).value;
    this.line = make('div', 'drop-line is-fixed');
    const scroller = row.closest('[data-settings]');
    this.scroller = scroller.scrollHeight > scroller.clientHeight ? scroller : null;
  }

  read() {
    this.row.classList.add('is-moving');
    return this.row.isConnected;
  }

  find({ clientY: y }) {
    const others = [...this.list.children].filter((row) => row !== this.row);
    const index = others.findIndex((row) => {
      const { top, height } = row.getBoundingClientRect();
      return y < top + height / 2;
    });
    const at = index < 0 ? others.length : index;
    return { above: others[at - 1], below: others[at] };
  }

  show({ above, below }) {
    const { left, width, top } = this.list.getBoundingClientRect();
    lineAt(this.line, above?.getBoundingClientRect().bottom ?? below?.getBoundingClientRect().top ?? top, left, width);
    return above ? $('input', above).value : '';
  }

  drop({ above }) {
    const control = this.list.closest('[data-set]');
    begin(control);
    if (above) above.after(this.row);
    else this.list.prepend(this.row);
    return save(control);
  }

  leave() {
    this.line.remove();
  }

  end() {
    this.row.classList.remove('is-moving');
    $('[data-grip]', this.row)?.focus({ preventScroll: true });
  }
}

sorting({ rows: '.choice-row', isnt: 'input, [data-choice-remove]', lift: (row) => new ChoiceLanding(row) });
