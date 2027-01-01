
// ---- What is drawn over the page: a line around what is chosen, with its tools, and where something lands. All of it is in
// a shadow root, so the page's own look doesn't reach it, and it doesn't reach the page.

const DRAWINGS = {
  grip: 'M9 6h.01M15 6h.01M9 12h.01M15 12h.01M9 18h.01M15 18h.01',
  out: 'M6 4.5h12A1.5 1.5 0 0 1 19.5 6v12a1.5 1.5 0 0 1-1.5 1.5H6A1.5 1.5 0 0 1 4.5 18V6A1.5 1.5 0 0 1 6 4.5ZM9.5 9.5h5v5h-5Z',
  up: 'M12 19.5v-15M6 10.5l6-6 6 6',
  down: 'M12 4.5v15M6 13.5l6 6 6-6',
  copy: 'M9.5 8.5h9a1.5 1.5 0 0 1 1.5 1.5v9a1.5 1.5 0 0 1-1.5 1.5h-9A1.5 1.5 0 0 1 8 19v-9a1.5 1.5 0 0 1 1.5-1.5ZM5.5 15.5H5A1.5 1.5 0 0 1 3.5 14V5A1.5 1.5 0 0 1 5 3.5h9A1.5 1.5 0 0 1 15.5 5v.5',
  remove: 'M4 7h16M9 7V5.5a1.5 1.5 0 0 1 1.5-1.5h3A1.5 1.5 0 0 1 15 5.5V7M6 7l.8 11.1a2 2 0 0 0 2 1.9h6.4a2 2 0 0 0 2-1.9L18 7',
  bold: 'M7.5 5H13a3.4 3.4 0 0 1 0 6.8H7.5ZM7.5 11.8h6.3a3.6 3.6 0 0 1 0 7.2H7.5Z',
  italic: 'M10 5h7M7 19h7M13.5 5l-3 14',
  link: 'M10 14a4 4 0 0 0 5.7 0l3.6-3.6a4 4 0 0 0-5.7-5.7l-1.1 1.1M14 10a4 4 0 0 0-5.7 0l-3.6 3.6a4 4 0 0 0 5.7 5.7l1.1-1.1',
  add: 'M12 5v14M5 12h14',
  play: 'M8 5.500v13l10.500-6.500Z',
};
const SVG = 'http://www.w3.org/2000/svg';
const drawing = (name) => {
  const svg = document.createElementNS(SVG, 'svg');
  svg.setAttribute('viewBox', '0 0 24 24');
  svg.setAttribute('aria-hidden', 'true');
  const path = document.createElementNS(SVG, 'path');
  path.setAttribute('d', DRAWINGS[name] ?? name);
  svg.append(path);
  return svg;
};
const make = (name, className, ...inside) => {
  const element = document.createElement(name);
  if (className) element.className = className;
  element.append(...inside);
  return element;
};

