
// ---- How things move. Here all of it is seen at once, and nothing moves by itself or under the pointer. A button plays it: what
// comes into view does that again, and what somebody would point at is as if they did.

const MOVES = '.m-seen, .m-lift, .m-tint, .m-slow, .c-progress';
/** What one at a time comes into view, as `core/motion/seen.js` has it. */
const COMING = '.m-seen:not(.m-each, .m-rows), .m-each > :not([class^="b-"]), .m-rows > :is(ul, ol) > *';
const isStill = matchMedia('(prefers-reduced-motion: reduce)');

const hasMotion = (element) => !isStill.matches && (element.matches(MOVES) || Boolean(element.querySelector(MOVES)));

/** An element and what is in it, as far as it's one of `which`. */
const allOf = (element, which) => [element, ...element.querySelectorAll('*')].filter((one) => one.matches(which));

/** When everything in it stands still again, also what was stopped before its end. */
const isDone = (element) => Promise.allSettled(element.getAnimations({ subtree: true }).filter(({ timeline }) => timeline === document.timeline).map(({ finished }) => finished));

/** Which time it's played. Whoever presses again sees it from the beginning, and the time before says nothing any more. */
let playing = 0;

function rest() {
  for (const one of page.querySelectorAll('.m-plays, .m-on')) one.classList.remove('m-plays', 'm-on');
}

async function play(element) {
  const now = playing += 1;
  rest();
  if (isStill.matches) return;
  // An animation begins again only when a browser has seen it gone.
  element.getBoundingClientRect();
  const turns = new Map();
  for (const one of allOf(element, COMING)) {
    const holder = one.parentElement;
    const turn = holder.matches('.m-each, .m-rows > *') ? turns.get(holder) ?? 0 : 0;
    turns.set(holder, turn + 1);
    one.style.setProperty('--n', Math.min(turn, 7));
    one.classList.add('m-plays');
  }
  await isDone(element);
  if (now !== playing) return;
  const pointed = allOf(element, '.m-lift, .m-tint, .m-slow, .c-progress');
  for (const one of pointed) one.classList.add('m-on');
  await isDone(element);
  if (now !== playing) return;
  rest();
  await isDone(element);
  if (now === playing) drawAgain();
}
