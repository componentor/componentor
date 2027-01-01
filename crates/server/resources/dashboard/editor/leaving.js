// Everything that leaves a page where somebody makes something waits until it's saved: links and buttons with `data-after-save`,
// and all of them in a place that has it, such as what a plugin has beside the entry.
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

/** A form with everything that `form` had when it was sent, for when that one has changed or is gone by the time it goes. */
function copyOf(form, submitter) {
  const copy = Object.assign(document.createElement('form'), { hidden: true, method: form.method });
  copy.setAttribute('action', submitter?.getAttribute('formaction') ?? form.getAttribute('action'));
  for (const [name, value] of new FormData(form, submitter)) copy.append(Object.assign(document.createElement('input'), { type: 'hidden', name, value }));
  return copy;
}

/** Show on a button that it works. Gives what takes that away again. */
function showWork(button) {
  const sign = document.querySelector('template[data-wait]')?.content.firstElementChild.cloneNode(true);
  button?.setAttribute('aria-busy', 'true');
  if (sign) button?.prepend(sign);
  return () => {
    button?.removeAttribute('aria-busy');
    sign?.remove();
  };
}

export class Leaving {
  /** `isDone` says whether nothing has to wait. `leave` does what it's given as soon as that is so, or tells why not. Its second
   * argument says whether it's about publishing, and the third whether it's for a plugin, which reads the entry on the site. */
  constructor(saver, { isDone, leave }) {
    this.saver = saver;
    document.addEventListener('close', () => this.sayVersion(), { capture: true });
    document.addEventListener('click', (event) => {
      const link = event.target.closest?.('a[href]');
      if (!link?.closest('[data-after-save]') || event.metaKey || event.ctrlKey || event.shiftKey || isDone()) return;
      event.preventDefault();
      leave(() => location.assign(link.href), false, false);
    });
    document.addEventListener('submit', (event) => {
      const place = event.target.closest('[data-after-save]');
      if (!place) return;
      event.preventDefault();
      // One press is enough, also for somebody who presses again while it waits. What a plugin has is one place, with many forms.
      if ('answered' in place.dataset) return;
      if (place === event.target) this.send(place, event.submitter, leave);
      else this.sendTo(place, event.target, event.submitter, leave);
    });
    // Whoever comes back to this page finds it as it was left.
    addEventListener('pageshow', ({ persisted }) => persisted && this.back?.());
  }

  /** A button about the entry itself. */
  send(form, submitter, leave) {
    // From here on it's about what the person saw, whatever others do until it's sent.
    form.dataset.answered = '';
    submitter?.closest('dialog')?.close();
    this.go(leave, Boolean(submitter?.matches('[data-publish]')), false, () => {
      form.action = submitter?.getAttribute('formaction') ?? form.action;
      form.submit();
    }, () => {
      delete form.dataset.answered;
      release(form);
      this.sayVersion();
    });
  }

  /** A button of a plugin, in `place`. The plugin reads the entry, so what the person wrote before the press is there first. What
   * is at the place can change when that is saved, and what was pressed stays what it was. */
  sendTo(place, form, submitter, leave) {
    const copy = copyOf(form, submitter);
    const dialog = submitter?.closest('dialog');
    dialog?.close();
    const rest = showWork(dialog ? document.querySelector(`[commandfor="${dialog.id}"]`) : submitter);
    place.dataset.answered = '';
    this.go(leave, false, true, () => {
      document.body.append(copy);
      copy.submit();
    }, () => {
      copy.remove();
      delete place.dataset.answered;
      rest();
    });
  }

  /** Do `go` when it's time, and `back` when it isn't done after all. */
  async go(leave, isPublishing, isForPlugin, go, back) {
    let isGone = false;
    try {
      await leave(() => {
        isGone = true;
        this.back = back;
        go();
      }, isPublishing, isForPlugin);
    } finally {
      if (!isGone) back();
    }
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