const over = make('div', 'over');
const drawn = over.attachShadow({ mode: 'open' });
const drawnLook = new CSSStyleSheet();
drawnLook.replaceSync(`
  /* Whatever CSS somebody has on the page, these stay where they are: what is important in here wins over what is important there.
   * How large it is comes from cover(). */
  :host { all: initial !important; position: absolute !important; z-index: 2147483647 !important; top: 0 !important; left: 0 !important; width: var(--over-width, 0) !important; height: var(--over-height, 0) !important; overflow: var(--over-flow, visible) !important; pointer-events: none !important; font: 500 13px/1 "Instrument Sans", system-ui, sans-serif !important; color-scheme: light !important; }
  :host::before, :host::after { content: none !important; }
  * { box-sizing: border-box; }
  [hidden] { display: none !important; }
  .box { position: absolute; border-radius: 5px; }
  .near { outline: 1px solid #2d6fdc99; outline-offset: -1px; }
  .chosen { outline: 2px solid #2d6fdc; outline-offset: -1px; }
  .takes { outline: 2px solid #2d6fdc; outline-offset: -2px; background: #2d6fdc14; }
  .line { position: absolute; border-radius: 9px; background: #2d6fdc; box-shadow: 0 0 0 2px #fff; }
  .line::before, .line::after { content: ""; position: absolute; width: 10px; height: 10px; border: 2px solid #2d6fdc; border-radius: 50%; background: #fff; }
  .line.is-flat::before { top: -3px; left: -5px; } .line.is-flat::after { top: -3px; right: -5px; }
  .line.is-up::before { left: -3px; top: -5px; } .line.is-up::after { left: -3px; bottom: -5px; }
  .tools { position: absolute; display: flex; align-items: center; height: 34px; padding: 2px; border-radius: 9px; background: #15181c; color: #fff; box-shadow: 0 0 0 1px #ffffff2e, 0 6px 18px #15181c40; pointer-events: auto; transform-origin: 0 0; white-space: nowrap; }
  .tools button, .add { display: inline-grid; place-items: center; width: 30px; height: 30px; margin: 0; padding: 0; border: 0; border-radius: 7px; background: none; color: inherit; font: inherit; cursor: pointer; }
  .tools button:hover { background: #ffffff24; } .tools button[aria-pressed="true"] { background: #fff; color: #15181c; }
  .tools button:focus-visible, .add:focus-visible { outline: 2px solid #8fbaff; outline-offset: 1px; }
  .tools .name { display: inline-flex; gap: 4px; align-items: center; width: auto; padding: 0 8px 0 4px; cursor: grab; touch-action: none; }
  .tools i { width: 1px; height: 18px; margin: 0 3px; background: #ffffff33; }
  svg { width: 18px; height: 18px; fill: none; stroke: currentColor; stroke-width: 1.7; stroke-linecap: round; stroke-linejoin: round; }
  .grip { stroke-width: 2.6; }
  .tools > i:has(+ [hidden]) { display: none; }
  /* Where nothing near the element is free, it's at the edge of the window, as wide as that, and what is chosen is above it. */
  .tools.is-strip { position: fixed; top: auto; bottom: 0; left: 0; height: 40px; border-radius: 0; justify-content: center; transform-origin: 0 100%; box-shadow: 0 -1px 0 #ffffff2e; overflow-x: auto; }
  .tools.is-strip.is-above { top: 0; bottom: auto; transform-origin: 0 0; box-shadow: 0 1px 0 #ffffff2e; }
  .add { position: absolute; width: 26px; height: 26px; border-radius: 50%; background: #2d6fdc; color: #fff; box-shadow: 0 0 0 2px #fff, 0 2px 8px #15181c40; pointer-events: auto; transform: translate(-50%, -50%) scale(var(--one, 1)); }
  .add:hover { background: #1f56b3; } .add svg { width: 16px; height: 16px; stroke-width: 2.2; }
  @media (pointer: coarse) { .tools, .tools.is-strip { height: 48px; } .tools button { width: 44px; height: 44px; } .tools .name { width: auto; } .add { width: 36px; height: 36px; } .add::after { content: ""; position: absolute; inset: -5px; } }
  @media (forced-colors: active) { .near, .chosen, .takes { outline-color: Highlight; } .line { background: Highlight; } .tools { border: 1px solid; } }
`);
drawn.adoptedStyleSheets = [drawnLook];

const near = make('div', 'box near');
const chosen = make('div', 'box chosen');
const taking = make('div', 'box takes');
const line = make('div', 'line');
const tools = make('div', 'tools');
const [before, after] = ['before', 'after'].map((where) => {
  const button = make('button', 'add', drawing('add'));
  button.type = 'button';
  button.dataset.where = where;
  return button;
});
tools.setAttribute('role', 'toolbar');
drawn.append(near, taking, chosen, line, before, after, tools);
for (const one of [near, chosen, taking, line, tools, before, after]) one.hidden = true;
document.body.append(over);

/** No CSS of the page has a say in these. */
const setOver = (name, value) => over.style.setProperty(name, value, 'important');
const size = (flow, width, height) => {
  setOver('--over-flow', flow);
  setOver('--over-width', width);
  setOver('--over-height', height);
};

/** How wide the page is by itself. */
let pageWidth = 0;
/** Lie over all of the page and no more. What is drawn at its edge is cut off there: if it stuck out, it would give the page a
 * scrollbar, which takes room from the page, so that more sticks out. */
