// What can be put on a page: every element with its drawing, and sections that are made already, drawn as they'd look here. It's
// at the side, and once more where somebody presses a plus.
import { draw } from './miniature.js';
import { READY } from './values.js';

/** How wide a window the sections are drawn for. */
const WINDOW = 1100;

const make = (name, className, ...inside) => {
  const element = document.createElement(name);
  if (className) element.className = className;
  element.append(...inside);
  return element;
};

/** One of the drawings of the core. */
export function drawing(path) {
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  svg.setAttribute('viewBox', '0 0 24 24');
  svg.setAttribute('class', 'icon');
  svg.setAttribute('aria-hidden', 'true');
  const line = document.createElementNS('http://www.w3.org/2000/svg', 'path');
  line.setAttribute('d', path);
  svg.append(line);
  return svg;
}

/** A button with a section in it that is made already. */
export function sectionTile(section, { sample, look, isPart }) {
  const shot = make('span', isPart ? 'build-shot is-low' : 'build-shot');
  const tile = make('button', 'build-section', shot, make('span', '', section.label));
  tile.type = 'button';
  tile.dataset.section = section.name;
  const drawn = () => draw(shot, { ...sample({ text: section.text, is_ready: section.is_ready }), look, width: WINDOW, isPart });
  // A header is as high as it is, and that's known when it's drawn. There are few of them, so they're drawn at once.
  if (isPart) {
    drawn();
    return tile;
  }
  // The others have the same height before and after. Only those that somebody comes to are drawn.
  const seen = new IntersectionObserver(([{ isIntersecting }]) => {
    if (!isIntersecting) return;
    seen.disconnect();
    drawn();
  });
  seen.observe(tile);
  return tile;
}

export class Add {
  /** `root` has the field to search in, and a place for the rest. `chosen` hears what somebody pressed:
   * `{ type }` or `{ section }`. */
  constructor(root, { catalog, sample, look, chosen, say, isPart, part, values }) {
    Object.assign(this, { root, catalog, sample, look, say, isPart, part, fields: values });
    this.search = root.querySelector('[type="search"]');
    this.place = root.querySelector('[data-all]');
    this.none = root.querySelector('[data-none]');
    this.search.addEventListener('input', () => this.filter());
    this.search.addEventListener('keydown', (event) => {
      if (event.key !== 'Enter') return;
      event.preventDefault();
      this.best()?.click();
    });
    this.place.addEventListener('click', ({ target }) => {
      const tile = target.closest('button');
      if (!tile) return;
      const { type, section, value } = tile.dataset;
      chosen(type ? { type, value } : { section: this.catalog.sections.find(({ name }) => name === section) });
    });
    this.fill();
    this.filter();
  }

  fill() {
    const { catalog, part } = this;
    /** The content is only in what is around one, and a page is in its languages by itself. */
    const isHere = (type) => (type !== 'core/css' || catalog.mayWriteCss) && (type !== 'core/content' || part === 'single') && (type !== 'core/languages' || Boolean(part));
    // What a header and a footer are for comes first there.
    const isFirst = ({ name }) => Number(this.isPart && name === 'site');
    const groups = catalog.groups.toSorted((one, other) => isFirst(other) - isFirst(one)).map(({ name, label }) => {
      const tiles = catalog.elements.filter(({ group, type, is_off: isOff }) => group === name && !isOff && isHere(type)).map(({ type, icon, label: words, description }) => {
        const tile = make('button', 'build-tile', drawing(icon), make('span', '', words));
        tile.type = 'button';
        tile.dataset.type = type;
        if (description) tile.title = description;
        tile.dataset.words = `${words} ${description ?? ''}`.toLocaleLowerCase();
        return tile;
      });
      return this.group(label, make('div', 'build-tiles', ...tiles));
    });
    const sections = catalog.sections.map((section) => {
      const tile = sectionTile(section, this);
      tile.dataset.words = section.label.toLocaleLowerCase();
      return tile;
    });
    // A title, a date and so on, that are filled in by themselves: where there's one entry, and in a list of them.
    const values = Object.entries(READY).map(([value, { icon, element }]) => {
      const tile = make('button', 'build-tile is-value', drawing(icon), make('span', '', this.say(`from-entry-${value}`)));
      tile.type = 'button';
      Object.assign(tile.dataset, { type: element.type, value, words: this.say(`from-entry-${value}`).toLocaleLowerCase() });
      return tile;
    });
    this.values = this.group(this.say('from-tiles'), make('div', 'build-tiles', ...values));
    this.place.replaceChildren(this.values, ...groups, this.group(this.say('ready-made'), make('div', 'build-sections', ...sections)));
    this.fieldsAt(null);
  }

  /** The fields that there are inside `holder`, each filled in by itself. They come right after the title and the date. */
  fieldsAt(holder) {
    const groups = this.fields.tilesIn(holder);
    const key = JSON.stringify(groups);
    if (this.shownFields === key) return;
    this.shownFields = key;
    for (const group of this.fieldGroups ?? []) group.remove();
    this.fieldGroups = groups.map(([label, tiles]) => this.group(label, make('div', 'build-tiles', ...tiles.map(({ value, label: words, icon, type }) => {
      const tile = make('button', 'build-tile is-value', drawing(icon), make('span', '', words));
      tile.type = 'button';
      Object.assign(tile.dataset, { type, value, words: words.toLocaleLowerCase() });
      return tile;
    }))));
    this.values.after(...this.fieldGroups);
    this.filter();
  }

  group(label, tiles) {
    return make('section', 'build-group', make('h2', '', label), tiles);
  }

  /** Only what can be at this place: `holder` is the type of what it's in, or null for the page. */
  only(holder, isInList = false, id = null) {
    this.fieldsAt(id);
    this.isInList = isInList;
    this.allowed = (type) => this.catalog.takes(holder, type) || (holder === null && !this.catalog.kind(type).only_in);
    this.filter();
  }

  filter() {
    const wanted = this.search.value.trim().toLocaleLowerCase();
    let count = 0;
    for (const group of this.place.children) {
      let here = 0;
      for (const tile of group.querySelectorAll('button')) {
        const { words, type } = tile.dataset;
        tile.hidden = (group === this.values && !this.isInList && this.part !== 'single') || !words.includes(wanted) || !(this.allowed?.(type ?? 'core/section') ?? true);
        here += Number(!tile.hidden);
      }
      group.hidden = !here;
      count += here;
    }
    this.none.hidden = count > 0;
  }

  /** What somebody most likely means: what is called just that comes before what only tells about it. */
  best() {
    const wanted = this.search.value.trim().toLocaleLowerCase();
    if (!wanted) return null;
    const far = (tile) => {
      const name = tile.textContent.trim().toLocaleLowerCase();
      return [name === wanted, name.startsWith(wanted), name.includes(wanted), true].indexOf(true);
    };
    return [...this.place.querySelectorAll('button:not([hidden])')].toSorted((one, other) => far(one) - far(other))[0];
  }

  begin() {
    this.search.value = '';
    this.filter();
  }
}
