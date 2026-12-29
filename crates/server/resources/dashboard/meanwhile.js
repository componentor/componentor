// Two people change the same thing at the same time. Whoever has something open sees what the other one wrote, and
// chooses for each field. Until then nothing of either is lost.
//
// There is one rule, `compare`, for each field by itself. `Meanwhile` follows it for the fields of one form, and says what
// there is to choose. The forms in open windows get one here. A page that saves by itself makes its own.

/** Whether two values are the same to the server, which leaves out what is around a text. */
export const isSame = (one, other) => (typeof one === 'string' && typeof other === 'string' ? one.trim() === other.trim() : one === other);

/** What becomes of a field. `base` is what it was when the window opened, `mine` is what stands in it, and `theirs` is what the
 * server has now. Gives what stands in the field after that, the next `base`, and whether someone has to choose. */
export function compare(base, mine, theirs) {
  if (isSame(mine, theirs) || isSame(theirs, base)) return { value: mine, base: theirs, isAsked: false };
  if (isSame(mine, base)) return { value: theirs, base: theirs, isAsked: false };
  return { value: mine, base, isAsked: true };
}

const template = document.querySelector('template[data-meanwhile]');
const $ = (selector, from) => from.querySelector(selector);
/** Go to a field. One that nobody types in has something beside it to choose with. */
const goTo = (element) => {
  element.closest('details')?.setAttribute('open', '');
  (element.checkVisibility() ? element : $('a, button', element.parentElement)).focus();
};
const write = (element, text) => {
  if (element.textContent !== text) element.textContent = text;
};

/** The fields of one form, and what others did to them. A field has a `name` and an `element`, and says what stands in it with
 * `read()`, what the server put in a form with `sent(form)`, and what a value is in words with `say(value)`. One that wasn't
 * saved on the page before gives what it was with `was()`. */
export class Meanwhile {
  /** `form` has the fields as they were when it opened. `put` puts the notice on the page, and `chosen` hears each choice. */
  constructor(form, fields, { put, chosen }) {
    this.fields = fields.map((field) => {
      const was = field.was?.();
      const base = was === undefined ? field.sent(form) : was;
      return { ...field, base, theirs: base, isAsked: false, unanswered: [] };
    });
    this.put = put;
    this.chosen = chosen;
    this.rows = new Map();
  }

  /** The names of the fields where someone has to choose. */
  get asked() {
    return this.fields.filter(({ isAsked }) => isAsked).map(({ name }) => name);
  }

  /** What was written here, and can be saved: nothing that someone has to choose about first. */
  get mine() {
    return this.fields.filter((field) => !field.isAsked && !isSame(field.read(), field.base)).map((field) => [field.name, field.read()]);
  }

  get isTyped() {
    return this.fields.some((field) => !isSame(field.read(), field.base));
  }

  /** `form` has what the server has now. */
  arrived(form) {
    for (const field of this.fields) {
      const theirs = field.sent(form);
      if (theirs === undefined) continue;
      // A save that got no answer has arrived after all, so this is what was written here. That is only so for the first thing
      // that is new since: after that, the same words are somebody else's.
      if (!isSame(theirs, field.base)) {
        if (field.unanswered.some((value) => isSame(value, theirs))) field.base = theirs;
        field.unanswered = [];
      }
      const mine = field.read();
      const { value, base, isAsked } = compare(field.base, mine, theirs);
      Object.assign(field, { theirs, base, isAsked });
      if (!isSame(value, mine)) field.write(value);
    }
    this.show();
  }

  /** The server has taken `values`, as pairs of a name and a value. That says nothing about what was sent of the other
   * fields before, and got no answer. */
  saved(values) {
    for (const [name, value] of values) Object.assign(this.field(name), { base: value, unanswered: [] });
  }

  /** `values` were sent, and nobody knows whether the server has them. */
  unanswered(values) {
    for (const [name, value] of values) this.field(name).unanswered.push(value);
  }

  field(name) {
    return this.fields.find((field) => field.name === name);
  }

