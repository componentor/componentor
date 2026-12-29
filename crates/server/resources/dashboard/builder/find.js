// What the field at the top of the side finds besides new things to add: what is on the page already, what can be done here, and
// the other pages of the site.
import { api } from '../media/api.js';
import { drawing } from './add.js';
import { make } from './controls.js';

/** How many of each are shown. Whoever wants another one writes a little more. */
const MOST = 8;
const PAGE = 'M8.500 3.500H15L19.500 8v7.500a2 2 0 0 1-2 2h-9a2 2 0 0 1-2-2v-10a2 2 0 0 1 2-2ZM14.500 3.700v4.800h4.800M15.500 20.500h-9a3 3 0 0 1-3-3V8';

/** A drawing that is on the page already. */
const used = (name) => {
  const svg = drawing('');
  const one = document.createElementNS('http://www.w3.org/2000/svg', 'use');
  one.setAttribute('href', `#i-${name}`);
  svg.replaceChildren(one);
  return svg;
};

const plain = (words) => words.toLocaleLowerCase();
/** Whether every word that somebody wrote is somewhere in `words`. */
const fits = (wanted, words) => plain(wanted).split(/\s+/).every((word) => plain(words).includes(word));

export class Find {
  /** `commands` gives what can be done now, each with a `label`, a `run`, and `keys` when there are some. `choose` goes to an
   * element, and `back` to the page. `added` is the list of what can be added, which this comes after. */
  constructor(root, { book, catalog, say, commands, choose, back, page }) {
    Object.assign(this, { root, book, catalog, say, commands, choose, page });
    this.search = root.querySelector('[type="search"]');
    this.none = root.querySelector('[data-none]');
    this.added = root.querySelector('[data-all]');
    this.place = root.querySelector('[data-found]');
    this.search.addEventListener('input', () => this.show());
    this.search.addEventListener('keydown', (event) => {
      if (event.key === 'Enter' && this.none.hidden && !this.added.querySelector('section:not([hidden])')) this.place.querySelector('button, a')?.click();
      else if (event.key === 'ArrowDown') this.step(event, 1);
      // The first press empties the field.
      else if (event.key === 'Escape' && !this.search.value) back();
    });
    root.addEventListener('keydown', (event) => {
      if (event.target === this.search) return;
      if (event.key === 'ArrowDown') this.step(event, 1);
      if (event.key === 'ArrowUp') this.step(event, -1);
    });
  }

  /** The arrows go through everything that was found, and back to the field. */
  step(event, by) {
    const all = [this.search, ...this.root.querySelectorAll(':is([data-all], [data-found]) :is(button, a)')].filter((one) => one.checkVisibility());
    const next = all[all.indexOf(document.activeElement) + by];
    if (!next) return;
    event.preventDefault();
    event.stopPropagation();
    next.focus();
  }

  row({ label, more = '', icon, keys, run, href }) {
    const inside = [icon.use ? used(icon.use) : drawing(icon), make('span', {}, make('b', {}, label), more && ' ', more && make('small', {}, more)), ...(keys ? [make('kbd', {}, keys)] : [])];
    const row = href ? make('a', { className: 'build-found', href, 'data-after-save': '' }, ...inside) : make('button', { type: 'button', className: 'build-found' }, ...inside);
    if (run) row.addEventListener('click', run);
    return row;
  }

  group(name, rows) {
    return rows.length ? [make('section', { className: 'build-group' }, make('h2', {}, this.say(name)), make('div', {}, ...rows))] : [];
  }

  show() {
    const wanted = this.search.value.trim();
    this.asked = wanted;
    if (!wanted) {
      this.place.replaceChildren();
      return;
    }
    const commands = this.commands().filter(({ label }) => fits(wanted, label)).slice(0, MOST);
    // Only what an element says itself, or everything around a word would be found with it.
    const here = [...this.book.found.values()].map((element) => ({ element, label: this.catalog.nameOf(element), more: this.catalog.excerpt({ ...element, slots: null }) }))
      .filter(({ element, label, more }) => fits(wanted, `${label} ${this.catalog.label(element.type)} ${more}`)).slice(0, MOST);
    this.place.replaceChildren(
      ...this.group('find-do', commands.map((command) => this.row(command))),
      ...this.group('find-here', here.map(({ element, ...row }) => this.row({ ...row, icon: this.catalog.iconOf(element.type), run: () => this.choose(element.id) }))),
    );
    this.count();
    this.pages(wanted);
  }

  /** Whether there's anything at all, or the words about it. */
  count() {
    this.none.hidden = Boolean(this.place.childElementCount || this.added.querySelector('section:not([hidden])'));
  }

  /** The other pages, when the site has answered. An answer to what somebody wrote before is too late. */
  async pages(wanted) {
    const { ok, json } = await api('GET', `/content/page?limit=${MOST}&search=${encodeURIComponent(wanted)}`);
    if (!ok || this.asked !== wanted) return;
    const others = json.entries.filter(({ id }) => id !== this.page);
    this.place.append(...this.group('find-pages', others.map(({ id, title }) => this.row({ icon: PAGE, label: title || this.say('find-no-title'), href: `/dashboard/entries/${id}` }))));
    this.count();
  }
}
