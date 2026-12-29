// What AI tools changed on the page, in the panel: all of it where nothing is chosen, and that of the chosen element with the
// element itself. The tree and the page show which elements it's about.
import { Marks } from '../editor/marks.js';
import { make } from './controls.js';

const BLOCK = 'block:';
const idOf = (place) => (place.startsWith(BLOCK) ? place.slice(BLOCK.length) : null);

export class AiMarks extends Marks {
  /** `here` is the place for those of the chosen element, and `settings` is where the page's own settings are. `choose` goes to an
   * element, and `told` hears which elements have marks. */
  constructor(editor, marks, { book, here, settings, choose, told }) {
    super(editor, marks);
    Object.assign(this, { book, here, settings, choose, told });
    this.show();
  }

  get home() {
    return this.settings;
  }

  get knowsLooks() {
    return true;
  }

  arrange(wanted) {
    this.wanted = [...wanted];
    this.place();
  }

  /** Put each where it belongs, in the order of the page. */
  place(chosen = this.chosen) {
    this.chosen = chosen;
    const order = [...this.book.found.keys()];
    const at = ([, { place }]) => (idOf(place) === null ? -1 : (order.indexOf(idOf(place)) + 1 || Infinity));
    const all = this.wanted.sort((one, other) => (at(one) === at(other) ? 0 : at(one) - at(other)));
    const isHere = ([, { place }]) => Boolean(chosen) && idOf(place) === chosen;
    for (const [box, some] of [[this.here, all.filter(isHere)], [this.layer, all.filter((one) => !isHere(one))]]) {
      some.forEach(([key, { place }], index) => {
        const panel = this.panels.get(key);
        panel.classList.add('mark-below');
        this.goTo(panel, box === this.layer && idOf(place));
        if (box.children[index] !== panel) box.insertBefore(panel, box.children[index] ?? null);
      });
    }
    this.told(this.seen.marks.map(({ place }) => idOf(place)).filter((id) => this.book.find(id)), this.seen.marks.length);
  }

  /** A way to the element, for as long as it's on the page. */
  goTo(panel, id) {
    const button = panel.querySelector('[data-go]');
    if (!id || !this.book.find(id)) button?.remove();
    else if (!button) {
      const go = make('button', { type: 'button', className: 'button button-line button-small' }, this.editor.say('waiting-show'));
      go.dataset.go = '';
      go.addEventListener('click', () => this.choose(id));
      panel.querySelector('.buttons').append(go);
    }
  }
}
