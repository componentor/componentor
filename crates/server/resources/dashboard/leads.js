// A field for where a link goes. Whoever writes words in it finds the pages and the other entries of the site, and what they
// choose puts its address there. Any address can still be written. Under the field stands what an address of the site leads to.
//
// It's the same in the panel of the website builder, and in the windows that ask for a link in a text.
import { pressing } from './pressing.js';

let count = 0;

const make = (name, more = {}, ...inside) => {
  const element = Object.assign(document.createElement(name), more);
  element.append(...inside);
  return element;
};
const looksLikeAddress = (words) => /[/.:#@]/.test(words);
/** What the site says. `null` when it doesn't answer, or when something newer was asked for meanwhile. */
export const ask = (query, signal) => fetch(`/dashboard/leads?${new URLSearchParams(query)}`, { signal, headers: { 'x-by-itself': '1' } })
  .then((answer) => (answer.ok ? answer.json() : null))
  .then((json) => (signal.aborted ? null : json))
  .catch(() => null);

/** Let somebody find where `input` leads, or with `kinds` what of these kinds there is, whether it has an address or not. What
 * stands under it belongs after it on the page. Choosing something is `input` and `change` of the field, as when it's
 * written. */
export class Leads {
  constructor(input, label, kinds = {}) {
    Object.assign(this, { input, kinds });
    this.list = make('div', { className: 'leads-list', id: `leads-${count += 1}`, role: 'listbox', hidden: true });
    this.list.setAttribute('aria-label', label);
    this.says = make('p', { className: 'help', hidden: true });
    this.says.setAttribute('role', 'status');
    this.now = make('p', { className: 'leads-now', hidden: true });
    this.under = [this.list, this.says, this.now];
    /** Whether the field is for a link now. */
    this.isOn = true;
    this.shown = '';
    for (const [name, value] of Object.entries({ role: 'combobox', autocomplete: 'off', 'aria-autocomplete': 'list', 'aria-expanded': 'false', 'aria-controls': this.list.id })) input.setAttribute(name, value);
    /** Whether what is in the field are words to find something with, until whoever writes them is done. */
    this.isFinding = false;
    input.addEventListener('input', () => {
      if (this.isChoosing) return;
      this.isFinding = Boolean(input.value.trim()) && !looksLikeAddress(input.value);
      this.look(input.value);
    });
    input.addEventListener('change', () => { this.isFinding = false; });
    input.addEventListener('click', () => this.list.hidden && this.look(''));
    // The list moves everything below the field. Whoever leaves the field by pressing a button there presses that button, so a list
    // that is there goes after that, and one that is on its way doesn't come.
    input.addEventListener('blur', () => {
      this.asked?.abort();
      pressing.whenFree(() => this.close());
    });
    input.addEventListener('keydown', (event) => this.pressed(event));
    // The cursor stays in the field.
    this.list.addEventListener('mousedown', (event) => event.preventDefault());
    this.list.addEventListener('click', ({ target }) => target.closest('[role="option"]') && this.choose(target.closest('[role="option"]')));
  }

  /** The language of what is written, which is that of its title. */
  get language() {
    return document.querySelector('[data-title][lang]')?.lang ?? '';
  }

  /** Show what these words find. Without any it's what the site has. */
  async look(find) {
    if (!this.isOn) return;
    this.isOffered = false;
    this.asked?.abort();
    const { signal } = this.asked = new AbortController();
    // What the words before found isn't for Enter any more.
    this.point(-1);
    this.isAsking = true;
    this.isWanted = false;
    this.now.hidden = true;
    const answer = await ask({ find, language: this.language, ...this.kinds }, signal);
    if (signal.aborted) return;
    this.isAsking = false;
    const { found = [], says = '' } = answer ?? {};
    // An address that is written needs nothing found.
    const isAddress = looksLikeAddress(find);
    this.list.replaceChildren(...found.map((one, index) => this.optionOf(one, index)));
    this.list.hidden = !found.length;
    this.says.textContent = says;
    this.says.hidden = !says || isAddress;
    this.input.setAttribute('aria-expanded', String(Boolean(found.length)));
    // Enter takes the first that words find. With an address it's the address.
    this.point(find.trim() && !isAddress ? 0 : -1);
    if (this.isWanted && this.options[this.at]) this.choose(this.options[this.at]);
  }

  /** Show what the site has in a window that has just opened. Nobody has asked for that list, so Escape closes the window, whether the
   * list has come by then or not. */
  offer() {
    this.look('');
    this.isOffered = true;
  }

  optionOf({ name, kind, address = '', id = '', state }, index) {
    const more = [kind === name ? '' : kind, address].filter(Boolean).join(' · ');
    const one = make('div', { id: `${this.list.id}-${index}` }, make('b', {}, name), make('small', {}, more));
    if (state) one.append(make('span', { className: `status status-${state[0]}` }, state[1]));
    one.setAttribute('role', 'option');
    Object.assign(one.dataset, { address, id });
    return one;
  }

  get options() {
    return [...this.list.children];
  }

  point(index) {
    this.at = index;
    this.options.forEach((one, number) => one.setAttribute('aria-selected', String(number === index)));
    const one = this.options[index];
    if (one) this.input.setAttribute('aria-activedescendant', one.id);
    else this.input.removeAttribute('aria-activedescendant');
    one?.scrollIntoView({ block: 'nearest' });
  }

  pressed(event) {
    const { key } = event;
    const by = { ArrowDown: 1, ArrowUp: -1 }[key];
    const wasAt = this.at >= 0;
    if (key === 'Enter' && this.isAsking && this.input.value.trim() && !looksLikeAddress(this.input.value)) {
      // Faster than the site: it takes the first when that is known.
      this.isWanted = true;
    } else if (this.list.hidden) {
      if (key !== 'ArrowDown') return;
      this.look('');
    } else if (by) {
      const { length } = this.options;
      this.point(this.at < 0 ? (by > 0 ? 0 : length - 1) : (this.at + by + length) % length);
    } else if (key === 'Enter' && this.options[this.at]) this.choose(this.options[this.at]);
    else if (key === 'Escape') {
      this.close();
      if (this.isOffered && !wasAt) return;
    } else return;
    event.preventDefault();
    event.stopPropagation();
  }

  choose({ dataset: { address } }) {
    this.close();
    this.input.value = address;
    this.isFinding = false;
    this.isChoosing = true;
    for (const name of ['input', 'change']) this.input.dispatchEvent(new Event(name, { bubbles: true }));
    this.isChoosing = false;
    this.show(address);
  }

  close() {
    this.asked?.abort();
    this.isAsking = false;
    this.list.hidden = true;
    this.says.hidden = true;
    this.input.setAttribute('aria-expanded', 'false');
    this.point(-1);
    this.tell();
  }

  /** Say what the address leads to, when it's the one in the field and nothing is being looked for. */
  tell() {
    this.now.hidden = !this.now.textContent || !this.list.hidden || this.isAsking || this.input.value !== this.shown;
  }

  /** The field has this address now: say what it leads to. */
  async show(address) {
    if (address === this.shown) return this.tell();
    this.shown = address;
    this.told?.abort();
    const { signal } = this.told = new AbortController();
    const at = address.startsWith('/') ? (await ask({ at: address }, signal))?.at : null;
    if (signal.aborted) return;
    this.now.replaceChildren(...(at ? [make('b', {}, at.name), at.kind === at.name ? '' : ` ${at.kind}`] : []));
    this.tell();
  }
}