function cover() {
  const root = document.documentElement;
  size('clip', '0', '0');
  const { scrollWidth, scrollHeight, clientWidth } = root;
  pageWidth = scrollWidth;
  // Beside the window, a page that is wider goes to the left or to the right.
  size(scrollWidth > clientWidth ? 'visible' : 'clip', '100%', `${scrollHeight}px`);
}

/** Where an element is on the whole page, and not only in the window. */
const areaOf = (element) => {
  const { left, top, width, height } = element.getBoundingClientRect();
  return { left: left + scrollX, top: top + scrollY, width, height };
};
/** A little room around it, so that a line never touches the letters. Not outside the page, where nobody would see the line. */
const around = ({ left, top, width, height }) => {
  const room = 4 / state.scale;
  const [start, end] = [Math.max(0, left - room), Math.min(pageWidth, left + width + room)];
  const from = Math.max(0, top - room);
  return { left: start, top: from, width: end - start, height: top + height + room - from };
};
const put = (box, { left, top, width, height }) => {
  box.style.cssText = `left:${left}px;top:${top}px;width:${width}px;height:${height}px`;
  box.hidden = false;
};

let hovered = null;
let toolsFor = null;
/** Whether whoever uses the keyboard was in the tools, or comes back to them. */
let isToolFocused = false;
/** Whether the last thing that somebody pressed was a key. After the mouse, a key is for the page again. */
let isWithKeys = false;
for (const [name, isKey] of [['keydown', true], ['pointerdown', false]]) document.addEventListener(name, () => { isWithKeys = isKey; }, { capture: true });
/** Where the tools are now, as long as nothing is in the way there. */
let toolsAt = { id: null, name: null };

/** Where somebody last pressed on the page, in the page and not in the window, and how much around it is the same place. The next
 * press may be there too, as in a double one, and it's for what they saw there. So nothing is drawn on it, and the page doesn't move
 * away under it. After a press on the tools, a key, or a choice outside of the frame, there's no such place. */
let pressed = null;
document.addEventListener('pointerdown', (event) => {
  if (!event.isPrimary) return;
  // A finger or a pen comes down less exactly than a mouse.
  const room = (event.pointerType === 'mouse' ? 6 : 24) / state.scale;
  const [x, y] = [event.clientX + scrollX, event.clientY + scrollY];
  pressed = event.composedPath().includes(over) ? null : { left: x - room, top: y - room, right: x + room, bottom: y + room };
}, { capture: true });
document.addEventListener('keydown', () => { pressed = null; }, { capture: true });

/** The tool that somebody has pressed and not let go of yet. Until they do, the tools stay where they are, or it would be let go of
 * on another one. */
let held = null;
const letGoOfTool = () => {
  if (!held) return;
  held = null;
  drawAgain();
};
document.addEventListener('pointerdown', (event) => { held = event.composedPath().find((one) => one.nodeName === 'BUTTON' && drawn.contains(one)) ?? null; }, { capture: true });
// It ends with a click, after what the click does. Where it's let go of somewhere else, there's none.
for (const name of ['click', 'pointercancel', 'contextmenu', 'keydown']) addEventListener(name, letGoOfTool);
addEventListener('pointerup', (event) => event.composedPath().includes(held) || letGoOfTool());

function button(name, act, words = say(name)) {
  const one = make('button', '', drawing(name));
  one.type = 'button';
  one.title = words;
  one.setAttribute('aria-label', words);
  one.addEventListener('click', act);
  return one;
}

/** What the tools are for now: those of a text, or of an element, with the button that plays it when it moves. */
const toolsOf = (element) => (writing ? 'writing' : `${idOf(element)}${hasMotion(element) ? ' moves' : ''}`);

