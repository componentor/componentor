// The window where someone chooses what an item leads to, its icon or its picture. It shows the parts of the page for that,
// which works by itself without scripts: `/dashboard/menus/{id}/pick`, `icon` and `picture`.
//
// Something new is in the menu at once, and the window stays open for the next. For an item that's there already, the choice
// goes to the window that it's edited in, and is saved with the rest.
import { follow } from './menus-names.js';
import { $, did, inTurn, noticeOf, point, post, stay } from './menus-sending.js';
import { refresh } from './refresh.js';

/** What the window is open for: the address of its page, `to` as that page knows it, and the field that gets the choice. */
let now = null;
/** What takes back the last thing that was added. */
let undo = null;

const picker = () => $('#picker');
const wanted = () => $('#picker [type=search]').value.trim();

/** What somebody pressed Enter for before its answer was there: the words that are `looked` for, all that was `written` in the
 * field until the last Enter, and the `name` when they wrote that and pressed Enter again. */
let entered = null;
/** What they have written since. Nothing when they went back into what was there, which is then looked for as any other words. */
const since = () => ($('#picker [type=search]').value.startsWith(entered.written) ? $('#picker [type=search]').value.slice(entered.written.length) : null);

/** What somebody holds down among what there is to choose, and those who wait until it's let go. An answer that came in between
 * would take it away from under the finger, and then a browser doesn't count the press, or counts it for what took its place. */
let press = null;
const choosable = (target) => target.closest?.('#picker [data-found] :is(button, a)');
function letGo() {
  const was = press;
  press = null;
  was?.waiting.forEach((goOn) => goOn());
}
/** When nothing is held down any more. */
async function released() {
  while (press) await new Promise((resolve) => press.waiting.push(resolve));
}

/** Whatever is done next also ends a press that nothing came of, such as a long one on a phone. */
const hold = (on) => (on ? (press = { on, waiting: press?.waiting ?? [] }) : letGo());
addEventListener('pointerdown', ({ target, button, isPrimary }) => hold(isPrimary && !button && choosable(target)), { capture: true });
addEventListener('keydown', ({ target, key }) => hold(key === ' ' && choosable(target)), { capture: true });
// Let go somewhere else, it isn't a press. Let go on it, the click comes, for a finger a little later.
addEventListener('pointerup', ({ clientX, clientY }) => press?.on.contains(document.elementFromPoint(clientX, clientY)) || letGo(), { capture: true });
addEventListener('pointercancel', letGo, { capture: true });
addEventListener('click', () => {
  const its = press;
  // What the click does, such as sending a form, comes after everybody has heard it.
  if (its) setTimeout(() => its === press && letGo());
}, { capture: true });
document.addEventListener('close', ({ target }) => target.id === 'picker' && letGo(), { capture: true });

/** The question that hasn't been asked yet, for everyone who wants one meanwhile. */
let next = null;

/** Ask for what there is to choose, once what was asked before is answered. */
function load() {
  next ??= inTurn(async () => {
    next = null;
    if (!picker()?.open) return;
    const its = now;
    const query = new URLSearchParams({ to: now.to, find: entered?.looked ?? wanted() });
    const answer = await fetch(`${now.address}?${query}`, { headers: { 'x-by-itself': '1' }, cache: 'no-store' }).catch(() => null);
    if (answer?.ok && !answer.redirected) {
      const page = new DOMParser().parseFromString(await answer.text(), 'text/html');
      await released();
      if (now === its && picker()?.open) show(page);
    } else if (answer) picker()?.close(); // It isn't there to be changed any more.
  });
  return next;
}

/** The field that the window is open for: `leads`, `icon` or `picture`. For something new, and when it's closed, there is none. */
export const forWhat = () => (picker()?.open && now.field?.name) || '';
/** Ask once more for what there is to choose. */
export const again = load;
/** What the window is open for, if it's a picture. */
export const forPicture = () => (picker()?.open && now.field?.name === 'picture' ? now : null);

