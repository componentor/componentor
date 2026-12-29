// A text can become another kind of text: a heading, a point in a list, a quote. And a point in a list can go in and out. On the
// page these are elements of their own, so each is a few edits, done as one step.
import { newId } from '../editor/page.js';

const [TEXT, HEADING, LIST, POINT, QUOTE] = ['core/paragraph', 'core/heading', 'core/list', 'core/list-item', 'core/quote'];

export class Kinds {
  constructor(book) {
    this.book = book;
  }

  /** What it is: `text`, `heading`, `list`, `numbers`, `quote`, or null for what is no text of this sort. */
  of(id) {
    const { book } = this;
    const { type } = book.find(id) ?? {};
    const owner = book.find(book.ownerOf(id));
    if (type === HEADING) return 'heading';
    if (type === TEXT) return owner?.type === QUOTE ? 'quote' : 'text';
    if (type === POINT) return owner?.props?.ordered ? 'numbers' : 'list';
    return null;
  }

  /** What it can be. A point that is in another point has to come out first. */
  for(id) {
    const now = this.of(id);
    if (!now) return [];
    return this.pointAbove(id) ? ['list', 'numbers'] : ['text', 'heading', 'list', 'numbers', 'quote'];
  }

  /** The point that this one's list is in. */
  pointAbove(id) {
    const { book } = this;
    const above = book.find(book.ownerOf(id))?.type === LIST ? book.find(book.ownerOf(book.ownerOf(id))) : null;
    return above?.type === POINT ? above : null;
  }

  /** The edits that make it another kind, and the id that it has then. */
  become(id, kind) {
    const { book } = this;
    if (this.of(id) === kind || !this.for(id).includes(kind)) return null;
    const element = book.find(id);
    if (element.type === POINT && ['list', 'numbers'].includes(kind)) return { edits: [{ do: 'set', block: book.ownerOf(id), settings: { ordered: kind === 'numbers' } }], id };
    // Out of what it's in: the parts of a list or a quote before and after it stay what they are.
    const { edits, at } = [POINT, TEXT].includes(element.type) && this.of(id) !== 'text' ? this.cutOut(id) : { edits: [], at: { after: id } };
    const { text = '', marks = [] } = element.props ?? {};
    const props = { text, ...(marks.length && { marks }) };
    const { named, ...style } = element.style ?? {};
    const one = (type, more) => ({ id: newId(), type, props: { ...props, ...more }, ...(Object.keys(style).length && { style }) });
    const add = (block, where = at) => {
      edits.push({ do: 'insert', block, at: where });
      return block.id;
    };
    // What is in a point comes after it, or goes along when it's still a point.
    const within = book.inside(id).map((inner) => inner.id);
    let now;
    if (kind === 'text') now = add(one(TEXT));
    else if (kind === 'heading') now = add(one(HEADING, { level: 2 }));
    else if (kind === 'quote') now = add(one(TEXT), { end_of: add({ id: newId(), type: QUOTE }) });
    else now = this.asPoint(id, one(POINT), kind === 'numbers', add);
    if (within.length) {
      const last = kind === 'quote' ? edits.at(-2).block.id : now;
      for (const inner of [...within].reverse()) edits.push({ do: 'move', block: inner, at: { after: last } });
    }
    edits.push({ do: 'remove', block: id });
    this.leaveNothingEmpty(id, edits);
    return { edits, id: now };
  }

  /** A point after a list of the same sort is a part of that list. */
  asPoint(id, point, isOrdered, add) {
    const { book } = this;
    const [before] = this.of(id) === 'quote' ? [null] : book.beside(id);
    const list = book.find(before);
    if (list?.type === LIST && Boolean(list.props?.ordered) === isOrdered) return add(point, { end_of: before });
    return add(point, { end_of: add({ id: newId(), type: LIST, props: { ordered: isOrdered } }) });
  }

  /** Where something goes that comes out of a list or a quote, and the edits that make room for it there. */
  cutOut(id) {
    const { book } = this;
    const owner = book.find(book.ownerOf(id));
    const all = book.inside(owner.id).map((one) => one.id);
    const after = all.slice(all.indexOf(id) + 1);
    const edits = [];
    if (after.length) {
      const rest = { id: newId(), type: owner.type, props: { ...owner.props }, ...(owner.style && { style: owner.style }) };
      edits.push({ do: 'insert', block: rest, at: { after: owner.id } }, ...after.map((block) => ({ do: 'move', block, at: { end_of: rest.id } })));
    }
    return { edits, at: { after: owner.id } };
  }

  /** A list or a quote goes with the last thing that was in it. */
  leaveNothingEmpty(id, edits) {
    const { book } = this;
    const owner = book.find(book.ownerOf(id));
    if (![LIST, QUOTE].includes(owner?.type)) return;
    const [first] = book.inside(owner.id);
    if (first.id === id) edits.push({ do: 'remove', block: owner.id });
  }

  /** The edits that move a point into the one before it. */
  pointIn(id) {
    const { book } = this;
    const [before] = book.beside(id);
    if (book.find(id)?.type !== POINT || !before) return null;
    const list = book.inside(before).findLast(({ type }) => type === LIST);
    if (list) return [{ do: 'move', block: id, at: { end_of: list.id } }];
    const made = { id: newId(), type: LIST, props: { ordered: this.of(id) === 'numbers' } };
    return [{ do: 'insert', block: made, at: { end_of: before } }, { do: 'move', block: id, at: { end_of: made.id } }];
  }

  /** The edits that move a point out of the one that it's in. Those after it are in it then, as they look on the page. */
  pointOut(id) {
    const { book } = this;
    const above = book.find(id)?.type === POINT && this.pointAbove(id);
    if (!above) return null;
    const list = book.ownerOf(id);
    const all = book.inside(list).map((one) => one.id);
    const at = all.indexOf(id);
    const edits = [];
    const after = all.slice(at + 1);
    if (after.length) {
      const own = book.inside(id).findLast(({ type }) => type === LIST)?.id ?? newId();
      if (!book.find(own)) edits.push({ do: 'insert', block: { id: own, type: LIST, props: { ...book.find(list).props } }, at: { end_of: id } });
      edits.push(...after.map((block) => ({ do: 'move', block, at: { end_of: own } })));
    }
    edits.push({ do: 'move', block: id, at: { after: above.id } });
    if (!at) edits.push({ do: 'remove', block: list });
    return edits;
  }
}
