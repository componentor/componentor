// The title of the page. It can be written at the top and in what is known about the page, and this is the one place that has it: both
// fields say the same at every key, and whoever wants to know it asks here.
import { carryPart, clean } from '../editor/text.js';

const oneLine = (text) => clean(text).replace(/\s*\n\s*/g, ' ');

export class Headline extends EventTarget {
  /** `top` is the field at the top, which is always on the screen, and `here` the one in the panel. An `input` event says that somebody
   * wrote in either. */
  constructor(top, here) {
    super();
    Object.assign(this, { top, fields: [top, here], error: here.closest('.field').querySelector('.error') });
    // One of them can have been written in from when the page is seen, and that is before anybody hears it.
    this.put((this.fields.find((field) => field.value !== field.defaultValue) ?? top).value);
    for (const field of this.fields) {
      field.addEventListener('input', () => {
        this.put(field.value);
        this.wrong(null);
        this.dispatchEvent(new Event('input'));
      });
      for (const name of ['compositionstart', 'compositionend']) field.addEventListener(name, () => { this.isComposing = name === 'compositionstart'; });
    }
    top.addEventListener('keydown', ({ key }) => key === 'Enter' && top.blur());
  }

  /** What is written, and that as the site keeps it. */
  get value() {
    return this.top.value;
  }

  get title() {
    return oneLine(this.value);
  }

  /** What it's called: a template has a name. */
  get label() {
    return this.top.getAttribute('aria-label');
  }

  /** What the page is called for as long as nobody has written a title, or null. A template has a name, and nothing stands in for it. */
  hint(name) {
    for (const field of this.fields) field.placeholder = name ?? this.top.dataset.hint;
  }

  /** The one that somebody writes in has it already, and its cursor stays where it is. */
  put(title) {
    for (const field of this.fields) if (field.value !== title) field.value = title;
  }

  /** The title from others, also in the middle of it: the cursor stays at the same words. */
  show(title) {
    const { value } = this;
    if (this.isComposing || this.title.trim() === title.trim()) return;
    const field = this.fields.find((one) => one === document.activeElement);
    const part = field && carryPart(value, title, field.selectionStart, field.selectionEnd);
    this.put(title);
    this.wrong(null);
    if (field) field.setSelectionRange(...part);
  }

  /** The site can't publish the page with this title. Whoever wanted to is in the field at once. */
  refused(why) {
    this.wrong(why);
    this.top.focus();
  }

  wrong(why) {
    for (const field of this.fields) field.setAttribute('aria-invalid', String(Boolean(why)));
    this.error.hidden = !why;
    this.error.querySelector('span').textContent = why ?? '';
  }
}
