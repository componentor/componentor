
// ---- Where something would land.

/** How close to the edge of a container the pointer is beside it, and not in it. */
const RIM = 12;

/** The middle of what is dragged isn't a place, and neither is anything in it. */
const isDragged = (element) => Boolean(drag?.element?.contains(element));

/** Whether what is dragged can be in this one. A field is only where there is one: `within` has those places, and null for the page. */
const fits = (holder, type) => takes(holder, type) && (!drag?.within || drag.within.includes(holder === page ? null : idOf(holder)));

/** The place that is nearest to a point in the window: in the innermost element there that takes this type, before one of
 * those that are in it, or last. `null` when nothing around the point takes it. */
function placeAt(x, y, type) {
  const under = document.elementsFromPoint(Math.max(0, Math.min(x, innerWidth - 1)), Math.max(0, Math.min(y, innerHeight - 1)));
  let holder = blockOf(under.find((element) => page.contains(element) && element !== page && !isDragged(element))) ?? page;
  while (holder !== page && (isDragged(holder) || !fits(holder, type) || isAtRim(holder, x, y, type))) holder = holderOf(holder);
  if (!fits(holder, type)) return null;
  return { holder, before: nextAt(holder, x, y) };
}

/** Close to the edge of a container, it's the place beside it: otherwise nobody could put anything between two that touch. */
function isAtRim(holder, x, y, type) {
  const around = holderOf(holder);
  if (!fits(around, type) || !inside(holder).some((one) => !isDragged(one))) return false;
  const { left, right, top, bottom } = holder.getBoundingClientRect();
  const [size, from, to] = isAcross(around) ? [right - left, x - left, right - x] : [bottom - top, y - top, bottom - y];
  const rim = Math.min(RIM / state.scale, size / 5);
  return from < rim || to < rim;
}

function nextAt(holder, x, y) {
  const all = inside(holder).filter((one) => !isDragged(one) && one.getClientRects().length);
  const boxes = all.map((one) => one.getBoundingClientRect());
  if (!isAcross(holder)) return all[boxes.findIndex(({ top, height }) => y < top + height / 2)] ?? null;
  // The row that is closest, and in it the first one whose middle hasn't been passed.
  const away = ({ top, bottom }) => (y < top ? top - y : y > bottom ? y - bottom : 0);
  const closest = Math.min(...boxes.map(away));
  const row = boxes.flatMap((box, index) => (away(box) === closest ? [index] : []));
  const isBefore = ({ left, width }) => (isTurned() ? x > left + width / 2 : x < left + width / 2);
  const found = row.find((index) => isBefore(boxes[index]));
  return all[found ?? (row.at(-1) ?? -2) + 1] ?? null;
}

/** Every place on the page that takes this type, from the top, for those who use the keyboard. */
function placesFor(type) {
  const all = [];
  const walk = (holder) => {
    const here = inside(holder).filter((one) => !isDragged(one));
    const isOne = fits(holder, type);
    for (const child of here) {
      if (isOne) all.push({ holder, before: child });
      if (kindOf(child).holds) walk(child);
    }
    if (isOne) all.push({ holder, before: null });
  };
  walk(page);
  return all;
}

/** The same place as an edit has it. */
const toAt = ({ holder, before: next }) => (next ? { before: idOf(next) } : { end_of: idOf(holder) });

/** Show the line where it lands, and light up what takes it. */
function showPlace(place) {
  taking.hidden = line.hidden = true;
  if (!place) return;
  const { holder, before: next } = place;
  if (holder !== page) put(taking, areaOf(holder));
  const all = inside(holder).filter((one) => !isDragged(one) && one.getClientRects().length);
  const previous = next ? all[all.indexOf(next) - 1] : all.at(-1);
  const [one, other] = [previous, next].map((element) => element && areaOf(element));
  const room = areaOf(holder);
  const thick = 4 / state.scale;
  const across = isAcross(holder) && Boolean(one || other);
  line.className = `line ${across ? 'is-up' : 'is-flat'}`;
  if (across) {
    // Two that are in different rows have no space between them.
    const isSameRow = one && other && one.top < other.top + other.height && other.top < one.top + one.height;
    const beside = other && !isSameRow ? other : one ?? other;
    const turned = isTurned();
    const edge = (box, isStart) => (isStart === turned ? box.left + box.width : box.left);
    const x = isSameRow ? (edge(one, false) + edge(other, true)) / 2 : other ? edge(other, true) + (turned ? 1 : -1) * 6 : edge(one, false) + (turned ? -1 : 1) * 6;
    put(line, { left: x - thick / 2, top: beside.top, width: thick, height: beside.height });
  } else {
    const y = one && other ? (one.top + one.height + other.top) / 2 : other ? other.top - 6 : one ? one.top + one.height + 6 : room.top + Math.min(room.height / 2, 40);
    const wide = other ?? one;
    const [left, width] = wide && holder === page ? [Math.max(wide.left, 8), Math.min(wide.width, innerWidth - 16)] : wide ? [Math.min(wide.left, room.left + room.width / 4), Math.max(wide.width, room.width / 2)] : [room.left + 8, room.width - 16];
    put(line, { left, top: Math.max(2, y - thick / 2), width, height: thick });
  }
}
