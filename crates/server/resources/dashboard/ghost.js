// What is dragged is always seen. Its ghost is beside the pointer, on the side where the window has room for it, and never
// outside the window, also when the pointer is. `EDGE` leaves room for it to be lifted, when it's a little larger.
const [BESIDE, EDGE] = [14, 14];
/** How far above a finger, which would cover what is any nearer. */
const ABOVE = 28;

/** Where it goes in one direction. `size` is the ghost's, and `room` the window's. */
export function beside(at, size, room) {
  const after = at + BESIDE;
  const place = after + size + EDGE <= room ? after : at - BESIDE - size;
  return Math.max(EDGE, Math.min(place, room - size - EDGE));
}

/** Put a ghost, which is on the page already, beside the pointer of `event`. */
export function follow(ghost, { clientX, clientY, pointerType }) {
  const { clientWidth, clientHeight } = document.documentElement;
  const above = clientY - ABOVE - ghost.offsetHeight;
  const x = beside(clientX, ghost.offsetWidth, clientWidth);
  const y = pointerType === 'touch' && above >= EDGE ? above : beside(clientY, ghost.offsetHeight, clientHeight);
  ghost.style.transform = `translate(${x}px, ${y}px)`;
}
