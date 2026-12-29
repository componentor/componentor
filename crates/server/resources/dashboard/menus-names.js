// The names of an item, in the window that it's edited in. One that has no name of its own follows the title of what it leads
// to: the title stands there with a button to write another, and next to a name of its own is a button to go back.
import { $ } from './menus-sending.js';

/** What a field followed before somebody chose something else in the window. */
const before = new WeakMap();
const fields = (form) => [...form.querySelectorAll('[data-name-field]')];

/** Show each name as what it is. `isWriting` is for one that somebody is about to write. */
function show(field, isWriting = false) {
  field.toggleAttribute('data-follows', 'mayFollow' in field.dataset && !$('input', field).value.trim() && !isWriting);
}

/** What the names of a form follow from now on: the title in the main language, or nothing. In the others it's known when
 * it's saved. */
export function follow(form, title) {
  fields(form).forEach((field, index) => {
    if (!before.has(field)) before.set(field, 'mayFollow' in field.dataset ? field.dataset.title : null);
    put(field, index && title !== null ? '' : title);
  });
}

function put(field, title) {
  field.toggleAttribute('data-may-follow', title !== null);
  field.dataset.title = title ?? '';
  for (const place of field.querySelectorAll('[data-its-title]')) place.textContent = field.dataset.title;
  show(field);
}

/** What was chosen is saved, so nothing goes back to what was before. The page can have the new titles before the window says that
 * it's closed. */
export const keep = (form) => fields(form).forEach((field) => before.delete(field));

/** A name that is the title isn't one of its own. */
export function settle(form) {
  for (const field of fields(form)) {
    const input = $('input', field);
    if (field.dataset.title && input.value.trim() === field.dataset.title) input.value = '';
    show(field);
  }
}

document.addEventListener('click', ({ target }) => {
  const button = target.closest?.('[data-write], [data-follow]');
  if (!button) return;
  const field = button.closest('[data-name-field]');
  const [input, isWriting] = [$('input', field), button.matches('[data-write]')];
  input.value = isWriting ? field.dataset.title : '';
  show(field, isWriting);
  input.dispatchEvent(new Event('input', { bubbles: true }));
  if (isWriting) input.select();
  (isWriting ? input : $('[data-write]', field)).focus();
});
document.addEventListener('written', ({ target }) => target.closest('[data-name-field]') && show(target.closest('[data-name-field]')));
document.addEventListener('reset', ({ target }) => {
  for (const field of fields(target)) {
    if (before.has(field)) put(field, before.get(field));
    before.delete(field);
  }
  // The fields have what they had before only after this event.
  queueMicrotask(() => fields(target).forEach((field) => show(field)));
});
