// The page in its frame, seen from outside: it's told what to show, and says what somebody did there. Nothing in the frame can
// reach out of it, so everything between the two is a message (see `canvas/begin.js`).

/** As wide as most windows of each kind are. A computer's is as wide as there's room, but never narrower. */
const USUAL = { base: 1200, tablet: 820, phone: 390 };

/** The same where the site says itself below which widths a window is a tablet and a phone: always one that it counts as that. */
const widthsOf = ({ tablet, phone }) => ({ base: Math.max(USUAL.base, tablet), tablet: Math.min(Math.max(USUAL.tablet, phone), tablet - 1), phone: Math.min(USUAL.phone, phone - 1) });

/** How small the page can be drawn before nobody reads it. */
const READABLE = .63;

export class Frame {
  /** `heard` has a function for each thing that the frame says. */
  constructor(element, { heard }) {
    this.element = element;
    this.room = element.parentElement;
    this.width = 'base';
    this.widths = USUAL;
    this.scale = 1;
    this.heard = heard;
    /** How often it was told what to show, and the last of them that is on its screen. */
    this.told = 0;
    this.shown = 0;
    this.waiting = [];
    this.ready = new Promise((resolve) => { this.isReady = resolve; });
    addEventListener('message', ({ source, data }) => {
      if (source !== element.contentWindow || typeof data?.say !== 'string') return;
      if (data.say === 'ready') this.isReady(data);
      else if (data.say === 'shown') this.caughtUp(data.number);
      else if (Object.hasOwn(heard, data.say)) heard[data.say](data);
    });
    new ResizeObserver(() => this.fit()).observe(this.room);
  }

  /** The keyboard goes on in the frame. When a key in the frame has just brought it to a field, Firefox leaves it there unless the field
   * lets it go first. */
  focus() {
    if (document.activeElement !== this.element) document.activeElement?.blur();
    this.element.focus();
  }

  tell(what, more = {}) {
    this.element.contentWindow.postMessage({ do: what, ...more }, '*');
  }

  /** Show a page. What somebody writes there meanwhile, they write without having seen it: see `whenShown`. */
  show(page) {
    this.told += 1;
    this.tell('show', { ...page, number: this.told });
  }

  /** A promise for when everything is on its screen that it was told to show, or null when it is. */
  whenShown() {
    if (this.shown === this.told) return null;
    return new Promise((resolve) => { this.waiting.push([this.told, resolve]); });
  }

  caughtUp(number) {
    this.shown = number;
    const isDone = ([until]) => until <= number;
    const done = this.waiting.filter(isDone);
    this.waiting = this.waiting.filter((one) => !isDone(one));
    for (const [, resolve] of done) resolve();
  }

  /** Load it, and give it what it needs. Gives the look of the site. */
  async open(address, names) {
    this.element.src = address;
    const { look, dir } = await this.ready;
    this.tell('names', names);
    this.dir = dir;
    this.fit();
    return look;
  }

  /** The widest one with letters that can be read here. On a phone, that is a phone. */
  widthThatFits() {
    const { clientWidth } = this.room;
    return Object.keys(this.widths).find((name) => clientWidth / this.widths[name] >= READABLE) ?? 'phone';
  }

  /** What the site counts as a tablet and a phone, as the tokens of its design. */
  screens(tokens) {
    this.widths = widthsOf(Object.fromEntries(tokens.map(({ name, value }) => [name.slice(name.indexOf('.') + 1), value])));
    this.fit();
  }

  /** Show it as it is on a wide or a narrow window. */
  as(width) {
    this.width = width;
    this.fit();
  }

  /** The page is as wide as its window would be, and drawn so small that all of it is seen. */
  fit() {
    const { clientWidth, clientHeight } = this.room;
    if (!clientWidth) return;
    const wanted = this.widths[this.width];
    const width = this.width === 'base' ? Math.max(wanted, clientWidth) : wanted;
    this.scale = Math.min(1, clientWidth / width);
    const { style } = this.element;
    style.width = `${width}px`;
    style.height = `${clientHeight / this.scale}px`;
    style.transform = `scale(${this.scale})`;
    style.insetInlineStart = `${Math.max(0, (clientWidth - width * this.scale) / 2)}px`;
    this.tell('scale', { scale: this.scale });
  }

  /** Show it from left to right or the other way, whatever language it's in. */
  turn(dir) {
    this.dir = dir;
    this.tell('direction', { dir });
  }

  /** A point in this window as it is in the frame. */
  inside({ clientX, clientY }) {
    const { left, top } = this.element.getBoundingClientRect();
    return { x: (clientX - left) / this.scale, y: (clientY - top) / this.scale };
  }

  /** Whether that point is in the frame. */
  holds(point) {
    const { x, y } = this.inside(point);
    return x >= 0 && y >= 0 && x <= this.element.offsetWidth && y <= this.element.offsetHeight;
  }

  /** And the other way. */
  outside({ x, y }) {
    const { left, top } = this.element.getBoundingClientRect();
    return { clientX: left + x * this.scale, clientY: top + y * this.scale };
  }
}
