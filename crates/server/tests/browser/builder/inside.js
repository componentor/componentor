// The part of the drag trial that is in the frame: where something would land, the line that shows it, and scrolling at
// the edges. It knows nothing of the page outside, and can't reach it.
const EDGE = 56;
const FASTEST = 18;

const page = document.querySelector('main');
const line = document.createElement('div');
line.className = 'line';
line.hidden = true;
document.body.append(line);
const tell = (message) => parent.postMessage(message, '*');

let drag = null;
let turning = 0;

const boxes = () => [...page.querySelectorAll('[data-holds]'), page];
const inside = (box) => [...box.children].filter((child) => child !== drag?.element);
const nameOf = (element) => element.dataset.name ?? element.textContent.trim().slice(0, 40);

/** The place that is nearest to a point: in the innermost box there, before the first element whose middle is below. */
function placeAt(x, y) {
  const hit = boxes().find((box) => {
    const { left, right, top, bottom } = box.getBoundingClientRect();
    return !drag.element?.contains(box) && x >= left && x <= right && y >= top && y <= bottom;
  }) ?? page;
  const before = inside(hit).find((child) => {
    const { top, height } = child.getBoundingClientRect();
    return y < top + height / 2;
  });
  return { box: hit, before: before ?? null };
}

function show(place) {
  drag.place = place;
  const { box, before } = place;
  for (const other of boxes()) other.classList.toggle('takes', other === box);
  const all = inside(box);
  const last = all.at(-1);
  const room = box.getBoundingClientRect();
  const top = before ? before.getBoundingClientRect().top - 6 : last ? last.getBoundingClientRect().bottom + 4 : room.top + 8;
  line.style.cssText = `left:${room.left}px;top:${top}px;width:${room.width}px`;
  line.hidden = false;
  tell({ say: 'place', box: box.dataset.name ?? 'page', before: before && nameOf(before), top });
  return { x: room.left, y: top };
}

/** How fast to scroll with the pointer here. The closer to the edge, the faster. */
function speed(y) {
  if (y < EDGE) return -Math.min(1, (EDGE - y) / EDGE) * FASTEST;
  if (y > innerHeight - EDGE) return Math.min(1, (y - innerHeight + EDGE) / EDGE) * FASTEST;
  return 0;
}

function turn() {
  turning = 0;
  if (!drag?.at) return;
  const before = scrollY;
  scrollBy({ top: speed(drag.at.y), behavior: 'instant' });
  if (scrollY === before) return;
  // The page moved under the pointer, so something else is there now.
  show(placeAt(drag.at.x, drag.at.y));
  turning = requestAnimationFrame(turn);
}

function over(x, y) {
  drag.at = { x, y };
  // Next to the frame, nothing is chosen, unless it comes from here: then it stays where it can land.
  const isBeside = x < 0 || x > innerWidth;
  if (isBeside && !drag.element) {
    drag.at = null;
    drag.place = null;
    line.hidden = true;
    return;
  }
  show(placeAt(x, y));
  if (speed(y) && !turning) turning = requestAnimationFrame(turn);
}

function end(isDone) {
  if (!drag) return;
  const { element, place, html } = drag;
  let landed = element;
  if (isDone && place) {
    if (!landed) {
      const made = document.createElement('template');
      made.innerHTML = html;
      landed = made.content.firstElementChild;
      prepare(landed);
    }
    place.box.insertBefore(landed, place.before);
  }
  element?.classList.remove('lifted');
  for (const box of boxes()) box.classList.remove('takes');
  line.hidden = true;
  drag = null;
  tell({ say: 'aloud', text: isDone && place ? `${nameOf(landed)} is in ${place.box.dataset.name ?? 'the page'}` : 'Nothing was moved' });
  if (isDone && place) tell({ say: 'landed', page: order(page) });
}

const order = (box) => [...box.children].map((child) => (child.dataset.holds === undefined ? nameOf(child) : [nameOf(child), ...order(child)]));

/** With the arrows, it goes through every place on the page in turn. */
function step(by) {
  const all = [];
  const walk = (box) => {
    for (const child of inside(box)) {
      all.push({ box, before: child });
      if (child.dataset.holds !== undefined) walk(child);
    }
    all.push({ box, before: null });
  };
  walk(page);
  const now = all.findIndex(({ box, before }) => box === drag.place?.box && before === drag.place.before);
  const place = all[Math.max(0, Math.min(all.length - 1, now + by))];
  (place.before ?? inside(place.box).at(-1) ?? place.box).scrollIntoView({ block: 'nearest', behavior: 'instant' });
  tell({ say: 'moved', ...show(place) });
  tell({ say: 'aloud', text: `${place.before ? `Before ${nameOf(place.before)}` : 'Last'} in ${place.box.dataset.name ?? 'the page'}` });
}

function prepare(element) {
  element.tabIndex = 0;
  let from = null;
  element.addEventListener('pointerdown', (event) => {
    if (event.button || !event.isPrimary || drag) return;
    event.stopPropagation();
    from = { x: event.clientX, y: event.clientY };
    element.setPointerCapture(event.pointerId);
  });
  element.addEventListener('pointermove', (event) => {
    if (!from) return;
    const { clientX: x, clientY: y } = event;
    if (!drag) {
      if (Math.hypot(x - from.x, y - from.y) < 4) return;
      const { left, top, width, height } = element.getBoundingClientRect();
      drag = { element };
      element.classList.add('lifted');
      tell({ say: 'lifted', html: element.outerHTML, width, height, dx: from.x - left, dy: from.y - top, x, y });
    }
    tell({ say: 'moved', x, y });
    over(x, y);
  });
  const release = (isDone) => () => {
    from = null;
    if (drag?.element !== element) return;
    end(isDone);
    tell({ say: 'ended' });
  };
  element.addEventListener('pointerup', release(true));
  element.addEventListener('pointercancel', release(false));
  element.addEventListener('keydown', (event) => {
    if (event.key !== 'Enter' || drag) return;
    event.preventDefault();
    event.stopPropagation();
    const { width, height } = element.getBoundingClientRect();
    drag = { element, place: { box: element.parentElement, before: element.nextElementSibling } };
    element.classList.add('lifted');
    tell({ say: 'lifted', html: element.outerHTML, width, height, dx: 0, dy: 0, x: 0, y: 0 });
    step(0);
  });
}

addEventListener('keydown', (event) => {
  const by = { ArrowDown: 1, ArrowUp: -1 }[event.key];
  if (!drag || !(by || ['Enter', 'Escape'].includes(event.key))) return;
  event.preventDefault();
  if (by) return void step(by);
  end(event.key === 'Enter');
  tell({ say: 'ended' });
});

addEventListener('message', ({ source, data }) => {
  if (source !== parent) return;
  if (data.do === 'new') {
    drag = { html: String(data.html), place: null };
    if (data.keys) step(0);
  } else if (!drag) return;
  else if (data.do === 'over') over(Number(data.x), Number(data.y));
  else if (data.do === 'step') step(Math.sign(data.by));
  else if (data.do === 'drop') end(true);
  else if (data.do === 'cancel') end(false);
});

for (const element of page.querySelectorAll('*')) prepare(element);
// Whatever a hostile element tries, it finds nothing outside.
let reached = 'nothing';
try { reached = parent.document.title; } catch { /* That is how it should be. */ }
tell({ say: 'ready', reached, order: order(page) });