/** Choose a picture that was just uploaded for what the window was open for then. */
export async function choosePicture({ id, name }, its, isOld) {
  if (forPicture() !== its) return;
  // The newest come first. One that was there before is found by its name.
  $('#picker [type=search]').value = isOld ? name : '';
  await load();
  if (forPicture() === its) $(`#picker [data-choice][value="${id}"]`)?.click();
}

/** The form for the address that was looked for, when the answer to that is here. */
const addressFor = (looked) => [$('#picker section .pick-address:has([name=address])')].find((form) => form && $('[name=find]', form).value.trim() === looked);

/** Whoever has written an address goes on with its name, and then adds it. One for an item that is there has a name already.
 * The cursor moves with the same press of Enter. While the answer is on its way, nobody knows yet whether it's an address, so
 * what is written meanwhile waits in the field for words, and becomes the name when it is one. */
async function goOn() {
  const search = $('#picker [type=search]');
  if (entered) {
    if (entered.name !== null || !since().trim()) return;
    entered.name = since();
    entered.written = search.value;
    return;
  }
  const looked = wanted();
  const there = addressFor(looked);
  if (there) {
    nameIt(there, '');
    return;
  }
  search.setSelectionRange(search.value.length, search.value.length);
  const its = { looked, written: search.value, name: null };
  entered = its;
  await load();
  if (entered !== its) return;
  const more = since();
  entered = null;
  if (!picker()?.open) return;
  const form = addressFor(looked);
  if (!form) {
    if (wanted() !== looked) load();
    return;
  }
  search.value = looked;
  nameIt(form, its.name ?? more, its.name !== null);
  // This is about the next thing already.
  if (its.name !== null) search.value = more;
}

/** Go on in the form of an address with the `name` that was written until now, and send it when that `isAll`. */
function nameIt(form, name, isAll = false) {
  if (form.matches('[data-choice]')) {
    form.requestSubmit();
    return;
  }
  const field = $('#pick-name', form);
  if (name.trim()) field.value = name;
  if (isAll) form.requestSubmit();
  else if (name.trim()) field.focus();
  else field.select();
}

/** Send something, and show what there is to choose after it. `read` is asked when it's its turn, because each thing goes
 * after the one before it. */
function change(address, read) {
  const [its, looked, search] = [now, wanted(), $('#picker [type=search]')];
  // On a phone, the keyboard would cover what there is to choose, unless it's there already.
  const isTyping = matchMedia('(pointer: fine)').matches || Boolean(document.activeElement?.matches('#picker .input'));
  stay(async () => {
    const page = await post(address, read());
    if (!page) return;
    const notice = noticeOf(page);
    if (notice?.about) its.added.push(notice.about);
    await released();
    // The window is closed, or open for something else.
    if (now !== its || !picker()?.open) return;
    now.to = $('[data-find] [name=to]', page).value;
    say(notice);
    // Someone may look for something else by now.
    const isSame = wanted() === looked;
    if (isSame) {
      search.value = $('[data-find] [type=search]', page).value;
      show(page);
    } else load();
    // Something is added, and the next thing is looked for. What was written stands ready to be written over.
    if (notice?.about && isTyping && (isSame || document.activeElement !== search)) search.select();
    refresh();
  });
}

function say(notice) {
  $('#picker [data-picked]').textContent = notice?.text ?? '';
  undo = notice?.undo ?? null;
  const button = $('#picker [data-unpick]');
  if (button === document.activeElement && !undo) picker().focus();
  button.hidden = !undo;
}

/** The part of a pixel that the list couldn't scroll last time, and where it was then. Some browsers scroll by whole ones only, and
 * many small parts would become a step that somebody sees. */
let rest = { at: 0, by: 0 };

