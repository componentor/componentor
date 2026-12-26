// One picture. What describes it is saved while it's written, and a new file is sent with its progress in the dialog.
import { labelOf, Meanwhile } from '../meanwhile.js';
import { isGone, refresh } from '../refresh.js';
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
/** A text, as the server knows it. */
const text = (name) => ({
  name,
  element: field(name),
  label: labelOf(field(name)),
  read: () => field(name).value,
  write: (value) => {
    field(name).value = value;
  },
  sent: () => field(name).defaultValue,
  was: () => field(name).dataset.was,
  say: (value) => value,
});
/** What a picture shows. `null` is that it's only decoration: that is instead of a description, so the two are one thing to
 * choose about. What was written stays in its field, for whoever changes their mind. */
const description = {
  ...text('description'),
  read: () => (field('decorative').checked ? null : field('description').value),
  write: (value) => {
    field('decorative').checked = value === null;
    field('description').value = value ?? '';
  },
  sent: () => (field('decorative').defaultChecked ? null : field('description').defaultValue),
  was: () => (field('decorative').dataset.was === 'yes' ? null : field('description').dataset.was),
  say: (value) => value ?? labelOf(field('decorative')),
};
/** What to send for a value. */
const edited = ([name, value]) => (name === 'description' ? { description: value ?? '', decorative: value === null } : { [name]: value });

/** Saves what is written, one time after the other. */
class Saver {
  constructor() {
    // From here on only this script changes what stands in the fields. Otherwise the ones that nobody has touched would follow
    // the page by themselves, and nobody would know what stood there.
    for (const name of ['description', 'caption', 'name']) field(name).value = field(name).value;
    field('decorative').checked = field('decorative').checked;
    /** The version whose values the person has seen. */
    this.version = Number(form.dataset.version);
    /** What was saved last. A page from before that says nothing new. */
    this.last = this.version;
    this.meanwhile = new Meanwhile(form, [description, text('caption'), text('name')], {
      put: (notice) => form.before(notice),
      chosen: () => this.save(),
    });
    form.addEventListener('input', ({ target }) => {
      // A picture with a description is more than decoration.
      if (target === field('description') && target.value.trim()) field('decorative').checked = false;
      clearTimeout(this.pause);
      this.meanwhile.typed();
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
      if (!this.changed().length && !this.meanwhile.asked.length) return;
      this.save();
      event.preventDefault();
    });
    // What was written before this script was here.
    if (this.isFromBefore || this.changed().length) this.save();
  }

  /** Whether the page came back because something in its form wasn't saved, and hasn't been brought up to date since. */
  get isFromBefore() {
    return form.dataset.notSaved !== undefined;
  }

  /** What can be saved. A picture always has a name. */
  changed() {
    return this.meanwhile.mine.filter(([name, value]) => name !== 'name' || value.trim());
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
      if (this.isFromBefore) {
        // First comes what the server has now, because there can be something to choose.
        await show();
        this.wanted = !this.isFromBefore;
        if (!this.wanted) this.say('failed');
        continue;
      }
      const values = this.changed();
      if (this.isGone || !values.length) {
        // Also a name that is empty isn't saved.
        this.say(this.isGone || this.meanwhile.isTyped ? 'failed' : 'saved');
        continue;
      }
      this.say('saving');
      this.isSending = true;
      const edit = Object.assign({}, ...values.map(edited));
      const { ok, status, json } = await api('POST', `/media/${id}/change`, { version: this.version, ...edit });
      this.isSending = false;
      if (ok) {
        this.meanwhile.saved(values);
        this.last = json.version;
        // Nobody else has changed anything in between.
        if (json.version === this.version + 1) this.version = json.version;
        await show();
        this.wanted = true;
        continue;
      }
      if (!status) this.meanwhile.unanswered(values);
      const before = this.version;
      await show();
      // Someone else changed the same thing, or nobody knew whether it was saved. Now it's known.
      this.wanted = (status === 409 || !status) && this.version !== before;
      if (this.wanted) continue;
      this.say('failed');
      if (json?.error?.message && status === 422 && !this.isGone) toast(json.error.message);
    }
  }

  /** The page has what the server knows now. While something is on its way, it isn't known yet whose that is. */
  arrived() {
    if (this.isSending) return;
    const { asked } = this.meanwhile;
    const wasGone = this.isGone;
    this.isGone = isGone || field('name').readOnly;
    if (this.isGone) {
      // The page says by itself that a picture is in the trash.
      if (isGone || this.meanwhile.isTyped) this.meanwhile.gone();
      this.say('failed');
      return;
    }
    const version = Number(form.dataset.version);
    if (version < this.last || this.isFromBefore) return;
    this.version = version;
    if (wasGone) this.meanwhile.back();
    this.meanwhile.arrived(form);
    if (this.meanwhile.asked.length) this.say('failed');
    // There's nothing to choose about any more, or the picture is back.
    else if (asked.length || wasGone || !this.changed().length) this.save();
  }
}

// The page of a form that wasn't saved has the address of the form. From here on it's the one of the picture.
if (form.dataset.notSaved) history.replaceState(null, '', form.dataset.notSaved);
const saver = field('description').readOnly && !form.dataset.notSaved ? null : new Saver();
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
addEventListener('online', () => saver?.changed().length && saver.save());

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
