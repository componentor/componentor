// A field for a text with formatting. It's written as the main text of an entry is, and holds only text. What is stored is what the
// page format has, under a name that no field can have: see `schema/rich_text.rs` in the core.
import { worthSaving } from './changes.js';
import { fromStoredText, samePage, toStoredText } from './page.js';
import { Surface } from './surface.js';
import { Tools } from './tools.js';

/** What it says, in one line. */
export const plain = (value) => fromStoredText(value).lines.map(({ text }) => text).filter(Boolean).join(' ').replace(/\s+/g, ' ').trim();
/** Text is all that it can hold. */
const NO_PICTURES = { make() {}, show() {}, paste() {}, leftOut() {}, addressOf: () => null };

export class RichText {
  /** `form` is what `Form` in `holders.js` says. */
  constructor(element, form) {
    Object.assign(this, { element, form, kind: 'rich', label: element.dataset.label });
    [this.name, this.key] = element.dataset.field.split(' ');
    this.input = element.querySelector('[data-rich]');
    this.input.contentEditable = 'true';
    const { say } = form;
    this.surface = new Surface(this.input, {
      say,
      pictures: NO_PICTURES,
      isOnlyText: true,
      changed: () => element.dispatchEvent(new Event('input', { bubbles: true })),
      looked: () => this.tools?.show(),
      clashed: () => form.tell(say('undo-clashed')),
    });
    this.tools = new Tools({ bar: element.querySelector('.tools'), surface: this.surface, links: form.links, say, tell: (name) => form.tell(say(name)) });
    this.show(null);
  }

  now() {
    const page = worthSaving(this.surface.page, this.drawn);
    return samePage(page, this.drawn) ? this.shown : toStoredText(page);
  }

  show(value) {
    this.shown = value ?? null;
    this.drawn = fromStoredText(value);
    this.surface.show(this.drawn);
  }

  tidy() {}

  words(value) {
    return plain(value);
  }

  error(text) {
    this.input.setAttribute('aria-invalid', String(Boolean(text)));
    const place = this.element.querySelector('.error');
    place.hidden = !text;
    place.querySelector('span').textContent = text ?? '';
  }
}