  /** Someone has typed. What both have written by now is nothing to choose about. */
  typed() {
    const same = this.fields.filter((field) => field.isAsked && isSame(field.read(), field.theirs));
    if (!same.length) return;
    for (const field of same) Object.assign(field, { base: field.theirs, isAsked: false });
    this.show();
    this.chosen();
  }

  choose(field, isTheirs) {
    Object.assign(field, { base: field.theirs, isAsked: false });
    if (isTheirs) field.write(field.theirs);
    goTo(field.element);
    this.show();
    this.chosen();
  }

  /** The notice stays the same element for as long as there is something to choose, so that nobody loses their place in it. */
  show() {
    const asked = this.fields.filter(({ isAsked }) => isAsked);
    for (const [field, row] of this.rows) {
      if (field.isAsked) continue;
      if (row.contains(document.activeElement)) goTo(field.element);
      row.remove();
      this.rows.delete(field);
    }
    if (!asked.length) {
      this.close();
      return;
    }
    const words = asked.map((field) => {
      const row = this.rows.get(field) ?? this.row(field);
      const text = field.say(field.theirs) || template.dataset.empty;
      write($('bdi', row), text);
      return `${field.label}: ${text}`;
    });
    this.say([template.dataset.title, ...words].join('. '), template.dataset.title);
  }

  row(field) {
    const row = template.content.children[1].cloneNode(true);
    const text = $('p', row);
    text.id = `theirs-${crypto.randomUUID()}`;
    text.prepend(`${field.label}: `);
    for (const isTheirs of [true, false]) {
      const button = $(isTheirs ? '[data-take]' : '[data-keep]', row);
      button.setAttribute('aria-describedby', text.id);
      button.addEventListener('click', () => this.choose(field, isTheirs));
    }
    this.rows.set(field, row);
    const next = this.fields.slice(this.fields.indexOf(field) + 1).map((other) => this.rows.get(other)).find(Boolean);
    $('[data-theirs]', this.notice ?? this.open()).insertBefore(row, next ?? null);
    return row;
  }

  open() {
    this.notice = template.content.children[0].cloneNode(true);
    this.put(this.notice);
    return this.notice;
  }

  /** `said` is all of it in one line, for whoever hears the page. It's said once for each change. */
  say(said, title) {
    const notice = this.notice ?? this.open();
    write($('b', notice), title);
    write($('[data-said]', notice), said);
  }

  close() {
    this.notice?.remove();
    this.notice = null;
  }

  /** What the form is about isn't there any more. What was written stays in its fields. */
  gone() {
    const { gone, goneTyped } = template.dataset;
    const text = this.isTyped ? goneTyped : '';
    for (const [field, row] of this.rows) {
      if (row.contains(document.activeElement)) goTo(field.element);
      row.remove();
    }
    this.rows.clear();
    this.say([gone, text].filter(Boolean).join(' '), gone);
    write($('[data-more]', this.notice), text);
  }

  /** It's there again. */
  back() {
    if (!this.notice) return;
    write($('[data-more]', this.notice), '');
    this.show();
  }
}

/** What a field is called: its label, without what is said beside it. */
export function labelOf(element) {
  const [label] = element.labels;
  return ($('span', label) ?? label.firstChild).textContent.trim();
}

const isTicked = ({ type }) => type === 'checkbox' || type === 'radio';
/** What the server put in a field. */
const sentIn = (element) => {
  if (isTicked(element)) return element.defaultChecked;
  if (!element.options) return element.defaultValue;
  return ([...element.options].find(({ defaultSelected }) => defaultSelected) ?? element.options[0])?.value;
};
/** What a value of a list to choose from is in words. */
const optionOf = (element, value) => [...(element.options ?? [])].find((option) => option.value === value)?.text;

