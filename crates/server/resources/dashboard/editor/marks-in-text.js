// What AI tools changed, right in the text where somebody writes. Nothing of it is in the text itself: the marks lie over it, in a
// layer of their own, and the text only makes room for them. So they can't be typed in, copied or saved.
import { holds } from './built.js';
import { Marks } from './marks.js';
import { carry } from './text.js';

/** The frame begins this far above the text it's around, and what comes after it this far below. */
const ABOVE = 10;
const BETWEEN = 22;
/** How far the frame is wider than the text. An item has its bullet inside. */
const BESIDE = 14;
const BULLET = 30;

const HIGHLIGHT = 'by-ai';

export class MarksInText extends Marks {
  constructor(editor, marks) {
    super(editor, marks);
    this.surface = editor.surface;
    this.roomed = new Set();
    this.resized = new ResizeObserver(() => requestAnimationFrame(() => this.layout()));
    this.resized.observe(this.surface.root);
    this.show();
  }

  get home() {
    return this.surface.root;
  }

  draw() {
    const before = new Set(this.panels.values());
    super.draw();
    const now = new Set(this.panels.values());
    for (const panel of before) if (!now.has(panel)) this.resized.unobserve(panel);
    for (const panel of now) if (!before.has(panel)) this.resized.observe(panel);
    this.layout();
  }

  arrange(wanted) {
    // In the order of the page, for the keyboard and for those who hear it.
    const { lines } = this.surface.page;
    const order = new Map(lines.map(({ id }, index) => [id, index]));
    const index = (about) => {
      const { below, above } = this.placeOf(about);
      return below ? order.get(below.id) : above ? -1 : lines.length;
    };
    const inText = [...wanted].filter(([, { place }]) => place.startsWith('block:'));
    inText.sort(([, one], [, other]) => index(one) - index(other)).forEach(([key], at) => {
      const panel = this.panels.get(key);
      if (this.layer.children[at] !== panel) this.layer.insertBefore(panel, this.layer.children[at] ?? null);
    });
    for (const [key, { place }] of wanted) {
      if (place.startsWith('block:')) continue;
      const panel = this.panels.get(key);
      panel.classList.add('mark-below');
      const box = this.editor.boxOf(place);
      if (panel.parentNode !== box) box.append(panel);
    }
  }

  /** In the text itself, new words are marked where they are. */
  isInText({ place, did }) {
    const [, id] = place.split(':');
    const isWritten = place.startsWith('block:') && !this.surface.page.lines.some((line) => line.id !== id && line.raw && holds(line.raw, id));
    return isWritten && did.every((one) => !one.words?.some(({ what }) => what === 'removed') && one.was === undefined);
  }

  /** The line above an element, for when the element itself is gone. */
  nearOf(place) {
    const { lines } = this.surface.page;
    const id = place.split(':')[1];
    const index = lines.findIndex((line) => isIn(line, id));
    return index < 0 ? this.anchor(this.seen.marks.find((mark) => mark.place === place)?.did[0].at)?.id : lines[index - 1]?.id;
  }

  /** The line that something is after or before, from the place it had in the page. */
  anchor(at = {}) {
    const { lines } = this.surface.page;
    const { after, before, end_of: owner } = at;
    return (after && lines.findLast((line) => isIn(line, after)))
      || (owner && lines.findLast((line) => isIn(line, owner)))
      || (before === undefined && after === undefined ? lines.at(-1) : null);
  }

  /** The line that a panel goes below, and where its frame begins, if it has one. */
  placeOf({ place, did, near }) {
    const { lines } = this.surface.page;
    const [, id] = place.split(':');
    const inside = lines.filter((line) => isIn(line, id));
    if (inside.length) {
      const [own] = inside;
      const isLine = own.id === id;
      return { below: isLine ? own : inside.at(-1), from: did && (isLine ? this.surface.blockOf(id) : this.surface.boxes.get(id)), first: own, depth: isLine ? 0 : 20 - own.lists.indexOf(id) };
    }
    const removed = did?.find(({ what }) => what === 'removed');
    const below = did ? this.anchor(removed?.at) : lines.find((line) => line.id === near);
    // Only the empty line to write in is there.
    const isBlank = lines.length === 1 && !lines[0].text && lines[0].type === 'paragraph';
    return below && !isBlank ? { below } : { above: lines[0] };
  }

