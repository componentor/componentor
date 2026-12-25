// One picture. What describes it is saved while it's written, and a new file is sent with its progress in the dialog.
import { refresh } from '../refresh.js';
import { api } from './api.js';
import { $, drawn, madeText, toast, words } from './common.js';
import './moving.js';
import { sendTo } from './send.js';
import { Lost } from './uploads.js';

/** How long someone stops typing before it's saved, in milliseconds. */
const PAUSE = 700;
const { picturePage: id } = $('[data-picture-page]').dataset;
const form = $('[data-about-picture]');

const field = (name) => form.elements[name];
const NAMES = ['decorative', 'description', 'caption', 'name'];
const valueOf = (name) => (name === 'decorative' ? field(name).checked : field(name).value);
const sentOf = (name) => (name === 'decorative' ? field(name).defaultChecked : field(name).defaultValue);

/** Whether two values are the same to the server, which leaves out what is around a text. */
const isSame = (one, other) => (typeof one === 'string' ? one.trim() === other.trim() : one === other);

/** Saves what is written, one time after the other. What the server knows is `known`. */
class Saver {
  constructor() {
    this.known = Object.fromEntries(NAMES.map((name) => [name, sentOf(name)]));
    form.addEventListener('input', ({ target }) => {
      // A picture with a description is more than decoration.
      if (target === field('description') && target.value.trim()) field('decorative').checked = false;
      clearTimeout(this.pause);
      this.say('saving');
      this.pause = setTimeout(() => this.save(), PAUSE);
    });
    form.addEventListener('change', () => this.save());
    form.addEventListener('submit', (event) => {
      event.preventDefault();
      this.save();
    });
    // A page that is left takes what is written along.
    addEventListener('visibilitychange', () => document.hidden && this.save());
    addEventListener('beforeunload', (event) => {
      if (!this.changed()) return;
      this.save();
      event.preventDefault();
    });
    // What was written before this script was here.
    if (this.changed()) this.save();
  }

  /** What differs from what the server knows, or nothing. A picture always has a name. The description of one that is
   * only decoration stays in its field, for whoever changes their mind. */
  changed() {
    const isKept = (name) => (name === 'name' ? !valueOf(name).trim() : name === 'description' && field('decorative').checked);
    const names = NAMES.filter((name) => !isKept(name) && !isSame(valueOf(name), this.known[name]));
    return names.length ? Object.fromEntries(names.map((name) => [name, valueOf(name)])) : null;
  }

  say(state) {
    const place = $('[data-save]');
    // A picture that went to the trash meanwhile has nothing to save, and no place that says so.
    if (!place) return;
    place.dataset.save = state;
    const text = words({ saved: 'saved', saving: 'saving' }[state] ?? 'notSaved');
    if (place.textContent !== text) place.textContent = text;
  }

  save() {
    clearTimeout(this.pause);
    this.wanted = true;
    this.running ??= this.all().finally(() => {
      this.running = null;
    });
    return this.running;
  }

  async all() {
    while (this.wanted) {
      this.wanted = false;
      const edit = this.changed();
      if (!edit) {
        this.say('saved');
        continue;
      }
      this.say('saving');
      const { ok, status, json } = await api('POST', `/media/${id}/change`, { version: Number(form.dataset.version), ...edit });
      if (ok) {
        // The server drops the description of what is only decoration. Someone who has already changed their mind keeps it.
        Object.assign(this.known, edit, edit.decorative ? { description: '' } : {});
        form.dataset.version = json.version;
        await show();
        this.say(this.changed() ? 'saving' : 'saved');
        this.wanted = Boolean(this.changed());
      } else if (status === 409) {
        // Someone else changed the same thing. The page gets theirs, and then what is written here is saved over it.
        const before = form.dataset.version;
        await show();
        this.wanted = form.dataset.version !== before;
        if (this.wanted) toast(words('overtaken'));
        else this.say('failed');
      } else {
        this.say('failed');
        if (json?.error?.message && status === 422) toast(json.error.message);
      }
    }
  }

  /** What others wrote, where nothing is being written here. */
  arrived() {
    for (const name of NAMES) {
      const isMine = (name === 'description' && field('decorative').checked) || !isSame(valueOf(name), this.known[name]);
      this.known[name] = sentOf(name);
      if (isMine) continue;
      if (name === 'decorative') field(name).checked = sentOf(name);
      else if (!isSame(field(name).value, sentOf(name))) field(name).value = sentOf(name);
    }
  }
}

const saver = field('description').readOnly ? null : new Saver();
/** Bring the page up to date, without touching what is being written. */
async function show() {
  await refresh();
  saver?.arrived();
}
document.addEventListener('live', (event) => {
  if (event.detail.name === 'end') return;
  event.preventDefault();
  show();
});
addEventListener('online', () => saver?.changed() && saver.save());

/* Another file */
const dialog = $('#replace');
if (dialog) {
  const place = $('[data-new-version]', dialog);
  const input = $('input', place);
  const use = $('[data-use]', dialog);
  const says = $('[data-replace-says]', dialog);
  const [bar, line, error] = [$('.bar', says), $('[data-says]', says), $('.error', says)];
  let stop;

  const clean = () => {
    stop?.abort();
    stop = null;
    $('canvas', place)?.remove();
    input.value = '';
    [use.disabled, says.hidden] = [true, true];
  };
  const tell = (state, part) => {
    if (state === 'sending') bar.value = part * 100;
    else bar.removeAttribute('value');
    line.textContent = line.dataset[state] ?? '';
  };
  const wrong = (text) => {
    [says.hidden, bar.hidden, line.hidden, error.hidden] = [false, true, true, false];
    $('span', error).textContent = text;
    use.disabled = !input.files.length;
  };
  use.disabled = true;
  input.addEventListener('change', async () => {
    $('canvas', place)?.remove();
    says.hidden = true;
    const [file] = input.files;
    use.disabled = !file;
    const shot = file && await drawn(file);
    if (shot && input.files[0] === file) place.prepend(shot);
  });
  $('form', dialog).addEventListener('submit', async (event) => {
    event.preventDefault();
    const [file] = input.files;
    if (!file || stop) return;
    const mine = new AbortController();
    stop = mine;
    [use.disabled, says.hidden, bar.hidden, line.hidden, error.hidden] = [true, false, false, false, true];
    tell('sending', 0);
    let said;
    try {
      said = await sendTo(() => `/api/v1/media/${id}/replace`, place.dataset)(file, tell, mine.signal);
    } catch (problem) {
      if (!(problem instanceof Lost)) throw problem;
      said = { error: { message: error.dataset.broke } };
    }
    if (mine.signal.aborted) return;
    stop = null;
    if (said.error) {
      const { message, advice } = said.error;
      wrong([message ?? error.dataset.failed, advice].filter(Boolean).join('. '));
      return;
    }
    dialog.close();
    await show();
    toast([words('replaced'), said.made && madeText(said.made)].filter(Boolean).join('. '));
  });
  dialog.addEventListener('close', clean);
}
