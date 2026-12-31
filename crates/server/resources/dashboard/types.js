// The page of a content type: adding fields, choosing one, and what is done to it with buttons and keys. Dragging, the settings and
// sending have files of their own.
import { $, stay } from './menus-sending.js';
import { refresh } from './refresh.js';
import { add, cardsIn, holderOf, show, showChosen, tell } from './types-dragging.js';
import { announce, cardOf, choose, chosen, edit, point, say, showSteps, step, text } from './types-sending.js';
import { settle } from './types-settings.js';

const zoneOf = (card) => card.closest('[data-zone]');

/** The place that a button names, such as `after:x7k2m9q4ta`. */
function placeOf(at) {
  const [how, id] = at.split(':');
  return { [how]: id || null };
}

/** Where the window with the kinds of field puts what is chosen in it. */
let place = null;

function addAt(at, button) {
  const beside = button.closest('[data-zone]');
  if (beside.dataset.takes === 'kind') {
    add({ label: text('type-new-kind') }, placeOf(at));
    return;
  }
  place = placeOf(at);
  $('#kinds').showModal();
}

const DO = {
  async copy(id) {
    const answer = await edit([{ do: 'duplicate_field', field: id }], ({ made }) => made?.length && point(made[0]));
    if (answer?.made.length) show(cardOf(answer.made[0]));
  },
  async remove(id) {
    const card = cardOf(id);
    const { name } = card.dataset;
    const next = card.nextElementSibling ?? card.previousElementSibling ?? holderOf(zoneOf(card));
    const to = next?.dataset.key;
    const isLive = 'liveField' in card.dataset;
    const isChosen = Boolean(chosen()) && (chosen() === id || card.contains(cardOf(chosen())));
    if (!(await edit([{ do: 'remove_field', field: id }], ({ wrong }) => !wrong && isChosen && point('')))) return;
    say(text(isLive ? 'type-removed-live' : 'type-removed', { name }), { label: text('undo'), run: () => step('undo') });
    ((to && cardOf(to) && $('.card-open', cardOf(to))) || $('[data-zone=""] > [data-add]')).focus({ preventScroll: true });
  },
  up: (id) => move(id, 'up'),
  down: (id) => move(id, 'down'),
};

/** One place up or down, into the list above it, or out of the list that it's in. Nothing when it can't. */
async function move(id, way) {
  const card = cardOf(id);
  const [above, below, holder] = [card.previousElementSibling, card.nextElementSibling, holderOf(zoneOf(card))];
  const { is } = card.dataset;
  // A field in a mixed list goes out of that list, not only out of its kind of row.
  const around = holder?.dataset.is === 'kind' ? holderOf(zoneOf(holder)) : holder;
  const inner = above && [...above.querySelectorAll('[data-zone]')].find((zone) => zone.dataset.takes === is);
  const at = {
    up: above && { before: above.dataset.key },
    down: below && { after: below.dataset.key },
    in: is === 'field' && inner && { end_of: inner.dataset.zone },
    out: is === 'field' && around && { after: around.dataset.key },
  }[way];
  if (at && (await edit([{ do: 'move_field', field: id, at }]))) tell(id);
  cardOf(id)?.querySelector('[data-grip]').focus({ preventScroll: true });
}

document.addEventListener('click', async (event) => {
  const { target } = event;
  if (event.button || event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
  const link = target.closest('[data-choose]');
  if (link) {
    event.preventDefault();
    const { choose: id } = link.dataset;
    const was = chosen();
    link.closest('dialog')?.close();
    await choose(id);
    // From the keyboard, where some browsers count a click too, one goes on in the settings, and back to the card from there.
    if (!id) cardOf(was)?.querySelector('.card-open').focus({ preventScroll: true });
    else if (!event.detail || event.pointerType === '') $('#set-label')?.focus();
    showChosen();
    return;
  }
  const at = target.closest('[data-add]');
  if (at) {
    at.closest('[popover]')?.hidePopover();
    addAt(at.dataset.add, at);
    return;
  }
  const kind = target.closest('[data-new]');
  if (kind) {
    const isInWindow = kind.closest('dialog');
    isInWindow?.close();
    const id = chosen();
    // Beside the form it's put after what is chosen, or last.
    const after = !isInWindow && id && cardOf(id)?.dataset.is === 'field' ? { after: id } : { end_of: null };
    await add(JSON.parse(kind.dataset.new), isInWindow ? place : after);
    return;
  }
  const act = target.closest('[data-do]');
  if (act) {
    act.closest('[popover]')?.hidePopover();
    DO[act.dataset.do](act.closest('.form-card')?.dataset.key ?? chosen());
    return;
  }
  const back = target.closest('[data-bring-back]');
  if (back) {
    edit([{ do: 'bring_back', field: back.dataset.bringBack }]);
    return;
  }
  if (target.closest('[data-main-picture]')) edit([{ do: 'change_field', field: chosen(), set: { name: 'main_picture' } }]);
  for (const way of ['undo', 'redo']) if (target.closest(`[data-${way}]`)) step(way);
});

// What was done last is part of what is published, and the page says then what publishing takes away.
let isUpToDate = false;
document.addEventListener('click', async (event) => {
  if (isUpToDate || !event.target.closest?.('[data-publish]')) return;
  event.preventDefault();
  event.stopPropagation();
  await stay(refresh);
  isUpToDate = true;
  $('[data-publish]')?.click();
  isUpToDate = false;
}, { capture: true });

const ARROWS = { ArrowUp: 'up', ArrowDown: 'down', ArrowLeft: 'out', ArrowRight: 'in' };
document.addEventListener('keydown', (event) => {
  const { key, target } = event;
  const isWriting = target.matches?.('input:not([type="checkbox"]), textarea, select');
  if ((event.ctrlKey || event.metaKey) && !event.altKey && key.toLowerCase() === 'z' && !isWriting) {
    event.preventDefault();
    step(event.shiftKey ? 'redo' : 'undo');
    return;
  }
  if (event.ctrlKey || event.metaKey || event.altKey) return;
  const grip = target.closest?.('.form-card [data-grip]');
  if (grip && ARROWS[key]) {
    event.preventDefault();
    move(grip.closest('.form-card').dataset.key, ARROWS[key]);
  }
  if (key === 'Escape' && chosen() && !document.querySelector('dialog[open], :popover-open') && target.closest?.('[data-settings], .form-card')) {
    const was = chosen();
    choose('').then(() => cardOf(was)?.querySelector('.card-open').focus({ preventScroll: true }));
  }
});

addEventListener('popstate', () => stay(refresh).then(showChosen));

function isHere() {
  showSteps();
  settle();
  // Somebody else took away what is chosen here.
  if ($('[data-field-gone]') && !isTold) announce(text('type-someone-removed'));
  isTold = Boolean($('[data-field-gone]'));
}
let isTold = false;
document.addEventListener('refreshed', isHere);
document.addEventListener('settled', isHere);
isHere();
$('.type-frame').inert = false;
// Not before the styles are there: without them the form is much longer, and what is chosen is somewhere else.
if (document.readyState === 'complete') showChosen();
else addEventListener('load', showChosen, { once: true });
