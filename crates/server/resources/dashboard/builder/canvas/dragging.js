
// ---- Dragging. The ghost is on the page around this one, so that it can be anywhere on the screen. What is here is told where
// the pointer is, says where it would land, and scrolls at the edges.

const [START, EDGE, FASTEST, HOLD] = [5, 64, 20, 380];
let drag = null;
let turning = 0;

/** How fast to scroll with the pointer here: the closer to the edge, the faster. */
function speed(y) {
  if (y < EDGE) return -Math.min(1, (EDGE - y) / EDGE) * FASTEST;
  if (y > innerHeight - EDGE) return Math.min(1, (y - innerHeight + EDGE) / EDGE) * FASTEST;
  return 0;
}

function turn() {
  turning = 0;
  if (!drag?.at) return;
  const was = scrollY;
  scrollBy({ top: speed(drag.at.y), behavior: 'instant' });
  if (scrollY === was) return;
  land(placeAt(drag.at.x, drag.at.y, drag.type));
  turning = requestAnimationFrame(turn);
}

function land(place) {
  const isSame = place && drag.place && place.holder === drag.place.holder && place.before === drag.place.before;
  drag.place = place;
  showPlace(place);
  if (!isSame) tell('place', { at: place && toAt(place) });
}

/** The pointer is here now. Outside the frame there's no place, unless what is dragged comes from the page itself. */
function dragOver(x, y) {
  if (!drag) return;
  const isBeside = x < 0 || y < 0 || x > innerWidth || y > innerHeight;
  if (isBeside && !drag.element) {
    drag.at = null;
    if (drag.place) land(null);
    return;
  }
  drag.at = { x, y };
  land(placeAt(x, y, drag.type));
  if (speed(y) && !turning) turning = requestAnimationFrame(turn);
}

function beginDrag(type, element = null, within = null) {
  stopWriting();
  drag = { type, element, within, place: null, at: null };
  document.documentElement.classList.add('is-dragging');
  if (element) element.dataset.lifted = '';
  draw();
}

function endDrag(isDone) {
  if (!drag) return;
  const { element, place, isByKeys } = drag;
  if (element) delete element.dataset.lifted;
  isToolFocused ||= Boolean(isByKeys);
  drag = null;
  document.documentElement.classList.remove('is-dragging');
  showPlace(null);
  drawAgain();
  tell('dropped', { id: idOf(element), at: isDone && place ? toAt(place) : null });
}

/** With the arrows, it goes through every place in turn. */
function stepDrag(by) {
  const all = placesFor(drag.type);
  const { element, place } = drag;
  const next = element && (inside(holderOf(element))[inside(holderOf(element)).indexOf(element) + 1] ?? null);
  const now = place ?? (element ? { holder: holderOf(element), before: next } : null);
  const index = all.findIndex((one) => one.holder === now?.holder && one.before === now?.before);
  const to = all[index < 0 ? (by > 0 ? 0 : all.length - 1) : Math.max(0, Math.min(all.length - 1, index + by))];
  if (!to) return;
  (to.before ?? inside(to.holder).at(-1) ?? to.holder).scrollIntoView({ block: 'center', behavior: 'instant' });
  land(to);
  const { left, top, width } = line.getBoundingClientRect();
  tell('moved', { x: left + Math.min(width / 2, 40), y: top });
}

/** Lift an element, with everything that is in it. */
function lift(element, x, y, isByKeys = false) {
  beginDrag(typeOf(element), element);
  drag.isByKeys = isByKeys;
  tell('lifted', { id: idOf(element), isByKeys: Boolean(drag.isByKeys), width: element.getBoundingClientRect().width, x, y });
}

/** With the keyboard, the arrows carry it, Enter lets it go, and Escape leaves it where it was. */
function liftByKeys(element) {
  const { left, top } = element.getBoundingClientRect();
  lift(element, left + 20, top + 8, true);
  stepDrag(0);
}

/** The pointer that is down, and what it can drag. */
let down = null;

document.addEventListener('pointerdown', (event) => {
  if (event.button || !event.isPrimary || drag) return;
  const isGrip = event.composedPath().some((one) => one instanceof Element && 'grip' in one.dataset);
  const element = isGrip ? find(state.chosen) : blockOf(event.target);
  if (!element || (writing && !isGrip && writing.element.contains(event.target))) return;
  down = { element, x: event.clientX, y: event.clientY, id: event.pointerId, target: isGrip ? over : element, isGrip };
  // What a mouse does next is heard here, also when its first move is out of the frame. It stays with what was pressed, since
  // that is what a click is about.
  if (event.pointerType === 'mouse') event.composedPath()[0].setPointerCapture(event.pointerId);
  if (event.pointerType !== 'mouse' && !isGrip) {
    // A finger that moves scrolls the page. One that stays lifts what is under it.
    down.isWaiting = true;
    down.hold = setTimeout(() => {
      if (!down) return;
      down.isWaiting = false;
      navigator.vibrate?.(10);
      begin(down.x, down.y);
    }, HOLD);
  }
});

