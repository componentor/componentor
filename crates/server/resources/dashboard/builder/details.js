// A picture that goes with the page, and isn't on it: the one for sharing, or another field of the site. It's chosen as any other
// picture here. Everything else that is known about the page is in `editor/details.js`.
import { Field } from '../editor/details.js';
import { toast } from '../media/common.js';

export class PictureField extends Field {
  /** `library` has the pictures, and `changed` hears what somebody did here. */
  constructor(element, { library, say, changed }) {
    super(element);
    const part = (name) => element.querySelector(`[data-${name}]`);
    Object.assign(this, { library, say, changed, shot: part('shot'), said: part('said'), description: part('description'), decoration: part('decoration'), onTop: part('on-top') });
    this.input = part('choose');
    this.none = this.input.textContent;
    this.input.addEventListener('click', () => library.choose((props) => this.choose(props)));
    part('remove').addEventListener('click', () => this.remove());
    this.taken = part('remove');
    const read = () => {
      const { value } = this;
      if (!value) return;
      const [description, isDecorative] = [this.description.value, this.decoration.checked];
      this.value = { picture: value.picture, ...(description && !isDecorative && { description }), ...(isDecorative && { decorative: true }), ...(this.isOnlyShared(value) && { only_shared: true }) };
      this.describe();
    };
    for (const field of [this.description, this.decoration, ...(this.onTop ? [this.onTop] : [])]) field.addEventListener('input', read);
  }

  /** On a page that was made before, the picture for sharing can be at the top of the page too. It stays there until somebody
   * says otherwise, and nobody has to wonder where it went. */
  isOnlyShared(value) {
    if (!this.onTop) return false;
    return this.onTop.hidden ? Boolean(value.only_shared) : !this.onTop.querySelector('input').checked;
  }

  /** The library gives nothing to put on the page, so there's nothing to tell it. */
  choose({ picture, description, decorative }) {
    const before = this.value;
    const said = before?.description || before?.decorative ? { description: before.description, decorative: before.decorative } : { description, decorative };
    this.set({ picture, ...(said.description && { description: said.description }), ...(said.decorative && { decorative: true }), ...(this.onTop && (!before || before.only_shared) && { only_shared: true }) });
  }

  remove() {
    const before = this.value;
    this.set(null);
    this.input.focus();
    toast(this.say('left-out'), () => this.set(before));
  }

  set(value) {
    this.show(value);
    this.changed();
  }

  now() {
    return this.value ?? null;
  }

  show(value) {
    if (this.wasOnTop === undefined || value?.picture !== this.value?.picture) this.wasOnTop = Boolean(value && !value.only_shared);
    this.value = value ?? null;
    const picture = value ? this.library.shotOf(value.picture) : null;
    if (this.shot.firstElementChild?.src !== picture?.src) this.shot.replaceChildren(...(picture ? [picture] : []));
    this.input.textContent = value ? this.say('other-picture') : this.none;
    this.taken.hidden = this.said.hidden = !value;
    if (this.description.value.trim() !== (value?.description ?? '').trim()) this.description.value = value?.description ?? '';
    this.decoration.checked = Boolean(value?.decorative);
    if (this.onTop) {
      this.onTop.hidden = !this.wasOnTop;
      this.onTop.querySelector('input').checked = Boolean(value && !value.only_shared);
    }
    this.describe();
  }

  describe() {
    this.description.closest('.field').hidden = this.decoration.checked;
  }
}
