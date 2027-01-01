// Dragging, from the panel and on the page. The frame says where it lands, scrolls, and draws the line. Here is what follows the
// pointer everywhere, since nothing in the frame can be seen outside it.
import { follow } from '../ghost.js';
import { pressing } from '../pressing.js';
import { draw } from './miniature.js';

/** How far the pointer goes before a press is a drag, and how long a finger rests before it lifts something. */
const [NEAR, HOLD] = [5, 380];
/** The largest that a ghost is drawn, and the narrowest that what it shows is laid out for. */
const [LARGEST, NARROWEST] = [280, 240];

export class Dragging {
  /** `tree` is the tree of the page, where things can be let go as well. `sample` gives how something looks: `{ html, css }`. `began` and `ended` hear about every drag, and `landed` where
   * something new was let go. */
  constructor({ frame, tree, look, sample, began, ended, landed }) {
    Object.assign(this, { frame, tree, look, sample, began, ended, landed });
    this.now = null;
    addEventListener('keydown', (event) => {
      if (event.key !== 'Escape' || !this.now) return;
      event.preventDefault();
      event.stopImmediatePropagation();
      this.cancel();
    }, { capture: true });
    document.addEventListener('touchmove', (event) => this.now && event.preventDefault(), { passive: false });
  }

  /** Let everything in `root` that matches `selector` be dragged. `what` says what a press on one of them takes:
   * `{ type, blocks }` for something new, or `{ id }` for what is on the page. */
  from(root, selector, what) {
    root.addEventListener('pointerdown', (event) => {
      const tile = event.target.closest(selector);
      if (event.button || !event.isPrimary || !tile || this.now) return;
      const press = { tile, x: event.clientX, y: event.clientY, id: event.pointerId, since: Date.now() };
      // There is one press at a time. What follows it is heard wherever the pointer goes, also when its first move is out of
      // the tile and over the frame, which would keep it to itself.
      this.press?.stop.abort();
      const stop = new AbortController();
      this.press = press;
      press.stop = stop;
      const { signal } = stop;
      // One of these holds the pointer at a time.
      const hold = (one) => {
        one.setPointerCapture(press.id);
        press.holder = one;
      };
      press.release = () => press.holder?.hasPointerCapture(press.id) && press.holder.releasePointerCapture(press.id);
      signal.addEventListener('abort', press.release);
      if (event.pointerType === 'mouse') hold(event.target);
      const begin = (at) => {
        const taken = what(tile);
        if (!taken) return stop.abort();
        press.isDrag = true;
        pressing.letUp();
        try {
          if (!signal.aborted) hold(tile);
        } catch { /* The finger is up already, and that is heard next. */ }
        press.carried = { ...taken, since: press.since };
        this.begin(press.carried, at);
      };
      const rest = event.pointerType === 'mouse' ? null : setTimeout(() => {
        navigator.vibrate?.(10);
        begin(event);
      }, HOLD);
      signal.addEventListener('abort', () => clearTimeout(rest));
      // A mouse may be heard only by the frame, once it's there: see `visited`.
      if (event.pointerType === 'mouse') press.begin = begin;
      const isCarried = () => press.isDrag && this.now === press.carried;
      const leave = () => {
        stop.abort();
        press.begin = null;
        if (isCarried()) this.cancel();
      };
      // It was let go where it wasn't heard here. When that was in the frame, it may have landed, and the word of it is on its way.
      const lost = () => {
        stop.abort();
        press.isLost = true;
        if (!isCarried()) return;
        this.outOfTree();
        this.frame.tell('cancel');
      };
      const mine = (does) => (one) => one.pointerId === press.id && does(one);
      addEventListener('pointermove', mine((move) => {
        if (!move.buttons) return lost();
        if (!press.isDrag) {
          if (Math.hypot(move.clientX - press.x, move.clientY - press.y) < NEAR) return;
          // A finger that moves at once scrolls the panel.
          if (rest) stop.abort();
          else begin(move);
        }
        if (isCarried()) this.move(move);
      }), { signal });
      addEventListener('pointerup', mine((up) => {
        stop.abort();
        press.begin = null;
        if (!press.isDrag) return;
        // It was a drag, and not a press on the tile.
        const quiet = (click) => { click.preventDefault(); click.stopImmediatePropagation(); };
        addEventListener('click', quiet, { capture: true, once: true });
        setTimeout(() => removeEventListener('click', quiet, { capture: true }));
        if (!isCarried()) return;
        // It was let go here, whatever the frame hears of the pointer before it's told.
        if (this.inTree || !(this.now.id || this.frame.holds(up))) this.now.letGo = { to: this.inTree };
        this.frame.tell(this.inTree ? 'cancel' : 'drop');
      }), { signal });
      addEventListener('pointercancel', mine(leave), { signal });
      // Another press of the same pointer says that this one is over.
      addEventListener('pointerdown', mine(lost), { signal, capture: true });
    });
    root.addEventListener('dragstart', (event) => event.preventDefault());
  }