// What is lifted in the panel or the tree is followed by the page around this one, which hears a person's mouse wherever it
// goes. Something else that moves the pointer, such as an AI tool in a browser that keeps this frame in a process of its own,
// may be heard only by what is under the pointer, and that is here. So it's followed here as well, whoever hears it. When both
// hear something, what happened last counts, and not what was told last.

/** Where a pointer that was pressed outside is now, whether it's up again, and when that was. */
let visitor = null;
let isPressedHere = false;
document.addEventListener('pointerdown', () => { isPressedHere = true; }, { capture: true });

/** A pointer moved or came up that didn't press anything here, as far as `down` knows. */
function visit({ type, pointerType, isPrimary, buttons, clientX: x, clientY: y }) {
  const isUp = type === 'pointerup' || !buttons;
  const isOurs = isPressedHere;
  if (isUp) isPressedHere = false;
  if (pointerType === 'touch' || !isPrimary) return;
  const isCarried = drag?.isFromOutside;
  if (!isCarried && (isOurs || (type !== 'pointerup' && isUp && (!visitor || visitor.isUp)))) return;
  visitor = { x, y, isUp, when: Date.now() };
  tell('visited', visitor);
  if (isCarried) follow();
}

/** What is carried is where the visitor is, and lands there when that is up. */
function follow() {
  const { x, y, isUp } = visitor;
  dragOver(x, y);
  if (isUp) endDrag(true);
}

/** Something was lifted outside, with a press at `since`. The pointer may be here with it already, or even be up again. */
function carry(since) {
  drag.isFromOutside = true;
  if (visitor?.when >= since) follow();
  else visitor = null;
}

/** The page around this one heard at `when` where the pointer was. */
function carriedOver({ x, y, when }) {
  if (!(visitor?.when > when)) dragOver(x, y);
}

function begin(x, y) {
  down.isLifted = true;
  try {
    down.target.setPointerCapture(down.id);
  } catch { /* The finger is up already, and that is heard next. */ }
  lift(down.element, x, y);
  dragOver(x, y);
}

document.addEventListener('pointermove', (event) => {
  const { clientX: x, clientY: y } = event;
  if (!down) {
    visit(event);
    if (drag || event.pointerType !== 'mouse') return;
    const under = blockOf(event.target);
    if (under === hovered) return;
    hovered = under;
    drawAgain();
    return;
  }
  if (event.pointerId !== down.id) return;
  if (!event.buttons) {
    // It was let go where nobody could hear it.
    isPressedHere = false;
    release();
    endDrag(false);
    return;
  }
  if (!down.isLifted) {
    if (Math.hypot(x - down.x, y - down.y) < START) return;
    if (down.isWaiting) {
      release();
      return;
    }
    begin(x, y);
  }
  tell('moved', { x, y });
  dragOver(x, y);
});

function release() {
  clearTimeout(down?.hold);
  down = null;
}
for (const [name, isDone] of [['pointerup', true], ['pointercancel', false]]) {
  document.addEventListener(name, (event) => {
    if (!down && isDone) visit(event);
    isPressedHere = false;
    if (event.pointerId !== down?.id) return;
    const { isLifted } = down;
    release();
    if (!isLifted) return;
    // It was a drag, and not a press on what is under the pointer now.
    isPressed = true;
    setTimeout(() => { isPressed = false; });
    endDrag(isDone);
  });
}
let isPressed = false;
/** Everything stays where it was, and nothing is pressed when the pointer that carried it is let go after that. */
function cancelDrag() {
  if (down) {
    isPressed = true;
    document.addEventListener('pointerup', () => setTimeout(() => { isPressed = false; }), { once: true });
  }
  release();
  endDrag(false);
}
// A page doesn't scroll under a finger that carries something.
document.addEventListener('touchmove', (event) => drag && event.preventDefault(), { passive: false });
document.addEventListener('contextmenu', (event) => (drag || down?.isWaiting) && event.preventDefault());
document.addEventListener('dragstart', (event) => event.preventDefault());
document.documentElement.addEventListener('pointerleave', () => {
  hovered = null;
  drawAgain();
});
