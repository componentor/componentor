
// ---- What somebody presses, and what the page around this one says.

function choose(id, { scroll = false, isTold = false } = {}) {
  if (state.chosen === id && isTold) return;
  if (isTold) pressed = null;
  if (writing && idOf(writing.element) !== id) stopWriting();
  state.chosen = id;
  if (!isTold) tell('chose', { id });
  if (scroll) find(id)?.scrollIntoView({ block: 'nearest', behavior: 'instant' });
  drawAgain();
}

// WebKit makes a press of a finger into a click only when an element listens for it, and the document isn't one.
document.documentElement.addEventListener('click', (event) => {
  // Nothing on the page leads anywhere here.
  if (event.composedPath().includes(over)) return;
  event.preventDefault();
  if (isPressed) return;
  const element = blockOf(event.target);
  if (writing?.element === element && element) return;
  const isChosen = element && idOf(element) === state.chosen;
  if (!isChosen) choose(idOf(element));
  else if (hostOf(element)) startWriting(element, { point: { x: event.clientX, y: event.clientY } });
  else if ('empty' in element.dataset) tell('add', { at: { end_of: idOf(element) }, x: event.clientX, y: event.clientY });
  else tell('chose', { id: idOf(element) });
});
// The other buttons of a mouse would open a link too.
document.addEventListener('auxclick', (event) => event.preventDefault());
document.addEventListener('dblclick', (event) => {
  const element = blockOf(event.target);
  if (!element || writing?.element === element) return;
  event.preventDefault();
  if (hostOf(element)) startWriting(element, { point: { x: event.clientX, y: event.clientY } });
  else tell('open', { id: idOf(element) });
});
document.addEventListener('submit', (event) => event.preventDefault());

document.addEventListener('keydown', (event) => {
  const { key, shiftKey, altKey } = event;
  if (drag && key === 'Escape') {
    event.preventDefault();
    cancelDrag();
    return;
  }
  if (drag?.isByKeys) {
    const by = { ArrowUp: -1, ArrowLeft: -1, ArrowDown: 1, ArrowRight: 1 }[key];
    if (by) stepDrag(by);
    else if (['Enter', ' '].includes(key)) endDrag(true);
    event.preventDefault();
    return;
  }
  if (writing && pressedInText(event)) return;
  // A button of ours that has the focus is pressed as any other.
  if (event.composedPath()[0] !== document.body && document.activeElement === over && ['Enter', ' ', 'Tab'].includes(key)) return;
  if (key === 'Tab') return;
  const mod = event.metaKey || event.ctrlKey;
  const isOurs = ['Escape', 'Enter', 'Delete', 'Backspace', 'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight'].includes(key)
    || (mod && ['z', 'y', 'd', 'c', 'x', 'v', 'k', 's', 'e', '/', ']', '['].includes(key.toLowerCase()));
  if (!isOurs) return;
  event.preventDefault();
  tell('key', { key, shiftKey, altKey, mod, isAgain: event.repeat });
});

// Files from somewhere else on the screen. The browser shows what is dragged itself, so only the place is drawn here.
const hasFiles = ({ dataTransfer }) => Boolean(dataTransfer?.types.includes('Files'));
const picturesIn = ({ files = [] }) => [...files].filter(({ type }) => type.startsWith('image/'));
document.addEventListener('dragover', (event) => {
  // Something else that is dragged, such as chosen words, isn't for the page either.
  event.preventDefault();
  if (!hasFiles(event)) {
    event.dataTransfer.dropEffect = 'none';
    return;
  }
  event.dataTransfer.dropEffect = 'copy';
  if (!drag) beginDrag('core/picture');
  if (!drag.element) dragOver(event.clientX, event.clientY);
});
document.addEventListener('dragleave', ({ relatedTarget }) => !relatedTarget && drag && !drag.element && cancelDrag());
document.addEventListener('drop', (event) => {
  event.preventDefault();
  if (!hasFiles(event) || !drag || drag.element) return;
  const at = drag.place ? toAt(drag.place) : null;
  cancelDrag();
  tell('files', { files: [...event.dataTransfer.files], at });
});

