// The page Menus. Every change is a form of the page. This sends the forms without leaving it, and moves items with the
// arrow keys. Dragging them and choosing what they lead to have files of their own.
import './menus-dragging.js';
import { keep, settle } from './menus-names.js';
import './menus-picker.js';
import './menus-uploads.js';
import { $, fieldsOf, rowOf, send, tell } from './menus-sending.js';

/** Say in a window what was wrong with what it has, where the person looks. */
function complain(form, text) {
  const line = $('[data-wrong]', form) ?? Object.assign(document.createElement('p'), { className: 'error', role: 'alert' });
  line.dataset.wrong = '';
  line.textContent = text;
  $('.dialog-end', form).before(line);
}

document.addEventListener('submit', async (event) => {
  const { target: form, submitter } = event;
  if (!form.matches('[data-stay]')) return;
  event.preventDefault();
  const { id } = document.activeElement;
  const dialog = form.closest('dialog');
  $('[data-wrong]', form)?.remove();
  settle(form);
  const [what, item] = form.id === 'step' ? submitter.value.split(':') : [];
  // Something is taken away, so the person goes on from what comes after it.
  const next = what === 'remove' && (rowOf(item).nextElementSibling ?? rowOf(item).previousElementSibling)?.dataset.key;
  const isDone = await send(form.action, () => fieldsOf(form, submitter), {
    done: () => {
      keep(form);
      dialog?.close();
    },
    ...(dialog && { wrong: (text) => complain(form, text) }),
  });
  if (document.activeElement === document.body) {
    // What was chosen there is another choice now, and a button that has done all there was to do is gone.
    const to = what === 'remove' ? ((next && $('.tree-open', rowOf(next) ?? undefined)) || $('[data-pick]')) : id && document.getElementById(id);
    (to || $('h1')).focus({ preventScroll: true });
  }
  if (isDone && item && what !== 'copy') tell(item);
});

// What was wrong is about what was sent, and not about what is typed now.
document.addEventListener('input', ({ target }) => target.form && $('[data-wrong]', target.form)?.remove());
document.addEventListener('close', ({ target }) => $('[data-wrong]', target)?.remove(), { capture: true });

// A place shows what is chosen for it at once.
document.addEventListener('change', ({ target }) => target.matches('.menu-choice select') && target.form.requestSubmit());

const KEYS = { ArrowUp: 'up', ArrowDown: 'down', ArrowLeft: 'out', ArrowRight: 'in' };
document.addEventListener('keydown', async (event) => {
  const grip = event.target.closest?.('[data-grip]');
  if (!grip || !KEYS[event.key] || event.ctrlKey || event.metaKey || event.altKey) return;
  event.preventDefault();
  const id = grip.closest('[data-key]').dataset.key;
  if (await send($('#step').action, () => [['do', `${KEYS[event.key]}:${id}`]])) tell(id);
});