/** Bring what `page` has to the window. The person stays where they are in it. */
function show(page) {
  const [found, theirs] = [$('#picker [data-found]'), $('[data-found]', page)];
  for (const part of ['[data-heading]', '[data-place]']) $(part, picker()).textContent = $(part, page).textContent;
  const asks = $('[type=search]', page);
  if (asks) ask(asks.placeholder, asks.hasAttribute('aria-describedby'));
  if (found.innerHTML === theirs.innerHTML) return;
  const { activeElement } = document;
  const typed = [...found.querySelectorAll('.input')].filter(({ value, defaultValue }) => value !== defaultValue);
  const here = found.contains(activeElement) && (activeElement.id ? `#${activeElement.id}` : `[value="${CSS.escape(activeElement.value)}"]`);
  const before = found.scrollTop;
  const seen = before > 0 && firstSeen(found);
  found.replaceChildren(...theirs.childNodes);
  for (const { id, value } of typed) if ($(`#${id}`, found)) $(`#${id}`, found).value = value;
  if (here) ($(here, found) ?? picker()).focus({ preventScroll: true });
  // What others brought above it moves nothing of what somebody looks at.
  const there = seen && $(seen.key, found);
  if (!there) return;
  const wanted = seen.top - (rest.at === before ? rest.by : 0);
  found.scrollTop += topOf(there) - wanted;
  const by = topOf(there) - wanted;
  rest = { at: found.scrollTop, by: Math.abs(by) < 1 ? by : 0 };
}

const topOf = (one) => one.getBoundingClientRect().top;

/** The first choice in the list that can be seen, and where it is. */
function firstSeen(found) {
  const edge = topOf(found);
  const one = [...found.querySelectorAll('[data-choice][value]')].find((choice) => choice.getBoundingClientRect().bottom > edge);
  return one && { key: `[data-choice][value="${CSS.escape(one.value)}"]`, top: topOf(one) };
}

/** What the field asks for, and whether the help beside it is about that. */
function ask(what, isHelped) {
  const field = $('[type=search]', picker());
  field.placeholder = what;
  field.setAttribute('aria-label', what);
  $('.help', field.form).hidden = !isHelped;
}

document.addEventListener('click', (event) => {
  const link = event.target.closest?.('[data-pick]');
  if (!link || event.ctrlKey || event.metaKey || event.shiftKey) return;
  event.preventDefault();
  now = { address: new URL(link.href).pathname, to: link.dataset.pick, field: link.closest('[data-chosen]') && $('input', link.closest('[data-chosen]')), added: [] };
  const dialog = picker();
  $('[type=search]', dialog).value = '';
  entered = null;
  $('[data-found]', dialog).replaceChildren();
  $('[data-heading]', dialog).textContent = link.dataset.heads ?? dialog.dataset.heads;
  $('[data-place]', dialog).textContent = '';
  $('[data-if-new]', dialog).hidden = Boolean(now.field);
  for (const name of ['picture', 'icon']) {
    const place = $(`[data-if-${name}]`, dialog);
    if (place) place.hidden = now.field?.name !== name;
  }
  ask(link.dataset.asks ?? dialog.dataset.asks, !['picture', 'icon'].includes(now.field?.name));
  say(null);
  dialog.showModal();
  // On a phone, the keyboard would cover what there is to choose.
  if (matchMedia('(pointer: fine)').matches) $('[type=search]', dialog).focus();
  else dialog.focus();
  load();
});

document.addEventListener('input', ({ target }) => {
  if (!target.closest('#picker [data-find]')) return;
  if (entered && since() === null) entered = null;
  load();
});
document.addEventListener('live', () => picker()?.open && load());

document.addEventListener('submit', (event) => {
  const { target: form, submitter } = event;
  if (!form.closest('#picker')) return;
  event.preventDefault();
  if (form.matches('[data-find]')) {
    goOn();
    return;
  }
  const fields = new FormData(form, submitter);
  const choice = [submitter, form].find((one) => one?.matches('[data-choice]'));
  if (choice) {
    choose(now.field, { value: fields.get(now.field.name), address: fields.get('address'), ...choice.dataset });
    picker().close();
    return;
  }
  change(form.getAttribute('action'), () => {
    fields.set('to', now.to);
    return fields;
  });
});

