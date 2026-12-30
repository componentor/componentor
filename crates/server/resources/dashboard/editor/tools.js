// The tools above a text: how the text at the cursor looks, making it look another way, and its links. The main text of an entry has
// them, and so has every field for a text with formatting.
import { Leads } from '../leads.js';
import {
  canIndent, chosen, indent, insertText, isCaret, linkAround, move, outdent, selectedRuns, setLink, setStyle, toggleList, toggleQuote,
} from './actions.js';
import { lookAt, toAddress } from './text.js';

const isMac = /Mac|iP(hone|ad|od)/.test(navigator.platform);

export class Tools {
  /** `bar` has the buttons, `links` asks for a link, and `more` has what only this text can do. `say` gives a text, and `tell` says one
   * to those who don't see what happened. */
  constructor({ bar, surface, links, say, tell, more = {} }) {
    Object.assign(this, { bar, surface, links, say, tell, more });
    for (const button of bar.querySelectorAll('[data-tool]')) {
      // The text keeps the cursor when a tool is pressed.
      button.addEventListener('pointerdown', (event) => event.preventDefault());
      button.addEventListener('mousedown', (event) => event.preventDefault());
      button.addEventListener('click', () => this.do(button.dataset.tool));
    }
    this.styles = bar.querySelector('[data-style]');
    this.styles.addEventListener('change', () => {
      surface.act(setStyle, Number(this.styles.value));
      surface.root.focus();
    });
    surface.pressed = (event) => this.pressed(event);
  }

  do(name) {
    const { surface } = this;
    const actions = {
      bold: () => surface.mark('bold'),
      italic: () => surface.mark('italic'),
      link: () => this.links.open(surface),
      list: () => surface.act(toggleList, false),
      numbers: () => surface.act(toggleList, true),
      quote: () => surface.act(toggleQuote),
      in: () => surface.act(indent),
      out: () => surface.act(outdent),
      up: () => this.move(false),
      down: () => this.move(true),
      undo: () => surface.undo() && this.tell('undone-step'),
      redo: () => surface.redo() && this.tell('redone-step'),
      ...this.more,
    };
    actions[name]();
  }

  move(down) {
    const { surface } = this;
    const before = surface.page;
    surface.act(move, down);
    if (before === surface.page) return;
    this.tell(down ? 'moved-down' : 'moved-up');
    surface.scroll();
  }

  pressed(event) {
    const { key, altKey, shiftKey } = event;
    if (event.isComposing) return;
    const isMod = isMac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
    let name = null;
    if (isMod && !altKey) {
      const letter = key.toLowerCase();
      name = { b: 'bold', i: 'italic', k: 'link', z: shiftKey ? 'redo' : 'undo', y: isMac ? null : 'redo', ']': 'in', '[': 'out' }[letter];
    } else if (altKey && shiftKey) {
      name = { ArrowUp: 'up', ArrowDown: 'down' }[key];
    }
    if (!name) return;
    event.preventDefault();
    // It's about this text, and not about the row or the page that it's in.
    event.stopPropagation();
    this.do(name);
  }

  /** Say how the text at the cursor looks. */
  show() {
    const { surface } = this;
    const { page: written, selection } = surface;
    if (!selection) return;
    const lines = chosen(written, selection);
    const [first] = lines;
    if (!first) return;
    const look = isCaret(selection) ? surface.look ?? lookAt(first, selection.focus.offset) : null;
    const runs = look ? [look] : selectedRuns(written, selection);
    const list = first.lists.at(-1);
    const isOn = {
      bold: runs.length > 0 && runs.every((run) => run.bold),
      italic: runs.length > 0 && runs.every((run) => run.italic),
      link: runs.some((run) => run.href),
      list: Boolean(list) && !written.ordered[list],
      numbers: Boolean(list) && written.ordered[list],
      quote: Boolean(first.quote),
    };
    for (const [name, on] of Object.entries(isOn)) this.tool(name).setAttribute('aria-pressed', String(on));
    this.tool('in').hidden = this.tool('out').hidden = !list;
    this.tool('in').disabled = !canIndent(written, selection);
    // There is nothing to write in a picture.
    const isPicture = Boolean(surface.chosenPicture());
    this.styles.disabled = isPicture;
    for (const name of Object.keys(isOn)) this.tool(name).disabled = isPicture;
    this.tool('undo').disabled = !surface.past.length;
    this.tool('redo').disabled = !surface.future.length;
    const level = first.type === 'heading' ? first.level : 0;
    if (![...this.styles.options].some(({ value }) => value === String(level))) this.styles.append(new Option(this.say('style-level', { level }), level));
    this.styles.value = level;
  }

  tool(name) {
    return this.bar.querySelector(`[data-tool="${name}"]`);
  }
}

/** The window that asks where a link goes. All texts of a page can share it. */
export class Links {
  constructor(dialog, say) {
    this.dialog = dialog;
    this.form = dialog.querySelector('form');
    const { form } = this;
    const { address, words } = form.elements;
    this.leads = new Leads(address, say('leads-list'));
    address.after(...this.leads.under);
    form.addEventListener('submit', (event) => {
      event.preventDefault();
      const href = toAddress(address.value);
      address.setAttribute('aria-invalid', String(!href));
      form.querySelector('.error').hidden = Boolean(href);
      if (!href) {
        address.focus();
        return;
      }
      this.link(href, words.value.trim() || address.value.trim());
    });
    form.querySelector('[data-close]').addEventListener('click', () => dialog.close());
    form.querySelector('[data-unlink]').addEventListener('click', () => this.link(null));
    dialog.addEventListener('close', () => this.surface.root.focus());
  }

  open(surface) {
    this.surface = surface;
    surface.sync();
    const around = linkAround(surface.page, surface.selection);
    this.linked = isCaret(surface.selection) && around ? around.selection : surface.selection;
    const { form } = this;
    const { address, words } = form.elements;
    address.value = around?.href ?? selectedRuns(surface.page, this.linked).find(({ href }) => href)?.href ?? '';
    address.removeAttribute('aria-invalid');
    words.value = '';
    form.querySelector('.error').hidden = true;
    form.querySelector('[data-words]').hidden = !isCaret(this.linked);
    form.querySelector('[data-unlink]').hidden = !address.value;
    this.dialog.showModal();
    address.select();
    this.leads.show(address.value);
    this.leads.look('');
  }

  link(href, words) {
    const { surface, linked } = this;
    surface.selection = linked;
    surface.act(isCaret(linked) && href ? (written, selection) => insertText(written, selection, [{ text: words, href }]) : (written, selection) => setLink(written, selection, href));
    this.dialog.close();
  }
}
