// Sends what somebody does to a content type, one edit after the other, and brings the page up to date.
//
// The address says which field is chosen, so the server draws its settings, and going back in the browser goes back here too.
// Every change can be taken back. The steps are kept for this window, also when the page is loaded again.
import { $, stay } from './menus-sending.js';
import { refresh } from './refresh.js';

const { page: address, type, texts: words } = $('[data-type]').dataset;
const texts = JSON.parse(words);
export const text = (name, gaps = {}) => texts[name].replace(/\{(\w+)\}/g, (_, gap) => gaps[gap] ?? '');

export const cardOf = (id) => $(`.form-card[data-key="${CSS.escape(id)}"]`);
export const chosen = () => new URLSearchParams(location.search).get('field') ?? '';
export const announce = (words) => ($('[data-moved]').textContent = words);

const KEY = `componentor type ${type}`;
const steps = JSON.parse(sessionStorage.getItem(KEY) ?? '{"undo":[],"redo":[]}');
function keep() {
  sessionStorage.setItem(KEY, JSON.stringify(steps));
  showSteps();
}
export function showSteps() {
  for (const kind of ['undo', 'redo']) for (const button of document.querySelectorAll(`[data-${kind}]`)) button.disabled = !steps[kind].length;
}

export const say = (words, action) => $('c-toasts').show(words, action);

/** What the server says to it, or nothing when it couldn't be reached. */
async function ask(action, fields) {
  // It arrives, also when the page is left meanwhile.
  const answer = await fetch(`${address}/${action}`, { method: 'POST', body: new URLSearchParams([...fields, ['by_script', 'yes']]), keepalive: true }).catch(() => null);
  const json = answer?.ok && (await answer.json().catch(() => null));
  // They aren't signed in any more, may not do this now, or have done too much. The page says so.
  if (answer && !json) location.reload();
  return json || null;
}

/** What came of it: false when it wasn't done. */
function heard(answer) {
  if (answer.gone) location.reload();
  if (answer.wrong) say(answer.wrong);
  else if (answer.over?.length) say(answer.over.join(' '));
  return !answer.gone && !answer.wrong;
}

/** Change the draft. The edits can be a function, which is asked when it's their turn. `then` gets what came of it, before the page is up to date. Gives the same, or nothing when it wasn't done. */
export function edit(edits, then) {
  return stay(async () => {
    // What was said before isn't about what is here now.
    $('.app-content > .notice')?.remove();
    const answer = await ask('edit', [['edits', JSON.stringify(typeof edits === 'function' ? edits() : edits)]]);
    if (!answer) {
      say(text('type-not-saved'), { label: text('try-again'), run: () => edit(edits, then) });
      return null;
    }
    const isDone = heard(answer);
    if (answer.change) {
      steps.undo.push(answer.change);
      steps.redo = [];
      keep();
    }
    then?.(answer);
    await renew();
    return isDone ? answer : null;
  });
}

/** Take back the last thing that was done here, or do it again. */
export function step(kind) {
  const other = kind === 'undo' ? 'redo' : 'undo';
  return stay(async () => {
    const change = steps[kind].at(-1);
    if (!change) return;
    const answer = await ask('undo', [['change', change]]);
    if (!answer) {
      say(text('type-not-saved'), { label: text('try-again'), run: () => step(kind) });
      return;
    }
    steps[kind].pop();
    const isDone = heard(answer);
    if (isDone && answer.change) steps[other].push(answer.change);
    keep();
    // What is taken back can put the field that has the focus in another list, where it's drawn again.
    const { activeElement } = document;
    const card = activeElement.closest('.form-card')?.dataset.key;
    await renew();
    if (card && !activeElement.isConnected) $('[data-grip]', cardOf(card) ?? $('.form-card'))?.focus({ preventScroll: true });
    if (isDone && !answer.over.length) say(text(kind === 'undo' ? 'undone-step' : 'redone-step'));
  });
}

/** Bring the page up to date. What was sent may have changed nothing, and then the settings still say what is so. */
async function renew() {
  await refresh();
  document.dispatchEvent(new Event('settled'));
}

/** Say in the address which field is chosen. */
export function point(id) {
  const was = chosen();
  if (id === was) return;
  history[id && !was ? 'pushState' : 'replaceState'](null, '', id ? `${address}?field=${encodeURIComponent(id)}` : address);
  // The frame doesn't wait for the settings.
  for (const card of document.querySelectorAll('.form-card')) card.classList.toggle('is-chosen', card.dataset.key === id);
  // They are still those of another field, so nobody writes in them.
  $('[data-settings]').inert = true;
}

export function choose(id) {
  point(id);
  return stay(renew);
}

/** Send something right away, because the page is about to be gone. */
export const sendNow = (edits) => ask('edit', [['edits', JSON.stringify(edits)]]);