// The second click of a double click isn't about something else than the first.
document.addEventListener('click', (event) => {
  if (event.detail > 1 && event.target.closest?.('#picker [data-found] button')) event.preventDefault();
}, { capture: true });

document.addEventListener('click', ({ target }) => {
  if (!target.closest?.('#picker [data-unpick]') || !undo) return;
  const { address, fields } = undo;
  say(null);
  change(address, () => fields);
});

document.addEventListener('close', ({ target }) => {
  if (target.id !== 'picker') return;
  const [{ added }, didThen] = [now, did];
  // The last of them may still be on its way.
  inTurn(refresh).then(() => point(added, didThen));
}, { capture: true });

// What was chosen, in the window that the item is edited in. The field has it as the server knows it, and what it is in words
// and how it looks are beside it.

/** What the values of a field are in words, besides the one that the server put there. */
const known = new WeakMap();
/** What has no title for the names to follow. */
const hasTitle = ({ value }) => !['address', 'heading'].includes(value);

function learn(field, { says, drawn }) {
  if (!known.has(field)) known.set(field, new Map());
  known.get(field).set(field.value, { says, drawn });
}

function showChosen(field) {
  const { says, drawn } = (field.value !== field.defaultValue && known.get(field)?.get(field.value)) || field.dataset;
  const place = field.closest('[data-chosen]');
  $('bdi', place).textContent = says;
  $('[data-drawing]', place).replaceChildren(...(drawn ? [draw(field.name, drawn)] : []));
  const { form } = field;
  if (field.name === 'icon') $('[data-if-icon]', form).hidden = !field.value;
  if (field.name !== 'leads') return;
  $('[data-if-address]', form).hidden = field.value !== 'address';
  $('[data-if-title]', form).hidden = !hasTitle(field);
  $('[data-if-leads]', form).hidden = field.value === 'heading';
}

let drawings = 0;
/** What was chosen, as it looks: a picture at its address, the SVG of an icon as the server has made it, or the sign of where an
 * item leads. */
function draw(name, at) {
  if (name === 'picture') return Object.assign(new Image(), { src: at, alt: '' });
  // One of the dashboard's own is on the page already. One that somebody brought has names inside, for example of a
  // gradient, and they are others each time that it's on the page.
  drawings += 1;
  const one = name === 'leads' ? `<svg class="icon" aria-hidden="true"><use href="${at}"/></svg>` : at.replaceAll('drawn-', `drawn-${drawings}-`);
  return document.importNode(new DOMParser().parseFromString(one, 'text/html').body.firstChild, true);
}

function choose(field, choice) {
  const { form } = field;
  field.value = choice.value;
  learn(field, choice);
  if (field.name === 'leads') {
    if (choice.value === 'address') form.elements.address.value = choice.address;
    const names = [...form.elements].filter(({ name }) => name.startsWith('name:'));
    // It has no title to follow, so it keeps the name that it showed until now.
    if (!hasTitle(field) && names.every(({ value }) => !value.trim())) names[0].value = form.dataset.item;
    follow(form, hasTitle(field) ? choice.title : null);
  }
  showChosen(field);
  field.dispatchEvent(new Event('input', { bubbles: true }));
}

document.addEventListener('written', ({ target, detail }) => {
  if (!target.matches('[data-chosen] input')) return;
  learn(target, detail);
  showChosen(target);
  if (target.name === 'leads') follow(target.form, hasTitle(target) ? detail.title : null);
});

// The fields have what they had before only after this event.
document.addEventListener('reset', ({ target }) => {
  if (!target.matches('[data-item]')) return;
  queueMicrotask(() => target.querySelectorAll('[data-chosen] input').forEach(showChosen));
});