/** The tools at the chosen element. While somebody writes in it, they are those for the text. */
function fillTools(element) {
  const { label } = kindOf(element);
  toolsFor = toolsOf(element);
  const had = isWithKeys && drawn.activeElement?.dataset.tool;
  if (writing) {
    const { rich } = writing;
    tools.setAttribute('aria-label', say('text-tools'));
    tools.replaceChildren(
      ...(rich ? ['bold', 'italic', 'link'].map((name) => {
        const one = button(name, () => format(name));
        one.dataset.look = name;
        // The place in the text stays where it is.
        one.addEventListener('pointerdown', (event) => event.preventDefault());
        return one;
      }) : []),
      ...(rich ? [make('i')] : []),
      button('M5 12.5l4.5 4.5L19 7', () => stopWriting(true), say('done')),
    );
    return;
  }
  tools.setAttribute('aria-label', label ?? '');
  const name = make('button', 'name', drawing('grip'), label ?? say('unknown'));
  name.firstChild.classList.add('grip');
  name.type = 'button';
  name.dataset.grip = '';
  name.setAttribute('aria-label', `${say('move')}: ${label ?? ''}`);
  // A pointer drags it. A key lifts it, and then the arrows carry it.
  name.addEventListener('click', ({ detail }) => detail === 0 && liftByKeys(find(state.chosen)));
  const act = (what) => {
    const one = button(what, () => tell('do', { what, id: state.chosen }));
    one.dataset.tool = what;
    return one;
  };
  const plays = button('play', () => find(state.chosen) && play(find(state.chosen)));
  plays.dataset.tool = 'play';
  const more = button('add', ({ target, detail }) => askToAdd(target, 'after', detail === 0), say('add-after'));
  more.dataset.more = '';
  tools.replaceChildren(name, make('i'), ...(holderOf(element) === page ? [] : [act('out')]), act('up'), act('down'), act('copy'), act('remove'), ...(hasMotion(element) ? [make('i'), plays] : []), make('i'), more);
  // Never on what deletes: the next press would take away another one.
  if (had) (had === 'remove' ? name : tools.querySelector(`[data-tool="${had}"]`) ?? name).focus();
}

// Nothing that is drawn here lies on words or pictures, neither of what is chosen nor of what is beside it.

const PICTURES = ['IMG', 'svg', 'VIDEO', 'IFRAME', 'CANVAS', 'HR', 'INPUT', 'TEXTAREA'];
const meets = (one, other) => one.left < other.right && one.right > other.left && one.top < other.bottom && one.bottom > other.top;
const isOnPress = ({ left, top, width, height }) => Boolean(pressed) && meets({ left, top, right: left + width, bottom: top + height }, pressed);

/** Whether an element has words or a picture of its own in a part of the window. */
function hasInk(element, box) {
  if (PICTURES.includes(element.nodeName)) return meets(element.getBoundingClientRect(), box);
  const range = document.createRange();
  return [...element.childNodes].some((node) => {
    if (node.nodeType !== Node.TEXT_NODE || !node.data.trim()) return false;
    range.selectNodeContents(node);
    return [...range.getClientRects()].some((rect) => meets(rect, box));
  });
}

/** Whether a part of the page is in the window, empty, and not where somebody has just pressed. With `beside`, it's also outside
 * every element that isn't around that one, so that there's nothing at all to press there. */
function isFree({ left, top, width, height }, beside = null) {
  if (isOnPress({ left, top, width, height })) return false;
  const box = { left: left - scrollX, top: top - scrollY, right: left - scrollX + width, bottom: top - scrollY + height };
  const { clientWidth, clientHeight } = document.documentElement;
  if (box.left < 0 || box.top < 0 || box.right > clientWidth || box.bottom > clientHeight) return false;
  // Nobody can press these here, so they aren't found under a point.
  if ([...document.querySelectorAll('body > :is(header, footer), .main-picture')].filter((one) => one !== sitePart).some((one) => meets(one.getBoundingClientRect(), box))) return false;
  const seen = new Set([over]);
  const [across, down] = [Math.ceil(width / 24), Math.ceil(height / 12)];
  for (let row = 0; row <= down; row += 1) {
    for (let column = 0; column <= across; column += 1) {
      const found = document.elementsFromPoint(box.left + (width * column) / across, box.top + (height * row) / down);
      for (const element of found) {
        if (seen.has(element)) continue;
        seen.add(element);
        if (hasInk(element, box)) return false;
        const block = beside && blockOf(element);
        if (block && block !== beside && !block.contains(beside) && meets(block.getBoundingClientRect(), box)) return false;
      }
    }
  }
  return true;
}

/** Whether there's no room for anything at the element itself, as on a phone. */
const isSmall = () => document.documentElement.clientWidth * state.scale < 640 || matchMedia('(pointer: coarse)').matches;

