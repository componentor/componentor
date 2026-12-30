// Where a field lands in the form of a content type: one that is there already, or a new one from the panel beside it. How it's
// dragged is in `dragging.js`.
//
// Lists can be in lists. The innermost one under the pointer takes it, if it can: a kind of row only goes into a mixed list.
import { lineAt, made, sorting } from './dragging.js';
import { $ } from './menus-sending.js';
import { refresh } from './refresh.js';
import { announce, cardOf, chosen, edit, point, text } from './types-sending.js';

/** How deep fields can be in each other. */
const DEEPEST = 6;
const box = (element) => element.getBoundingClientRect();
const isIn = ({ top, bottom, left, right }, { clientX, clientY }) => clientX >= left && clientX <= right && clientY >= top && clientY <= bottom;
export const holderOf = (zone) => zone.closest('.form-card');
export const cardsIn = (zone) => [...$('[data-cards]', zone).children];
/** Whether the settings are over the form, because there's no room beside it. */
const narrow = matchMedia('(max-width: 50rem)');
export const isNarrow = () => narrow.matches;
// A window that gets narrow has the settings over the form from then on.
narrow.addEventListener('change', showChosen);

/** Say where a field is now, for whoever can't see it. */
export function tell(id) {
  const card = cardOf(id);
  if (card) announce(text('type-moved', { name: card.dataset.name, where: $('[data-at]', card).textContent }));
}

/** Put something new in the form, and choose it, so that its name is typed next. */
export async function add(field, at) {
  const answer = await edit([{ do: 'add_field', field, at }], ({ made: ids }) => ids?.length && point(ids[0]));
  const card = answer?.made.length && cardOf(answer.made[0]);
  if (!card) return;
  card.classList.add('is-new');
  card.addEventListener('animationend', () => card.classList.remove('is-new'), { once: true });
  show(card);
  // On a phone the keyboard would cover what was just added.
  if (!isNarrow()) $('#set-label')?.select();
}

/** Bring a card into view, above the settings where they cover the form. */
export function show(card) {
  card.scrollIntoView({ block: isNarrow() ? 'start' : 'nearest', behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'instant' : 'smooth' });
}

/** Where the settings cover the form, what they are about is seen above them. */
export function showChosen() {
  const card = isNarrow() && chosen() && cardOf(chosen());
  // The browser would go back to where the page was before, which can be somewhere else.
  history.scrollRestoration = card ? 'manual' : 'auto';
  if (card) show(card);
}

class Landing {
  /** `card` is what moves, or `field` what is new. */
  constructor({ card, field, name }) {
    Object.assign(this, { id: card?.dataset.key, field, name, along: 0 });
    this.line = made('div', 'drop-line is-fixed');
    if (card) this.along = card.querySelectorAll('.form-card').length;
  }

  renewed() {
    return refresh();
  }

  read() {
    this.card = this.id ? cardOf(this.id) : null;
    this.card?.classList.add('is-moving');
    this.takes = this.card?.dataset.is ?? 'field';
    this.depth = Number(this.card?.dataset.depth ?? (/"(repeater|group|flexible_content)"/.test(JSON.stringify(this.field)) ? 1 : 0));
    return !this.id || Boolean(this.card);
  }

  find(at) {
    const zones = [...document.querySelectorAll('[data-zone]')].filter((zone) => zone.dataset.takes === this.takes && !this.card?.contains(zone));
    const far = (zone) => Math.max(box(zone).top - at.clientY, at.clientY - box(zone).bottom, 0);
    // One in another comes after it. What is there already can't be dropped outside.
    const zone = zones.findLast((one) => isIn(box(one), at)) ?? (this.id ? zones.sort((one, other) => far(one) - far(other))[0] : null);
    if (!zone) return { isPossible: false, words: text('type-lands-outside') };
    const others = cardsIn(zone).filter((card) => card !== this.card);
    const index = others.findIndex((card) => at.clientY < box(card).top + box(card).height / 2);
    const place = index < 0 ? others.length : index;
    const isPossible = Number(zone.dataset.level) + this.depth <= DEEPEST;
    return { zone, above: others[place - 1], below: others[place], isPossible, words: isPossible ? null : text('type-lands-deep') };
  }

  show({ zone, above, below, isPossible, words }) {
    this.line.hidden = !isPossible;
    for (const one of document.querySelectorAll('.is-target')) if (one !== zone) one.classList.remove('is-target');
    if (!isPossible) return words;
    zone.classList.add('is-target');
    const { left, width, top } = box(zone);
    // Between two, in the middle of the gap.
    const y = above && below ? (box(above).bottom + box(below).top) / 2 : above ? box(above).bottom : below ? box(below).top : top;
    lineAt(this.line, y, left, width);
    const holder = holderOf(zone);
    const where = above ? text('type-lands-after', { name: above.dataset.name }) : text('type-lands-first');
    return holder ? text('type-lands-in', { name: holder.dataset.name, where }) : where;
  }

  async drop({ zone, above, below, isPossible }) {
    if (!isPossible) return;
    const at = above ? { after: above.dataset.key } : below ? { before: below.dataset.key } : { end_of: zone.dataset.zone || null };
    if (!this.id) await add(this.field, at);
    else if (await edit([{ do: 'move_field', field: this.id, at }])) tell(this.id);
  }

  leave() {
    this.line.remove();
    for (const one of document.querySelectorAll('.is-target')) one.classList.remove('is-target');
  }

  end() {
    if (!this.id) return;
    const card = cardOf(this.id);
    card?.classList.remove('is-moving');
    if (card) $('[data-grip]', card).focus({ preventScroll: true });
  }
}

sorting({
  rows: '.card-row',
  isnt: '.menu-holder, [data-add]',
  lift: (row) => {
    const card = row.closest('.form-card');
    return new Landing({ card, name: card.dataset.name });
  },
});
sorting({ rows: '[data-drags]', isnt: 'input', lift: ({ dataset }) => new Landing({ field: JSON.parse(dataset.new), name: dataset.name }) });
