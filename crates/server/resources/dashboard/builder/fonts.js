// The fonts of the site's own, where its letters are chosen. Unlike what else is in the design, one that is brought is on the site at
// once: nothing looks different before somebody chooses it.
import { asMe } from '../media/api.js';
import { arrange, make } from './controls.js';

const FILES = '.woff2,.woff,.ttf,.otf';

export class Fonts {
  /** `question` asks somebody something in a window. */
  constructor({ design, say, question }) {
    Object.assign(this, { design, say, question });
    this.list = make('ul', { className: 'build-fonts', role: 'list' });
    this.said = make('div', { className: 'build-fonts-said', role: 'status' });
    this.input = make('input', { type: 'file', multiple: true, accept: FILES, hidden: true, 'aria-label': say('fonts-add') });
    this.button = make('button', { type: 'button', className: 'button button-line button-small' }, say('fonts-add'));
    this.button.addEventListener('click', () => this.input.click());
    this.input.addEventListener('change', () => {
      const files = [...this.input.files];
      this.input.value = '';
      this.bring(files);
    });
    const mayAdd = design.may('add_font') ? [make('p', { className: 'help' }, say('fonts-right')), this.button, this.input, this.said] : [];
    this.place = make('div', { className: 'build-own-fonts', role: 'group', 'aria-label': say('fonts') }, make('span', { className: 'field-label', 'aria-hidden': 'true' }, say('fonts')), this.list, ...mayAdd);
    this.shown = null;
    /** The row of each font, by everything that it says. */
    this.rows = new Map();
    this.show();
  }

  show() {
    const { fonts } = this.design.now;
    const key = JSON.stringify(fonts);
    this.place.hidden = !fonts.length && !this.design.may('add_font');
    if (key === this.shown) return;
    this.shown = key;
    const at = this.list.contains(document.activeElement);
    this.rows = new Map(fonts.map((font) => [JSON.stringify(font), this.rows.get(JSON.stringify(font)) ?? this.one(font)]));
    arrange(this.list, [...this.rows.values()]);
    // The one that somebody was at can be gone.
    if (at) (this.list.querySelector('button') ?? this.button).focus();
  }

  one({ font, name, css, files }) {
    // The name is always readable. A font can have only signs in it, and then the same letters are no name.
    const letters = make('span', { className: 'build-font-letters', 'aria-hidden': 'true' }, 'Aa Bb 123');
    letters.style.fontFamily = css;
    const row = make('li', {}, make('span', {}, make('b', {}, name), letters, make('small', {}, this.weights(files))));
    row.dataset.font = font;
    if (this.design.may('delete_font')) {
      const label = this.say('font-delete', { name });
      const button = make('button', { type: 'button', className: 'button button-quiet button-icon', title: label, 'aria-label': label });
      button.append(document.querySelector('template[data-font-delete]').content.cloneNode(true));
      button.addEventListener('click', () => this.remove({ font, name }));
      row.append(button);
    }
    return row;
  }

  /** How bold it can be, and whether it leans: `300–700, 400 italic`. */
  weights(files) {
    const all = files.map(({ weight: [from, to], italic }) => `${from === to ? from : `${from}–${to}`}${italic ? ` ${this.say('font-italic')}` : ''}`);
    return [...new Set(all)].join(', ');
  }

  /** Send files, one after the other. Each says by itself what became of it. */
  async bring(files) {
    if (!files.length) return;
    this.said.replaceChildren();
    this.button.disabled = true;
    const came = new Set();
    for (const file of files) {
      const line = make('p', { className: 'help' }, this.say('font-on-its-way', { name: file.name }));
      this.said.append(line);
      const { problem, font } = await this.send(file);
      if (problem) {
        line.className = 'error';
        line.textContent = `${file.name}: ${problem}`;
      } else {
        line.remove();
        came.add(this.design.now.fonts.find((one) => one.font === font)?.name ?? file.name);
      }
    }
    if (came.size) this.said.prepend(make('p', { className: 'help' }, this.say('fonts-came', { names: [...came].join(', ') })));
    this.button.disabled = false;
  }

  async send(file) {
    try {
      const answer = await fetch(`/api/v1/fonts?${new URLSearchParams({ file: file.name })}`, { method: 'POST', body: file, headers: { accept: 'application/json', 'content-type': 'application/octet-stream', ...asMe() } });
      const json = await answer.json();
      if (!answer.ok) return { problem: json.error?.message ?? this.say('font-failed') };
      this.design.arrived(json.design, true);
      return { font: json.font };
    } catch {
      return { problem: this.say('font-failed') };
    }
  }

  async remove({ font, name }) {
    const ask = (method, more = '') => fetch(`/api/v1/fonts/${font}${more}`, { method, headers: { accept: 'application/json', 'content-type': 'application/json', ...asMe() } }).then(async (answer) => (answer.ok ? answer.json() : null), () => null);
    const uses = await ask('GET', '/uses');
    const failed = () => this.said.replaceChildren(make('p', { className: 'error' }, this.say('font-failed')));
    if (!uses) return failed();
    const places = this.places(uses);
    const text = places.length ? this.say('font-is-used', { places: places.join(', ') }) : this.say('font-is-free');
    const isSure = await this.question({ title: this.say('font-delete', { name }), text, yes: this.say('font-delete-yes'), isDanger: true });
    if (!isSure) return null;
    const now = await ask('DELETE', places.length ? '?also_used=true' : '');
    if (!now) return failed();
    this.said.replaceChildren(make('p', { className: 'help' }, this.say('font-deleted', { name })));
    this.design.arrived(now, true);
    this.button.focus();
    return null;
  }

  /** Where one is used, as people call it. */
  places({ entries, design, others }) {
    const { styles } = this.design.now;
    const inDesign = design.map((part) => {
      if (part === 'css') return this.say('font-in-css');
      const [group, name] = part.split('.');
      return group === 'styles' ? this.say('font-in-style', { name: styles[name]?.name ?? name }) : `${this.say('design')}: ${this.say(`design-of-${name}`) || name}`;
    });
    return [...inDesign, ...entries.map(({ title }) => title || this.say('no-title')), ...(others ? [this.say('font-in-more', { count: others })] : [])];
  }
}