/** Put the tools at the nearest place where they hide nothing. */
function placeTools(element, area, one) {
  tools.classList.remove('is-strip', 'is-above');
  tools.style.cssText = 'left:0;top:0';
  const [width, height] = [tools.offsetWidth * one, tools.offsetHeight * one];
  const { clientWidth, clientHeight } = document.documentElement;
  const gap = 8 * one;
  const [start, end] = isTurned() ? [area.left + area.width - width, area.left] : [area.left, area.left + area.width - width];
  const [above, below] = [area.top - gap - height, area.top + area.height + gap];
  const inIt = Math.max(area.top, scrollY) + gap;
  const [before, after] = [area.left - gap - width, area.left + area.width + gap];
  const spots = {
    above: [start, above], over: [end, above], beside: [isTurned() ? before : after, area.top], 'other-side': [isTurned() ? after : before, area.top],
    'inside-end': [end - gap, inIt], 'inside-start': [start + gap, inIt], below: [start, below], under: [end, below],
  };
  const fits = ([left, top], isStuck) => ({ left: isStuck ? left : Math.max(scrollX + gap / 2, Math.min(left, scrollX + clientWidth - width - gap / 2)), top, width, height });
  // Something as low as a line of text has them beside it first, and not on its own empty part.
  const isLow = area.height < 3 * height;
  const names = isSmall() ? [] : Object.keys(spots).sort((name, other) => isLow * (name.startsWith('inside') - other.startsWith('inside')));
  const id = `${idOf(element)} ${Boolean(writing)}`;
  // They stay where they are for as long as that is free, so that nothing jumps while somebody writes.
  if (toolsAt.id === id && names.includes(toolsAt.name) && isFree(fits(spots[toolsAt.name], ['beside', 'other-side'].includes(toolsAt.name)))) names.splice(0, Infinity, toolsAt.name);
  const isOk = (name, beside) => isFree(fits(spots[name], ['beside', 'other-side'].includes(name)), beside);
  const name = names.find((one) => isOk(one, element)) ?? names.find((one) => isOk(one));
  if (name) {
    const box = fits(spots[name], ['beside', 'other-side'].includes(name));
    toolsAt = { id, name };
    tools.style.cssText = `left:${box.left}px;top:${box.top}px;transform:scale(${one})`;
    return box;
  }
  const isNew = toolsAt.id !== id || !toolsAt.edge;
  tools.classList.add('is-strip');
  tools.style.cssText = `width:${clientWidth / one}px;transform:scale(${one})`;
  const high = tools.offsetHeight * one;
  const at = (edge) => ({ left: scrollX, top: edge === 'top' ? scrollY : scrollY + clientHeight - high, width: clientWidth, height: high });
  const isOver = (edge) => at(edge).top < area.top + area.height + gap && at(edge).top + high > area.top - gap;
  // Below, unless somebody has just pressed there, or it would lie on what they have chosen with that.
  const edges = ['bottom', 'top'].filter((edge) => !isOnPress(at(edge)));
  const first = (pressed && edges.find((one) => !isOver(one))) || edges[0] || 'bottom';
  const edge = isNew ? first : toolsAt.edge;
  toolsAt = { id, name: 'strip', edge };
  tools.classList.toggle('is-above', edge === 'top');
  const { style } = document.documentElement;
  [style.scrollPaddingTop, style.scrollPaddingBottom] = edge === 'top' ? [`${high}px`, ''] : ['', `${high}px`];
  // What is chosen is never under it. Where somebody has pressed, the page stays as they see it.
  const hidden = area.top + area.height + gap - at('bottom').top;
  if (isNew && !pressed && hidden > 0 && area.height < clientHeight - high - 2 * gap && !down) scrollBy({ top: hidden, behavior: 'instant' });
  return at(edge);
}