/** The fields that a form has for people. */
function fieldsOf(form) {
  const elements = [...form.elements].filter(({ name, type }) => name && !['hidden', 'submit', 'button'].includes(type));
  return elements.map((element) => {
    // As the server has it now. What isn't words by itself says there what it is.
    let there = element;
    return {
      name: element.name,
      element,
      label: labelOf(element),
      read: () => (isTicked(element) ? element.checked : element.value),
      write: (value) => {
        element[isTicked(element) ? 'checked' : 'value'] = value;
        element.dispatchEvent(new CustomEvent('written', { bubbles: true, detail: { ...there.dataset } }));
      },
      sent: (from) => {
        const other = $(`[name="${CSS.escape(element.name)}"]`, from);
        there = other ?? there;
        return other ? sentIn(other) : undefined;
      },
      say: (value) => there.dataset.says ?? optionOf(there, value) ?? (typeof value === 'string' ? value : template.dataset[value ? 'yes' : 'no']),
    };
  });
}

/** The forms in open windows that others have changed: what the server said when the window opened, and what it says now. */
const held = new Map();

/** Whether a form is in an open window, or was answered and is about to be sent, and says which version it's about. It stays as
 * it was, so that nothing moves while someone writes. */
export const isOpen = (form) => form.matches('dialog[open] form, form[data-answered]') && Boolean(form.elements.version);

const meanwhileOf = (form, chosen) => new Meanwhile(form, fieldsOf(form), { put: (notice) => $('h2', form).after(notice), chosen });

/** Keep `next` for later, and only bring its values. `bring` makes a form from one version of the server into another. */
export function hold(form, before, next, bring) {
  // The version that is sent is one whose values the person has seen. A question without fields is about the version that
  // it was asked about.
  const settle = () => {
    const { meanwhile, next } = held.get(form);
    if (meanwhile.fields.length && !meanwhile.asked.length) form.elements.version.value = next.elements.version.value;
  };
  const it = held.get(form) ?? { before, meanwhile: meanwhileOf(form, settle) };
  Object.assign(it, { next, bring });
  held.set(form, it);
  it.meanwhile.arrived(next);
  settle();
}

/** Bring a form that was kept as it was up to date. */
export function release(form) {
  const it = held.get(form);
  if (!it) return;
  held.delete(form);
  it.meanwhile.close();
  it.bring(form, it.before, it.next);
}

document.addEventListener('input', ({ target }) => held.get(target.form)?.meanwhile.typed());

const lost = new WeakSet();
/** Whether it's only still on the page for the window that is open in it. */
export const isLost = (node) => lost.has(node);

/** The server has no `node` any more. When someone has a window open in it that asks to stay, the window stays with what was
 * written, and says so. Gives whether it does. */
export function lose(node) {
  if (node.nodeType !== Node.ELEMENT_NODE) return false;
  const open = 'dialog[open][data-stays]';
  const dialog = node.matches(open) ? node : $(open, node);
  if (!dialog) return false;
  lost.add(node);
  // Nothing of it is seen but the window, and nothing finds it by its name.
  for (let at = dialog; at !== node; at = at.parentElement) {
    for (const beside of at.parentElement.children) if (beside !== at) beside.hidden = true;
    at.parentElement.removeAttribute('class');
    at.parentElement.dataset.lost = '';
  }
  delete node.dataset.key;
  dialog.removeAttribute('id');
  dialog.addEventListener('close', () => node.remove());
  const form = $('form', dialog);
  const meanwhile = held.get(form)?.meanwhile ?? meanwhileOf(form);
  held.delete(form);
  const [first] = form.querySelectorAll('[command="close"]');
  for (const button of form.querySelectorAll('button')) {
    if (button.getAttribute('command') === 'close') {
      button.removeAttribute('command');
      button.addEventListener('click', () => dialog.close());
    } else if (button.type === 'submit') {
      if (button === document.activeElement) first.focus();
      [button.disabled, button.hidden] = [true, true];
    }
  }
  meanwhile.gone();
  return true;
}

// A window that is closed forgets what was typed in it, and shows the newest the next time.
document.addEventListener('close', ({ target }) => {
  for (const form of target.querySelectorAll('form')) {
    if (!form.elements.version || isOpen(form)) continue;
    form.reset();
    release(form);
  }
}, { capture: true });