  /** Make room in the text, and put every frame and panel where it belongs. */
  layout() {
    if (!this.layer.childElementCount && !this.roomed.size) {
      this.highlight();
      return;
    }
    const { surface, layer } = this;
    const all = [...this.panels].filter(([, panel]) => panel.parentNode === layer).map(([key, panel]) => {
      const about = key.startsWith('mark ') ? this.seen.marks.find(({ place }) => key === `mark ${place}`) : this.undone.find(({ place }) => key === `undone ${place}`);
      return { panel, ...this.placeOf(about) };
    });
    const origin = layer.getBoundingClientRect();
    const phone = matchMedia('(max-width: 40rem)').matches;
    for (const one of all) {
      const beside = phone ? 8 : BESIDE;
      const left = one.from ? one.from.getBoundingClientRect().left - origin.left - (one.first.lists.length && one.from.dataset.block ? BULLET - BESIDE + beside : beside) : -beside;
      // In parts of the text's own width, so that nothing sticks out before this runs again in a narrower window.
      const style = { left: `${left}px`, width: `calc(100% + ${beside - left}px)` };
      if (one.panel.style.left !== style.left || one.panel.style.width !== style.width) Object.assign(one.panel.style, style);
      one.room = one.panel.querySelector('.mark-room');
      one.end = one.panel.querySelector('.mark-end');
    }
    for (const one of all) one.height = one.end.offsetHeight;
    // First the element's own answer, then what was after it, then what is around it.
    all.sort((one, other) => (one.from ? one.depth : 1) - (other.from ? other.depth : 1));
    const rooms = new Map();
    const roomFor = (line) => {
      const element = surface.blockOf(line.id);
      if (!rooms.has(element)) rooms.set(element, { above: 0, below: 0 });
      return rooms.get(element);
    };
    for (const one of all) {
      if (one.above) {
        const room = roomFor(one.above);
        one.up = room.above + BETWEEN + one.height;
        room.above = one.up;
        continue;
      }
      const room = roomFor(one.below);
      if (!one.from) room.below += BETWEEN;
      one.down = room.below;
      room.below += one.height;
      if (one.from) roomFor(one.first).isFramed = true;
    }
    for (const element of this.roomed) if (!rooms.has(element)) element.style.marginTop = element.style.marginBottom = '';
    for (const [element, { above, below, isFramed }] of rooms) {
      const margins = [above || isFramed ? `${above + BETWEEN}px` : '', below ? `${below + BETWEEN}px` : ''];
      if (element.style.marginTop !== margins[0]) [element.style.marginTop] = margins;
      if (element.style.marginBottom !== margins[1]) [, element.style.marginBottom] = margins;
    }
    this.roomed = new Set(rooms.keys());
    // Everything is read before anything is written, so the browser works out the page once.
    const now = layer.getBoundingClientRect();
    for (const one of all) {
      const line = surface.blockOf((one.below ?? one.above).id).getBoundingClientRect();
      if (one.above) one.top = line.top - now.top - one.up;
      else if (one.from) {
        one.top = one.from.getBoundingClientRect().top - now.top - ABOVE;
        one.space = line.bottom - now.top + one.down - one.top;
      } else one.top = line.bottom - now.top + one.down;
    }
    for (const { panel, room, top, space = 0 } of all) {
      panel.style.top = `${top}px`;
      room.style.height = `${space}px`;
      panel.classList.toggle('is-around', space > 0);
    }
    this.highlight();
  }

  /** Mark the words themselves. */
  highlight() {
    if (!globalThis.Highlight) return;
    const lines = new Map(this.surface.page.lines.map((line) => [line.id, line]));
    const ranges = [];
    const add = ({ id }, from, to) => {
      if (from >= to) return;
      const range = document.createRange();
      range.setStart(...this.surface.pointAt({ id, offset: from }));
      range.setEnd(...this.surface.pointAt({ id, offset: to }));
      ranges.push(range);
    };
    for (const { place, did, inside } of this.seen.marks) {
      if (!place.startsWith('block:')) continue;
      const id = place.slice(6);
      if (did.some(({ what }) => what === 'added')) {
        for (const one of [id, ...inside]) {
          const line = lines.get(one);
          if (line) add(line, 0, line.text.length);
        }
      }
      const words = did.find((one) => one.words)?.words.filter(({ what }) => what !== 'removed');
      const line = lines.get(id);
      if (!words || !line) continue;
      // What the person has written since moves the words along.
      const said = words.map(({ text }) => text).join('');
      let at = 0;
      for (const { what, text } of words) {
        if (what === 'added') add(line, carry(said, line.text, at), carry(said, line.text, at + text.length));
        at += text.length;
      }
    }
    if (ranges.length) CSS.highlights.set(HIGHLIGHT, new Highlight(...ranges));
    else CSS.highlights.delete(HIGHLIGHT);
  }
}

/** Whether a line is this element, or in it. */
const isIn = (line, id) => line.id === id || line.quote === id || line.lists.includes(id) || (line.raw && holds(line.raw, id));
