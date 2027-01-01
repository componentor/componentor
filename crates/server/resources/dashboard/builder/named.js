// The named styles of the site, in the panel: an element can follow one, somebody can make one of how an element looks, and
// change it for every page at once. They're kept with the site's design: see `design.js`.
import { make, newId, select } from './controls.js';
import { ownLook, shortFor, together } from './looks.js';
import { reword, toast } from '../media/common.js';

const MOST = 60;

/** The edit that takes away what somebody chose for how it looks. */
const without = (look) => Object.fromEntries(Object.entries(look).map(([width, all]) => [width, Object.fromEntries(Object.keys(all).map((name) => [name, null]))]));

export class Named {
  /** `question` asks somebody something in a window: `{ title, text, name, yes, isDanger }`, where `name` is what to begin with
   * when it asks for one. It gives what they answered, or null. `lookLike` gives the element the look that was copied. */
  constructor({ book, catalog, design, say, edit, question, copyLook, lookLike }) {
    Object.assign(this, { book, catalog, design, say, edit, question, copyLook, lookLike });
  }

  styleOf(element) {
    const style = this.design.now.styles[element.style?.named];
    return style?.for === element.type ? style : null;
  }

  /** The part of the panel about an element: what to put there, and `show`. */
  part(id) {
    const { say, design } = this;
    const element = () => this.book.find(id);
    const { type } = element();
    const all = this.catalog.namedFor(type).sort(([, one], [, other]) => one.name.localeCompare(other.name));
    const field = newId();
    const choice = select({ id: field, choices: all.map(([value, { name }]) => ({ value, label: name })), none: say('named-none'), changed: (named) => this.follow(id, named) });
    const button = (name, run) => {
      const one = make('button', { type: 'button', className: 'button button-line button-small' }, say(name));
      one.dataset.named = name;
      one.addEventListener('click', run);
      return one;
    };
    const update = button('named-update', () => this.update(id));
    const [create, rename, remove] = [button('named-make', () => this.create(id)), button('named-rename', () => this.rename(id)), button('named-delete', () => this.remove(id))];
    const [copy, wear] = [button('look-copy', this.copyLook), button('look-paste', this.lookLike)];
    const place = make('fieldset', { className: 'build-fields build-named' }, make('legend', {}, say('named')),
      make('div', { className: 'field', hidden: !all.length }, make('label', { className: 'hide', for: field }, say('named')), choice.element),
      make('p', { className: 'help', hidden: Boolean(all.length) }, say(design.mayChange ? 'named-nothing' : 'named-nothing-here')),
      make('div', { className: 'build-row' }, update, create, rename, remove),
      make('div', { className: 'build-row' }, copy, wear));
    return {
      place,
      show: () => {
        const now = element();
        const [style, hasOwn] = [this.styleOf(now), Object.keys(ownLook(now.style)).length > 0];
        choice.show(style ? now.style.named : '');
        update.hidden = !design.mayChange || !style || !hasOwn;
        reword(update, say('named-update', { name: style?.name ?? '' }));
        create.hidden = !design.mayChange || !(hasOwn || style);
        rename.hidden = remove.hidden = !design.mayChange || !style;
      },
    };
  }

  follow(id, named, look = {}) {
    return this.edit([{ do: 'set_style', block: id, style: { ...without(look), named } }], { about: [id] });
  }

  async create(id) {
    const { type } = this.book.find(id);
    const name = await this.question({ title: this.say('named-make-title'), text: this.say('named-make-text', { kind: this.catalog.label(type) }), name: '', yes: this.say('named-make-yes'), most: MOST });
    const element = this.book.find(id);
    if (!name || !element) return;
    const own = ownLook(element.style);
    const style = together(this.styleOf(element)?.style ?? {}, own);
    const short = shortFor(name, Object.keys(this.design.now.styles));
    // It has to be on the site first, or no page could follow it.
    if (!(await this.send({ [short]: { name, for: type, style } }))) return;
    if (this.book.find(id)) this.follow(id, short, own);
    toast(this.say('named-made', { name }));
  }

  async update(id) {
    const { style: { named } } = this.book.find(id);
    const { name } = this.design.now.styles[named];
    if (!(await this.question({ title: this.say('named-update-title', { name }), text: this.say('named-update-text'), yes: this.say('named-update-yes') }))) return;
    const element = this.book.find(id);
    const style = element && this.styleOf(element);
    if (!style) return;
    const own = ownLook(element.style);
    const sent = await this.send({ [named]: { style: together(style.style, own) } });
    if (!sent) return;
    if (this.book.find(id)) this.follow(id, named, own);
    this.told('named-updated', name, sent);
  }

  async rename(id) {
    const { style: { named } } = this.book.find(id);
    const name = await this.question({ title: this.say('named-rename-title'), name: this.design.now.styles[named].name, yes: this.say('named-rename-yes'), most: MOST });
    if (name) await this.send({ [named]: { name } });
  }

  async remove(id) {
    const { style: { named } } = this.book.find(id);
    const { name } = this.design.now.styles[named];
    if (!(await this.question({ title: this.say('named-delete-title', { name }), text: this.say('named-delete-text'), yes: this.say('named-delete'), isDanger: true }))) return;
    const sent = await this.send({ [named]: null });
    if (sent) this.told('named-deleted', name, sent);
  }

  /** Say what was done for the whole site, with a way back. */
  told(what, name, was) {
    toast(this.say(what, { name }), async () => { await this.send(was.styles); });
  }

  /** Change them on the site. Gives what takes it back, or null, and then it has been said. */
  async send(styles) {
    const { was, problem } = await this.design.send({ styles });
    if (problem) toast(this.say(problem === 'clash' ? 'design-clash' : 'design-failed'));
    return was ?? null;
  }
}
