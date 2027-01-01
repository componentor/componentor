// What somebody has pressed and not let go of yet. It has to be there when they do, and at the same place, or the press does nothing.
export class Pressing {
  /** `after` is called when nothing in `root` is pressed any more: after what the click does, or before it with `isFirst`, where
   * nothing that somebody can press is made again. */
  constructor(root, after = () => {}, isFirst = false) {
    this.on = null;
    /** What waits until nothing is pressed. */
    this.waits = [];
    this.after = after;
    const letUp = () => this.letUp();
    root.addEventListener('pointerdown', ({ target, button }) => {
      // The other buttons of a mouse give no click.
      if (button === 0) this.on = target.closest('button, select, input, textarea, label') ?? target;
    });
    // Where a press ends somewhere else, or in a menu of the browser, there's no click.
    for (const name of ['click', 'pointercancel', 'contextmenu']) addEventListener(name, letUp, { capture: isFirst });
    // What was chosen from a list. A field that somebody leaves by this press says that it has changed too, in the middle of it.
    addEventListener('change', ({ target }) => this.on?.contains(target) && letUp(), { capture: isFirst });
    // Neither is there one on a button that can't be used.
    addEventListener('pointerup', ({ target }) => (this.on?.contains(target) && !this.on.matches(':disabled')) || letUp());
  }

  /** Nothing is pressed any more. A press that becomes a drag is over too: a finger that drags gives no click, and what others do
   * is seen meanwhile. */
  letUp() {
    this.on = null;
    this.after();
    for (const change of this.waits.splice(0)) change();
  }

  /** Do something that moves what is pressed: now, or as soon as it's let go. One after another, as they were asked for. */
  whenFree(change) {
    if (this.on) this.waits.push(change);
    else change();
  }

  /** Ends when nothing is pressed and the click has done what it does. Whoever waits goes on at once: no other press comes first. */
  async isOver() {
    while (this.on) await new Promise((done) => { this.whenFree(() => setTimeout(done)); });
  }
}

/** What is pressed anywhere on the page. Whatever waits for it is done before what the click does. */
export const pressing = new Pressing(document, undefined, true);
