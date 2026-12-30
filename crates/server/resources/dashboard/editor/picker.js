// The library in a dialog, to pick one picture from. It gets its pictures from the API, and more of them when someone
// comes to the end.
import { api } from '../media/api.js';
import { $ } from '../media/common.js';

/** How long someone stops typing before the search begins, in milliseconds. */
const PAUSE = 250;
/** How far before the end more is asked for. */
const EARLY = '300px';

export class Picker {
  /** `shown` gives the element for a picture of the library, `picked` gets the one that was chosen, and `chose` a file. Who opens it for
   * several gives its own `picked` and `chose`, which get a list. */
  constructor(dialog, { shown, picked, chose, failed }) {
    Object.assign(this, { dialog, shown, failed, usual: { picked: ([picture]) => picked(picture), chose: ([file]) => chose(file) } });
    this.now = this.usual;
    this.tiles = $('.tiles', dialog);
    this.search = $('[data-search]', dialog);
    this.use = $('[data-use]', dialog);
    this.none = $('[data-none]', dialog);
    this.template = $('template[data-picker-tile]');
    this.pictures = new Map();
    this.end = new IntersectionObserver(([{ isIntersecting }]) => isIntersecting && this.next && this.more(), { root: $('.picker-tiles', dialog), rootMargin: EARLY });
    this.end.observe(this.none.parentElement.appendChild(document.createElement('i')));
    this.search.addEventListener('input', () => {
      clearTimeout(this.pause);
      this.pause = setTimeout(() => this.begin(), PAUSE);
    });
    this.search.addEventListener('keydown', (event) => {
      if (event.key !== 'Enter') return;
      event.preventDefault();
      this.begin();
    });
    dialog.addEventListener('change', ({ target }) => {
      if (target.name === 'picture') {
        // What was chosen counts too when another search doesn't find it.
        if (!this.now.several) this.chosen.clear();
        this.chosen[target.checked ? 'add' : 'delete'](target.value);
        this.use.disabled = !this.chosen.size;
      }
      if (!target.matches('[data-files]')) return;
      const files = [...target.files];
      const { chose } = this.now;
      dialog.close();
      if (files.length) chose(files);
    });
    this.tiles.addEventListener('dblclick', ({ target }) => !this.now.several && target.closest('.tile') && this.use.click());
    dialog.addEventListener('close', () => {
      const chosen = dialog.returnValue === 'use' ? [...this.chosen] : [];
      dialog.returnValue = '';
      if (chosen.length) this.now.picked(chosen.map((id) => this.pictures.get(id)));
    });
  }

  open(now = this.usual) {
    this.now = now;
    this.chosen = new Set();
    $('form', this.dialog).reset();
    for (const input of this.dialog.querySelectorAll('[data-files]')) input.multiple = Boolean(now.several);
    this.dialog.showModal();
    this.begin();
  }

  /** The newest first, or those that match. */
  begin() {
    clearTimeout(this.pause);
    this.next = null;
    return this.more(true);
  }

  async more(isNew = false) {
    // Only the answer to the last question counts.
    const asked = Symbol('question');
    this.asked = asked;
    const [text, after] = [this.search.value.trim(), this.next];
    this.next = null;
    const query = new URLSearchParams({ limit: 40, ...(text && { search: text }), ...(after && { after }) });
    const { ok, json } = await api('GET', `/media?${query}`);
    if (this.asked !== asked || !this.dialog.open) return;
    if (!ok) {
      this.dialog.close();
      this.failed();
      return;
    }
    if (isNew) {
      this.tiles.replaceChildren();
      this.use.disabled = !this.chosen.size;
    }
    for (const picture of json.pictures) {
      const tile = this.template.content.firstElementChild.cloneNode(true);
      const input = $('input', tile);
      Object.assign(input, { value: picture.id, type: this.now.several ? 'checkbox' : 'radio', checked: this.chosen.has(picture.id) });
      input.classList.toggle('check', Boolean(this.now.several));
      $('.tile-view', tile).classList.toggle('is-drawing', picture.file.format === 'svg');
      $('.tile-view', tile).append(this.shown(picture));
      $('b', tile).textContent = picture.name;
      this.pictures.set(picture.id, picture);
      this.tiles.append(tile);
    }
    this.none.hidden = this.tiles.childElementCount > 0;
    this.none.textContent = text ? this.none.dataset.other : this.none.dataset.empty;
    this.next = json.next;
    // The end can be in view still, and then the browser says nothing new about it.
    const mark = this.none.parentElement.lastElementChild;
    this.end.unobserve(mark);
    this.end.observe(mark);
  }
}
