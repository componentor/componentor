// As it was released in 0.3.0. The test "words that a window of 0.3.0 kept" writes in this editor. Never change it.
// Asks for the descriptions that are missing, once, before something is published. They are written right there, and nobody
// has to.
import { $, $$, counted } from '../media/common.js';
import { copyOfShot } from './dragging.js';

export class Reminder {
  constructor(dialog, pictures) {
    Object.assign(this, { dialog, pictures });
    this.button = $('[value="publish"]', dialog);
    dialog.addEventListener('close', () => this.answered?.(dialog.returnValue === 'publish'));
  }

  /** Whether to go on. */
  async ask() {
    const missing = this.pictures.missing();
    if (!missing.length) return true;
    for (const says of $$('[data-one]', this.dialog)) {
      says.textContent = counted(says.dataset.one, says.dataset.many, missing.length);
    }
    $('[data-reminders]', this.dialog).replaceChildren(...missing.map(([figure, place]) => this.row(figure, place)));
    this.count();
    this.dialog.returnValue = '';
    this.dialog.showModal();
    return new Promise((answered) => {
      this.answered = answered;
    });
  }

  /** One picture. What is written goes to the picture at once. */
  row(figure, place) {
    const row = $('template[data-reminder]').content.firstElementChild.cloneNode(true);
    const shot = copyOfShot(figure);
    if (shot) $('.tile-view', row).append(shot);
    $('.tile-view', row).classList.toggle('is-drawing', Boolean($('.is-drawing', figure)));
    const [text, decoration] = [$('textarea', row), $('.check', row)];
    const say = (settings, kind) => {
      if (place.isThere) place.say(settings, kind);
      this.count();
    };
    text.addEventListener('input', () => {
      if (text.value.trim()) decoration.checked = false;
      say({ description: text.value, decorative: decoration.checked }, 'description');
    });
    decoration.addEventListener('change', () => say({ decorative: decoration.checked }));
    return row;
  }

  count() {
    this.button.textContent = this.pictures.missing().length ? this.button.dataset.without : this.button.dataset.with;
  }
}
