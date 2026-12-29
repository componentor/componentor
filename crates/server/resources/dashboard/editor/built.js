// The parts of a page that are made of other elements than text, such as sections and columns.
//
// Here they are one thing each: they stay where they are and as they look. Their texts can be written, each in a field of
// its own, and what is bold or a link in them stays so. The rest is for the website builder.
import { carry } from './text.js';

/** The elements with a text that somebody writes, and what the field for it is called. */
const TEXTS = {
  'core/heading': 'heading', 'core/paragraph': 'text', 'core/list-item': 'item', 'core/button': 'button', 'core/link': 'link',
};
/** Those with bold, italic and links in them. The others have one line without. */
const RICH = new Set(['core/heading', 'core/paragraph', 'core/list-item']);

const inside = (element) => Object.values(element.slots ?? {}).flat();
const hasText = ({ type, version }) => type in TEXTS && version === 1;

/** The elements with texts in `element`, from the top. */
export const textsIn = (element) => [...(hasText(element) ? [element] : []), ...inside(element).flatMap(textsIn)];

/** Whether the element with this ID is in `element`, or is it. */
export const holds = (element, id) => element.id === id || inside(element).some((one) => holds(one, id));

/** What is written in it, by the ID of each element. */
export const wordsIn = (element) => Object.fromEntries(textsIn(element).map(({ id, props }) => [id, props.text ?? '']));

/** The words that are bold or a link stay so when the text around them is changed. */
function marksIn({ text = '', marks = [] }, next) {
  const [from, to] = [[...text], [...next]];
  // The page format counts whole characters, and `carry` counts as JavaScript does.
  const moved = (at) => [...next.slice(0, carry(text, next, from.slice(0, at).join('').length))].length;
  return marks.map((mark) => ({ ...mark, from: moved(mark.from), to: Math.min(moved(mark.to), to.length) })).filter((mark) => mark.from < mark.to);
}

/** The element with these words in it. What didn't change is the same object. */
export function withWords(element, words) {
  const slots = element.slots && Object.fromEntries(Object.entries(element.slots).map(([name, list]) => [name, list.map((one) => withWords(one, words))]));
  const isSame = !slots || Object.entries(slots).every(([name, list]) => list.every((one, index) => one === element.slots[name][index]));
  const text = words[element.id];
  const isWritten = hasText(element) && text !== undefined && text !== (element.props.text ?? '');
  if (isSame && !isWritten) return element;
  const props = isWritten ? { ...element.props, text } : element.props;
  if (isWritten && element.props.marks) props.marks = marksIn(element.props, text);
  return { ...element, props, ...(slots && { slots }) };
}

/** The edits that give `raw` the words in `now` where they aren't as in `was`. */
export function editsOf(raw, now, was) {
  return textsIn(withWords(raw, now)).filter(({ id }) => now[id] !== was[id]).map(({ id, type, props }) => ({
    do: 'replace_text', block: id, text: props.text ?? '', ...(RICH.has(type) && { marks: props.marks ?? [] }),
  }));
}

const shapes = new WeakMap();
/** Everything about it but the words, as text to compare. */
export function shapeOf(raw) {
  if (!shapes.has(raw)) {
    const without = (element) => {
      const { text, marks, ...props } = element.props ?? {};
      return { ...element, props: hasText(element) ? props : element.props, slots: inside(element).map(without) };
    };
    shapes.set(raw, JSON.stringify(without(raw)));
  }
  return shapes.get(raw);
}

/** Shows them, with a field for each text. `say` gives the words, and `write` gets what is written. */
export class Built {
  constructor({ say, write, leave, pressed }) {
    Object.assign(this, { say, write, leave, pressed });
  }

  make(id) {
    const box = document.createElement('div');
    box.className = 'unknown';
    box.contentEditable = 'false';
    box.dataset.raw = id;
    const said = document.createElement('p');
    box.append(said);
    box.addEventListener('input', ({ target }) => {
      // One line stays one line, also when several are pasted.
      const text = target.hasAttribute('data-one-line') ? target.value.replace(/\s*\n\s*/g, ' ') : target.value;
      this.write(id, { [target.name]: text }, target.name);
    });
    box.addEventListener('keydown', (event) => {
      if (event.isComposing) return;
      const fields = [...box.querySelectorAll('textarea')];
      if (event.key === 'Enter' && !event.shiftKey) {
        // The next text, and after the last one the page goes on below.
        event.preventDefault();
        const next = fields[fields.indexOf(event.target) + 1];
        if (next) next.focus();
        else this.leave(id);
      } else if ((event.metaKey || event.ctrlKey) && ['z', 'y'].includes(event.key.toLowerCase())) this.pressed(event);
    });
    return box;
  }

  show(box, { raw, settings }) {
    const texts = textsIn(raw);
    box.classList.toggle('is-built', texts.length > 0);
    box.firstChild.textContent = this.say(texts.length ? 'built-part' : 'cant-edit-this');
    const known = new Map([...box.querySelectorAll('textarea')].map((field) => [field.name, field]));
    const fields = texts.map(({ id, type }) => {
      let field = known.get(id);
      if (!field) {
        field = Object.assign(document.createElement('textarea'), { name: id, rows: 1 });
        if (type === 'core/heading') field.className = 'is-heading';
        field.toggleAttribute('data-one-line', !RICH.has(type));
        field.maxLength = RICH.has(type) ? 50_000 : 200;
      }
      field.ariaLabel = this.say(`built-${TEXTS[type]}`);
      if (field.value !== settings[id]) field.value = settings[id];
      return field;
    });
    const now = [...box.children].slice(1);
    if (now.length !== fields.length || now.some((field, index) => field !== fields[index])) box.replaceChildren(box.firstChild, ...fields);
  }
}
