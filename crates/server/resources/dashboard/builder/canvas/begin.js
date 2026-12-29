// What is inside the frame: the page that somebody builds, and what happens right on it. The files in this folder are one
// script, in the order that `building.rs` has them.
//
// It can't reach anything around the frame, and decides nothing: it says what somebody did, and shows what it's told to.
// So whatever is on a page, now or from a pack of somebody else, can do no more than ask for changes to this page.
//
// `state` is what the page around it has said: which kind of element each is, what every kind can hold, and the words.
const page = document.querySelector('.text');
const state = { types: {}, kinds: {}, texts: {}, chosen: null, scale: 1, held: new Map(), isStale: false };

const tell = (say, more = {}) => parent.postMessage({ say, ...more }, '*');
const say = (name) => state.texts[name] ?? '';

const find = (id) => (id ? page.querySelector(`[data-block="${CSS.escape(id)}"]`) : null);
const idOf = (element) => element?.dataset?.block ?? null;
const typeOf = (element) => state.types[idOf(element)];
const kindOf = (element) => state.kinds[typeOf(element)] ?? {};
/** The element of the page that something is a part of. */
const blockOf = (target) => {
  const element = target instanceof Element ? target : target?.parentElement;
  const found = element?.closest('[data-block]');
  return found && page.contains(found) ? found : null;
};
/** What an element is in: another one, or the page. */
const holderOf = (element) => blockOf(element.parentElement) ?? page;
const inside = (holder) => [...holder.children].filter(idOf);

/** Whether an element of a type can be in this one. The core has the last word, by the same rules. */
function takes(holder, type) {
  const { only_in: onlyIn } = state.kinds[type] ?? {};
  if (holder === page) return !onlyIn;
  const { holds } = kindOf(holder);
  if (onlyIn && !onlyIn.includes(typeOf(holder))) return false;
  return holds === 'anything' || Boolean(holds?.includes(type));
}

const isTurned = () => getComputedStyle(page).direction === 'rtl';
/** Whether what is in it stands beside each other. */
function isAcross(holder) {
  const [first, second] = inside(holder).filter((one) => one.offsetHeight || one.offsetWidth).map((one) => one.getBoundingClientRect());
  if (second) return first.bottom > second.top + 1 && second.bottom > first.top + 1;
  const { display, flexDirection, gridTemplateColumns } = getComputedStyle(holder);
  return display === 'flex' ? flexDirection.startsWith('row') : display === 'grid' && gridTemplateColumns.split(' ').length > 1;
}
