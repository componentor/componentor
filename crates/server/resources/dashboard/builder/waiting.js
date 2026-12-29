// What somebody has written or placed that isn't on the page as it's stored. This is the one place for it, and there's one rule:
// nothing goes away in silence, and "Saved" is only said when what is on the screen is what is stored.
//
// Whatever somebody does ends in one of three ways. It's stored. It waits, as for a connection, and that the saver knows. Or it
// can't be on the page, and then it's here: half-written code, a text that is too long, words in something that somebody else
// took away, an address that isn't one, a picture that never arrived. Each stays until it's on the page or somebody lets it go.
import { make } from './controls.js';

export class Waiting extends EventTarget {
  /** `place` is where the notices go, and `say` has the words. */
  constructor(place, say) {
    super();
    Object.assign(this, { place, say });
    this.all = new Map();
  }

  /**
   * Something waits. The same `key` once more is the same thing with news.
   *
   * It has a `title` and a `text` to say, and `acts`, each with a `label` and what to `run`. `words` can be written on in the
   * notice itself. `isBeside` when the notice is the only place where it is.
   * `isShort` is something that is over in a moment, and nothing is said about. `kept` is what to bring back when this window
   * was closed with it.
   */
  set(key, thing) {
    const was = this.all.get(key);
    const next = { ...was, ...thing, key };
    this.all.set(key, next);
    if (next.isShort) this.hide(next);
    else this.show(next);
    this.dispatchEvent(new Event('changed'));
    return next;
  }

  get(key) {
    return this.all.get(key);
  }

  /** Somebody lets it go. Gives a function that brings it back as it was. */
  leave(key) {
    const was = this.all.get(key);
    this.drop(key);
    return () => this.set(key, was);
  }

  /** It's on the page now, or somebody let it go. */
  drop(key) {
    const was = this.all.get(key);
    if (!was) return false;
    this.all.delete(key);
    this.hide(was);
    this.dispatchEvent(new Event('changed'));
    return true;
  }

  get isEmpty() {
    return !this.all.size;
  }

  /** The elements with words that stand where they were written, and can't be stored. */
  holds() {
    return [...this.all.values()].filter(({ held, isBeside }) => held && !isBeside).map(({ id }) => id);
  }

  /** What is on the screen and isn't stored: `short` when that is over in a moment, or else `long`, or null. */
  get onScreen() {
    if (this.isEmpty) return null;
    return [...this.all.values()].every(({ isShort }) => isShort) ? 'short' : 'long';
  }

  /** What to tell somebody who is about to publish: those that nobody would see. */
  get told() {
    return [...this.all.values()].filter(({ isShort }) => !isShort);
  }

  /** What to keep in the browser. */
  keep() {
    return [...this.all.values()].map(({ kept, words, held }) => kept && { ...kept, words: words ?? held?.text }).filter(Boolean);
  }

  hide(thing) {
    const { notice } = thing;
    if (!notice) return;
    const had = notice.contains(document.activeElement);
    notice.remove();
    thing.notice = null;
    if (had) thing.back?.();
  }

  show(thing) {
    const { title, text, words, acts = [] } = thing;
    thing.notice ??= this.begin(thing);
    const { notice } = thing;
    const write = (element, says) => { if (element.textContent !== says) element.textContent = says; };
    write(notice.querySelector('b'), title);
    write(notice.querySelector('p'), text ?? '');
    const field = notice.querySelector('textarea');
    field.hidden = words === undefined;
    if (words !== undefined && document.activeElement !== field) field.value = words;
    const buttons = notice.querySelector('.buttons');
    const labels = acts.map(({ label }) => this.say(label));
    if ([...buttons.children].map(({ textContent }) => textContent).join('\n') !== labels.join('\n')) {
      buttons.replaceChildren(...labels.map((label, index) => {
        const button = make('button', { type: 'button', className: `button button-small ${index ? 'button-quiet' : 'button-line'}` }, label);
        // What it does is what it's about by then.
        button.addEventListener('click', () => this.all.get(thing.key).acts[index].run(field.value));
        return button;
      }));
    }
  }

  begin({ key }) {
    const notice = this.place.querySelector('template[data-waiting]').content.firstElementChild.cloneNode(true);
    notice.dataset.waits = key;
    const field = notice.querySelector('textarea');
    field.setAttribute('aria-label', this.say('waiting-words'));
    field.addEventListener('input', () => {
      this.all.get(key).words = field.value;
      this.dispatchEvent(new Event('changed'));
    });
    this.place.append(notice);
    return notice;
  }
}