/** A line around what somebody has to look at, such as what AI tools changed. */
const marked = new CSSStyleSheet();
document.adoptedStyleSheets = [...document.adoptedStyleSheets, marked];

const HEARD = {
  marks({ ids }) {
    marked.replaceSync(ids.length ? `:is(${ids.map((id) => `[data-block="${CSS.escape(id)}"]`).join()}) { outline: 2px dashed #7a4fd0; outline-offset: 3px; }` : '');
  },
  names({ kinds, texts, language }) {
    Object.assign(state, { kinds, texts });
    over.lang = language;
    toolsFor = null;
  },
  show,
  choose: ({ id, scroll }) => choose(id, { scroll, isTold: true }),
  write: ({ id, at }) => {
    const element = find(id);
    if (!element) return;
    element.scrollIntoView({ block: 'nearest', behavior: 'instant' });
    startWriting(element, { at });
  },
  play: ({ id }) => {
    const element = find(id);
    if (!element) return;
    element.scrollIntoView({ block: 'nearest', behavior: 'instant' });
    play(element);
  },
  /** Something that was opened is closed again, and nothing was done there. */
  back() {
    if (writing) {
      const [from, to] = (writing.linking && writing.before) ?? chosenPart() ?? [Infinity, Infinity];
      writing.linking = null;
      writing.host.focus();
      choosePart(from, to);
    } else {
      isToolFocused = true;
      drawAgain();
    }
  },
  stop: stopWriting,
  link({ href }) {
    if (!writing?.linking) return;
    const [from, to] = writing.linking;
    writing.linking = null;
    writing.host.focus();
    choosePart(from, to);
    if (href !== null) format('link', href);
  },
  new({ type, since, within }) {
    beginDrag(type, null, within);
    carry(since);
  },
  lift({ id, since }) {
    const element = find(id);
    if (!element || drag) return;
    lift(element, 0, 0);
    stepDrag(0);
    carry(since);
  },
  over: carriedOver,
  step: ({ by }) => drag && stepDrag(by),
  drop: () => endDrag(true),
  cancel: cancelDrag,
  scale({ scale }) {
    state.scale = scale;
    document.documentElement.style.setProperty('--of-screen', scale);
    drawAgain();
  },
  near: ({ id }) => {
    hovered = find(id);
    drawAgain();
  },
  /** The colors, letters and lengths of the site, also when somebody only tries them out. */
  design: ({ css, faces, own }) => {
    design.replaceSync(`@layer base { ${css} }`);
    // Only when they're others: a browser gets every font again that it's told about.
    if (faces !== state.faces) fonts.replaceSync(faces);
    if (own !== state.own) siteCss.replaceSync(own);
    Object.assign(state, { faces, own });
    drawAgain();
  },
  /** Whether the header stays where it is while somebody reads on. */
  stays: ({ stays }) => {
    sitePart?.classList.toggle('stays', stays);
    drawAgain();
  },
  direction: ({ dir }) => {
    document.documentElement.dir = dir;
    drawAgain();
  },
};

addEventListener('message', ({ source, data }) => {
  if (source === parent && Object.hasOwn(HEARD, data?.do)) HEARD[data.do](data);
});
addEventListener('scroll', drawAgain, { passive: true });
new ResizeObserver(drawAgain).observe(document.documentElement);
page.addEventListener('load', drawAgain, { capture: true });
document.fonts.addEventListener('loadingdone', drawAgain);
// Whatever something on the page tries, it finds nothing outside.
let reached = null;
try {
  reached = parent.document.title;
} catch { /* That is how it should be. */ }
tell('ready', { look: document.querySelector('style').textContent, reached, dir: document.documentElement.dir });