/** Where one of the two that add something goes: on the edge between two elements, where nothing is written. */
function placeAdder(spot, element, area, across, isFirst, one, taken) {
  const size = spot.offsetWidth * one;
  const edge = across ? area.left + (isFirst ? 0 : area.width) : area.top + (isFirst ? 0 : area.height);
  const [from, long] = across ? [area.top, area.height] : [area.left, area.width];
  const beside = size / 2 + 2 * one;
  // Something small has them outside, because its middle is where people press to write.
  const out = (across ? area.width : area.height) < 3 * size ? (isFirst ? -size / 2 : size / 2) : 0;
  const along = [from + long / 2, from - beside, from + long + beside, from + long / 4, from + (3 * long) / 4, from + size, from + long - size];
  for (const [shift, beside] of [[out, element], [0, element], [out, null], [0, null]]) {
    for (const place of along) {
      const [x, y] = across ? [edge + shift, place] : [place, edge + shift];
      const box = { left: x - size / 2, top: y - size / 2, width: size, height: size };
      const isTaken = taken.some((other) => meets({ ...box, right: box.left + size, bottom: box.top + size }, { ...other, right: other.left + other.width, bottom: other.top + other.height }));
      if (isTaken || !isFree(box, beside)) continue;
      spot.style.left = `${x}px`;
      spot.style.top = `${y}px`;
      return [box];
    }
  }
  spot.hidden = true;
  return [];
}

/** How high the tools are when they're at the edge of the window, as the builder has heard it. */
let stripHeight = 0;

/** Put all of it where it belongs now. */
function draw() {
  cover();
  drawChosen();
  // What the builder shows at that edge itself is above them.
  const height = !tools.hidden && toolsAt.edge === 'bottom' ? tools.offsetHeight : 0;
  if (height !== stripHeight) tell('strip', { height });
  stripHeight = height;
}

function drawChosen() {
  const element = find(state.chosen);
  if (hovered && !hovered.isConnected) hovered = null;
  if (hovered && hovered !== element && !drag && hovered.getClientRects().length) put(near, around(areaOf(hovered)));
  else near.hidden = true;
  const isHere = Boolean(element) && !drag;
  isToolFocused ||= isWithKeys && Boolean(drawn.activeElement) && !writing;
  chosen.hidden = tools.hidden = !isHere;
  // What is chosen next begins anew, also when it's the same.
  if (!element) toolsAt = { id: null, name: null };
  if (!isHere) {
    before.hidden = after.hidden = true;
    toolsFor = held = null;
    return;
  }
  const area = areaOf(element);
  // Something that isn't seen on this screen has no place on it. The tree and the panel have it.
  if (!area.width && !area.height) {
    chosen.hidden = tools.hidden = before.hidden = after.hidden = true;
    toolsFor = null;
    return;
  }
  put(chosen, around(area));
  if (held && toolsFor === toolsOf(element)) return;
  if (toolsFor !== toolsOf(element)) fillTools(element);
  const one = 1 / state.scale;
  setOver('--one', one);
  const small = isSmall();
  // Before they get their place, which is for how wide they are.
  for (const more of tools.querySelectorAll('[data-more]')) more.hidden = !small;
  const box = placeTools(element, area, one);
  // What was in the tools before, such as with the keyboard, is there again, unless somebody works somewhere else by now.
  if (isToolFocused && !writing && document.activeElement !== over) tools.querySelector('.name')?.focus({ preventScroll: true });
  isToolFocused = false;
  before.hidden = after.hidden = Boolean(writing) || small;
  if (writing || small) return;
  const across = isAcross(holderOf(element));
  const [first, last] = across && isTurned() ? [after, before] : [before, after];
  const taken = [box, ...placeAdder(first, element, area, across, true, one, [box])];
  placeAdder(last, element, area, across, false, one, taken);
  for (const spot of [before, after]) {
    spot.setAttribute('aria-label', say(spot.dataset.where === 'before' ? 'add-before' : 'add-after'));
    spot.title = spot.getAttribute('aria-label');
  }
}

let isDrawing = 0;
/** Once before the browser shows the next picture, however much has happened. */
function drawAgain() {
  isDrawing ||= requestAnimationFrame(() => {
    isDrawing = 0;
    draw();
  });
}

function askToAdd(button, where, isByKeys) {
  const { left, top, width, height } = button.getBoundingClientRect();
  tell('add', { at: { [where]: state.chosen }, x: left + width / 2, y: top + height, isByKeys });
}
for (const spot of [before, after]) spot.addEventListener('click', ({ detail }) => askToAdd(spot, spot.dataset.where, detail === 0));
