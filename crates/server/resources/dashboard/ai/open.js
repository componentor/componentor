// The page that somebody has open, for an AI tool that changes it. A tool never goes past what they do: it changes the page on the
// screen, where they see it and can undo it, and the page is saved as it always is.
//
// The site says what the page comes to with the change, and does nothing. That is put on the screen only when the site and the screen
// have the same page at that moment, and in the same step it's on its way to be saved, marked as made with a tool. So nothing that
// somebody writes meanwhile is lost, or marked as the tool's.

/** How often the person can write something while the site thinks, before the tool has to come back later. */
const TRIES = 5;
const SAYS = {
  unsaved: 'what the person has written on this page is not saved yet, so nothing was done. They see why on the page. Try again later',
  busy: 'the person is in the middle of something on this page, and nothing was done. Try again in a moment',
  large: 'that is too much at once for a page that is open, and nothing was done. Send it in smaller parts',
  shown: 'the change is on the screen of the person, and is not saved yet. They see why on the page',
};

export class Open {
  /** `put` shows an entry, as one step that the person can undo. */
  constructor({ saver, put }) {
    Object.assign(this, { saver, put, id: saver.id });
  }

  /** Have everything saved that the person has done here. What is wrong, if anything is. */
  async save() {
    const { saver } = this;
    if (saver.isBusy()) return SAYS.busy;
    if (await saver.flush()) return null;
    return saver.isBusy() ? SAYS.busy : SAYS.unsaved;
  }

  /** What a tool did to it on the site is shown here too. */
  look() {
    this.saver.pull();
  }

  /** Change it. `plan` asks the site what comes of it. Gives what to tell the tool. */
  async change(plan) {
    const { saver } = this;
    for (let tries = 0; tries < TRIES; tries += 1) {
      const said = await plan({ open: true });
      if (!said.plan) return { failed: true, ...said.answer };
      const { entry, before, ...came } = said.plan;
      const state = saver.byTool(entry, before, (next) => this.put(next, entry));
      if (state === 'large') return { failed: true, error: { message: SAYS.large } };
      if (state === 'done') {
        const isStored = await saver.flush();
        if (saver.toolRefused) return { failed: true, error: saver.toolRefused };
        return { id: this.id, version: saver.entry.version, title: saver.entry.title, ...came, saved: isStored, ...(!isStored && { why: SAYS.shown }) };
      }
      // Somebody has done something meanwhile, here or elsewhere. With that, it comes to another page.
      if (state === 'behind') saver.pull();
      const problem = await this.save();
      if (problem) return { failed: true, error: { message: problem } };
    }
    return { failed: true, error: { message: SAYS.busy } };
  }
}