  /** Something is lifted. The ghost is there with the first picture that the browser shows. */
  begin(what, at) {
    this.now = what;
    this.end = new Promise((done) => { this.isOver = done; });
    document.documentElement.classList.add('is-dragging');
    this.ghost = this.drawGhost(what);
    this.move(at);
    this.began(what);
    if (what.isInFrame) return;
    if (what.id) this.frame.tell('lift', { id: what.id, since: what.since });
    else this.frame.tell('new', { type: what.type, since: what.since, within: what.within });
  }

  drawGhost(what) {
    const ghost = document.createElement('div');
    ghost.className = 'build-ghost';
    ghost.setAttribute('aria-hidden', 'true');
    const { html, css } = this.sample(what);
    document.body.append(ghost);
    const wide = Math.max(NARROWEST, Math.min(what.width ?? (what.type === 'core/section' ? 1100 : 400), 1100));
    const width = Math.min(LARGEST, wide * (what.width ? this.frame.scale : .7));
    ghost.style.width = `${width}px`;
    draw(ghost, { html, css, look: this.look, width: wide, isLoose: what.type !== 'core/section', scale: width / wide });
    return ghost;
  }

  move(event) {
    if (!this.now) return;
    follow(this.ghost, event);
    if (this.now.isInFrame) return;
    // The tree is another picture of the same page, and things land there too.
    this.inTree = this.tree.placeAt(event, this.now.type, this.now.id, this.now.within);
    this.heardAt = Date.now();
    this.frame.tell('over', { ...(this.inTree ? { x: -1, y: -1 } : this.frame.inside(event)), when: this.heardAt });
  }

  // What the frame says.

  /** An element was lifted on the page itself, with the pointer or with the keyboard. */
  lifted({ id, type, element, width, x, y }) {
    if (this.now) return;
    this.begin({ id, type, blocks: [element], width, isInFrame: true }, this.frame.outside({ x, y }));
  }

  moved({ x, y }) {
    if (this.now) follow(this.ghost, this.frame.outside({ x, y }));
  }

  /** The frame heard a pointer that was pressed here: something that is carried, or about to be when the pointer was there at once. */
  visited({ x, y, isUp, when }) {
    const { press } = this;
    if (!press || when < press.since) return;
    const at = this.frame.outside({ x, y });
    if (!this.now && !press.isDrag) {
      if (isUp || !press.isLost) press.begin?.(at);
    } else if (this.now && !this.now.isInFrame && when >= this.heardAt) {
      this.outOfTree();
      follow(this.ghost, at);
    }
  }

  outOfTree() {
    this.inTree = null;
    this.tree.clear();
  }

  dropped({ at }) {
    const what = this.now;
    if (!what) return;
    // When it was let go in the frame, the next press isn't for what was pressed here. If this one is heard to end here after all,
    // it's still no press on the tile.
    if (this.press?.carried === what) this.press.release();
    const to = what.isCancelled ? null : what.letGo ? what.letGo.to : at;
    this.over();
    if (to) this.landed(what, to);
    this.ended(what, to);
    this.isOver();
  }

  /** Let go of what is carried, where it was. Done when nothing is carried any more. */
  async stop() {
    if (!this.now) return;
    this.cancel();
    await this.end;
  }

  /** It doesn't land any more from now on, also when the frame says a place that it was let go at meanwhile. */
  cancel() {
    if (!this.now) return;
    this.now.isCancelled = true;
    this.inTree = null;
    this.frame.tell('cancel');
  }

  over() {
    this.now = null;
    this.inTree = null;
    this.tree.clear();
    this.ghost.remove();
    this.ghost = null;
    document.documentElement.classList.remove('is-dragging');
  }
}
