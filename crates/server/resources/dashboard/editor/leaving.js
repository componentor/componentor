// Everything that leaves a page where somebody makes something waits until it's saved: links and buttons with `data-after-save`.
// The buttons are about the version that the person saw.
import { release } from '../meanwhile.js';

/** Whether every version after `from`, up to `to`, is one of `made`. A version is the number of the entry, and then that of its
 * working copy if it has one: `3` or `3.7`. */
function isOnlyBy(made, from, to) {
  const [[entry, copy = 0], [same, last]] = [from, to].map((version) => version.split('.').map(Number));
  if (last === undefined ? copy : entry !== same) return from === to;
  const [first, end, name] = last === undefined ? [entry, same, (number) => `${number}`] : [copy, last, (number) => `${entry}.${number}`];
  for (let number = first + 1; number <= end; number += 1) if (!made.has(name(number))) return false;
  return true;
}

export class Leaving {
  /** `isDone` says whether nothing has to wait. `leave` does what it's given as soon as that is so, or tells why not: its second
   * argument says whether it's about publishing. */
  constructor(saver, { isDone, leave }) {
    this.saver = saver;
    document.addEventListener('close', () => this.sayVersion(), { capture: true });
    document.addEventListener('click', (event) => {
      const link = event.target.closest?.('a[data-after-save]');
      if (!link || event.metaKey || event.ctrlKey || event.shiftKey || isDone()) return;
      event.preventDefault();
      leave(() => location.assign(link.href), false);
    });
    document.addEventListener('submit', (event) => {
      const form = event.target.closest('form[data-after-save]');
      if (!form) return;
      event.preventDefault();
      const { submitter } = event;
      // From here on it's about what the person saw, whatever others do until it's sent.
      form.dataset.answered = '';
      submitter?.closest('dialog')?.close();
      let isGone = false;
      leave(() => {
        isGone = true;
        form.action = submitter?.getAttribute('formaction') ?? form.action;
        form.submit();
      }, Boolean(submitter?.matches('[data-publish]'))).finally(() => {
        if (isGone) return;
        delete form.dataset.answered;
        release(form);
        this.sayVersion();
      });
    });
  }

  /** Tell the buttons which version they are about. A question that is open was asked about what was there then: it only
   * goes along with what this page itself has saved since. */
  sayVersion() {
    const { version, made } = this.saver;
    for (const input of document.querySelectorAll('[data-version]')) {
      if (!input.closest('dialog[open], form[data-answered]') || isOnlyBy(made, input.value, version)) input.value = version;
    }
  }
}
