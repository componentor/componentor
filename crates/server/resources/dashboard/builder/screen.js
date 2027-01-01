// The page where somebody builds a page. Everything they do becomes an edit in the book, and the book tells everybody who shows
// it: the frame, the panel, the tree, the code, and the saver.
import { Details } from '../editor/details.js';
import { Leaving } from '../editor/leaving.js';
import { notice } from '../editor/notices.js';
import { entryFrom, Saver } from '../editor/saver.js';
import { toAddress } from '../editor/text.js';
import { api, asMe } from '../media/api.js';
import { $, $$, reword, toast } from '../media/common.js';
import { Leads } from '../leads.js';
import { refresh } from '../refresh.js';
import { Add, sectionTile } from './add.js';
import { AiMarks } from './ai.js';
import { Book, modelFor } from './book.js';
import { Catalog } from './catalog.js';
import { Code } from './code.js';
import { make } from './controls.js';
import { core } from './core.js';
import { Css } from './css.js';
import { Design } from './design.js';
import { PictureField } from './details.js';
import { Dragging } from './dragging.js';
import { Find } from './find.js';
import { Frame } from './frame.js';
import { Headline } from './headline.js';
import { OwnIcons } from './icons.js';
import { Kinds } from './kinds.js';
import { lookOf } from './miniature.js';
import { moveMarks } from './marks.js';
import { Named } from './named.js';
import { Panel } from './panel.js';
import { blocksFrom, pasteEdits } from './paste.js';
import { Library } from './pictures.js';
import { Tokens } from './tokens.js';
import { CLOSED, EYE, PENCIL, Tree } from './tree.js';
import { readyIn, Values } from './values.js';
import { Waiting } from './waiting.js';
import { WhereField } from './where.js';

const isMac = /Mac|iP(hone|ad|od)/.test(navigator.platform);
const SECTION = 'core/section';
/** The sections that an empty page offers to begin with. */
const FIRST = ['welcome', 'reasons', 'steps', 'prices', 'questions', 'contact'];
/** The most characters of one element, as the core has it. */
const MOST = 50_000;
/** What a problem with saving is called, what to say about it, and what can be done. */
const PROBLEMS = {
  offline: ['offline-title', 'offline-text', 'try-again'], 'no-answer': ['not-saved', 'offline-kept', 'try-again'], 'signed-out': ['stopped-title', 'signed-out-here', 'sign-in-again', 'try-again'],
  'other-person': ['stopped-title', 'other-person-text', 'sign-in-again'],
  'may-not': ['stopped-title', 'may-not-text'], gone: ['stopped-title', 'gone-text'], 'in-trash': ['stopped-title', 'in-trash-text', 'try-again'],
  failed: ['not-saved', 'save-failed-text', 'try-again'], 'too-much': ['not-saved', 'too-much-text', 'try-again'], 'disk-full': ['disk-full-title', 'disk-full-kept', 'try-again'],
};
/** One of the drawings that every page of the dashboard has. */
const use = (name) => ({ use: name });
const isSmall = () => matchMedia('(max-width: 60rem)').matches;

class Builder extends HTMLElement {
  /** What an AI tool in the browser changes this page through, as soon as somebody can work in it: see `ai/open.js`. */
  isReady = new Promise((done) => { this.ready = done; });

  async connectedCallback() {
    const data = JSON.parse($('[type="application/json"]', this).textContent);
    Object.assign(this, { texts: data.texts, me: data.me, names: data.names, entryId: data.entry.id, askPluginsAt: data.askPlugins });
    this.headline = new Headline($('[data-title]', this), $('[data-title-here]', this));
    // The live connection begins with what has happened since this page was made, and that can be before the core and the frame
    // are here. It's heard in turn as soon as there's a saver.
    this.early = [];
    document.addEventListener('live', (event) => {
      event.preventDefault();
      if (this.early) this.early.push(event.detail);
      else this.heard(event.detail);
    });
    this.say = (name, gaps = {}) => Object.entries(gaps).reduce((text, [gap, value]) => text.replaceAll(`{${gap}}`, () => value), this.texts[name] ?? '');
    const ask = await core(data.core);
    const hints = Object.fromEntries(['heading', 'paragraph', 'list-item', 'button', 'link'].map((name) => [name, this.say(`hint-${name}`)]));
    this.waiting = new Waiting($('[data-notices]', this), this.say);
    this.book = new Book(ask, { parted: (what) => this.parted(what), wroteOver: (elements) => this.saver.wroteOver(elements), page: data.entry.content, pictures: [...data.given.pictures, ...data.entry.pictures], language: data.contentLanguage, speaks: data.language, packs: data.packs, site: data.site, given: { ...data.given.given, pictures: undefined }, noCss: !data.design.allowed.includes('write_css'), refused: (says) => this.refused(says) });
    this.design = new Design(ask, data.design);
    this.icons = new OwnIcons(ask, { template: $('[data-bring-icons]', this) });
    this.icons.learn(data.entry.icons);
    this.catalog = new Catalog(ask({ do: 'elements', language: data.language, part: data.part }), { menus: data.menus, types: data.types, hints, design: this.design, own: this.icons, says: (word) => this.say(`code-${word}`) });
    this.values = new Values({ book: this.book, catalog: this.catalog, say: this.say, part: data.part, type: data.entry.type, where: data.entry.fields?.where });
    // Around a type with fields of its own, one begins best with all of them.
    if (data.part === 'single') {
      const ready = this.values.typesAt([]).filter(({ design }) => design);
      this.catalog.sections.unshift(...ready.map(({ value, label, design }) => ({ name: `fields-${value}`, label: this.say('with-fields', { kind: label }), text: design, is_ready: true })));
    }
    this.catalog.wordsOf = (pattern) => this.values.words(pattern);
    this.lists = data.lists;
    this.sample = (what) => ask({ do: 'sample', ...what });
    this.chosen = null;
    /** Whether somebody chose it themselves, and didn't only come there. Only then does a key take it away. */
    this.isPicked = false;
    /** The element that somebody writes in on the page. */
    this.writing = null;
    /** The last thing that was written on the page, and is in the book. */
    this.heardLast = 0;
    this.library = new Library({ files: data.files, say: this.say, waiting: this.waiting });
    this.library.learn([...data.given.pictures, ...data.entry.pictures]);
    this.kinds = new Kinds(this.book);
    this.details = new Details($('[data-page-settings]', this), {
      say: this.say,
      labels: data.labels,
      stands: (name) => this.headline.hint(name),
      changed: () => {
        this.share();
        if (this.taken !== undefined && this.details.at('slug')?.now() !== this.taken) this.letGoOfTaken();
        this.saver.changed();
      },
      where: (element, { told }) => new WhereField(element, { say: this.say, changed: told, part: data.part, types: data.types, places: data.places }),
      picture: (element) => new PictureField(element, { library: this.library, say: this.say, changed: () => {
        this.share();
        this.saver.changed();
      } }),
      media: this.library.forFields(),
    });

    this.frame = new Frame($('iframe', this), { heard: this.hears() });
    const names = ['out', 'up', 'down', 'copy', 'remove', 'bold', 'italic', 'link', 'done', 'move', 'unknown', 'text-tools', 'add-before', 'add-after', 'from-none', 'play'];
    this.siteLook = await this.frame.open(data.address, { kinds: this.catalog.forFrame(), texts: Object.fromEntries(names.map((name) => [name, this.say(name)])), language: data.language });
    this.wear();
    this.parts(this.look);
    this.design.addEventListener('changed', ({ detail }) => this.designed(detail));
    this.design.addEventListener('overtaken', () => toast(this.say('design-clash')));
    this.turnRound(this.frame.dir);
    this.save(ask, data.entry);
    this.details.show(this.entry);
    this.share();
    this.marks = new AiMarks(this, data.marks, {
      book: this.book,
      here: $('[data-marks-here]', this),
      settings: $('[data-page-settings]', this),
      choose: (id) => this.choose(id, 'tree'),
      told: (ids, count) => this.showMarked(ids, count),
    });
    this.listen();
    this.frame.screens(this.design.now.tokens.screen);
    this.lookAs(this.frame.widthThatFits());
    this.show(true);
    this.book.addEventListener('given', () => this.showPage(false, 'site'));
    this.fillLists();
    this.book.addEventListener('changed', ({ detail }) => {
      this.show(false, detail.by);
      this.fillLists();
      this.saver.changed();
    });
    this.waiting.addEventListener('changed', () => {
      this.cssHere();
      this.told(this.saver.state);
      if (this.waiting.onScreen === 'long') this.saver.keep();
      else if (this.saver.isSaved()) this.saver.forget();
    });
    const { early } = this;
    this.early = null;
    for (const news of early) this.heard(news);
    if (await this.saver.bringBack()) toast(this.say('restored-text'));
    // The title can be written in from when the page is seen, and that is before anybody hears it.
    if (!this.saver.isStored()) this.saver.changed();
    this.toggleAttribute('data-ready', true);
    // Somebody pressed "Publish" where it couldn't be shown what there is to know about it.
    if (new URLSearchParams(location.search).has('publish')) {
      history.replaceState(null, '', location.pathname);
      this.publish();
    }
    this.ready({ saver: this.saver, put: (entry, stored) => this.putByTool(entry, stored) });
  }

  /** Ask the site what is in the lists that nobody has asked about yet. One question at a time, and the last answer counts for all of
   * those that somebody chose meanwhile. */
  async fillLists() {
    if (this.isFilling) return;
    this.isFilling = true;
    while (this.book.wants.length) {
      const asked = JSON.stringify(this.book.wants.slice(0, 10));
      const answer = await fetch(`${this.lists}?lists=${encodeURIComponent(asked)}`, { headers: { accept: 'application/json' } }).then((found) => (found.ok ? found.json() : null), () => null);
      // It's asked again when something else changes on the page.
      if (!answer) break;
      this.library.learn(answer.pictures);
      this.book.give(answer);
    }
    this.isFilling = false;
  }

  /** An AI tool in this browser made the page into this. It's one step to undo, as what somebody does themselves. */
  putByTool(entry, { pictures, icons }) {
    const { book } = this;
    // There's something new to look through, as soon as it's stored.
    this.marks.want();
    this.library.learn(pictures);
    const isDifferent = this.icons.learn(icons);
    this.entry = entry;
    this.headline.show(entry.title);
    this.details.show(entry);
    this.share();
    const { edits } = book.ask({ do: 'steps', from: book.page, to: entry.page, most: Number.MAX_SAFE_INTEGER });
    if (edits.length) book.edit(edits, { pictures, by: 'site' });
    else if (isDifferent) this.show(false, 'site');
  }

  /** For what is shown in the panel: nothing there moves when it changes. */
  steady(change) {
    change();
  }

  /** Over the page, where it moves nothing. */
  notice(what) {
    const made = notice(this, what);
    $('[data-notices]', this).append(made);
    return made;
  }

  unsay(kind) {
    $(`[data-notice="${kind}"]`, this)?.remove();
  }

  rearrange(change) {
    change();
  }

  /** What to call a place that isn't an element. */
  labelOf(place) {
    if (place === 'entry') return '';
    if (place === 'title') return this.headline.label;
    const element = place.startsWith('block:') && this.book.find(place.slice(6));
    if (element) return this.catalog.nameOf(element);
    return place.startsWith('block:') ? '' : this.details.labelOf(place);
  }

  /** A stored value as people know it, at a place on the page or of it. */
  words(value, place = '', what = '') {
    const type = this.book.find(place.slice(6))?.type;
    return (type && value !== null && value !== undefined && this.catalog.said({ what, theirs: value, type }, this.panel)) || this.details.words(value, place, what);
  }

  /** Which elements AI tools have changed, and how many changes there are. */
  showMarked(ids, count) {
    this.tree.mark(new Set(ids));
    this.frame.tell('marks', { ids });
    const button = $('[data-marked]', this);
    button.hidden = !count;
    reword($('span', button), this.say(count === 1 ? 'review-one' : 'review-many', { count }));
  }

  /** What is known about the page itself, in the panel. */
  openPage() {
    this.choose(null, 'page');
    if (isSmall()) {
      if (this.dataset.sheet !== 'panel') this.sheet('panel');
    }
    $('[data-page-settings]', this).focus();
  }

  /** Everything beside the page. */
  parts(look) {
    const { book, catalog, say, sample } = this;
    const isPart = 'part' in this.dataset;
    const { part } = this.dataset;
    const common = { book, catalog, say, sample, look, isPart, part, values: this.values };
    this.tree = new Tree($('.build-tree', this), { ...common, choose: (id) => this.choose(id, 'tree'), act: (what, id) => this.act(what, id), near: (id) => this.frame.tell('near', { id }), name: (id, name) => this.name(id, name) });
    this.dragging = new Dragging({
      frame: this.frame,
      tree: this.tree,
      look,
      sample: ({ blocks }) => sample({ blocks }),
      began: ({ id }) => {
        this.dataset.dragging = '';
        if (id) this.choose(id, 'drag');
      },
      landed: (what, at) => this.land(what, at),
      ended: (what, at) => {
        delete this.dataset.dragging;
        if (!at) this.announce('not-moved');
        if (at && isSmall()) this.sheet(null);
        // What came from others meanwhile, and what was done just now.
        this.saver.changed();
      },
    });
    const chosen = (what) => this.put(what, this.placeToAdd());
    this.add = new Add($('#build-add', this), { ...common, chosen });
    this.adder = $('#build-adder', this);
    this.more = new Add(this.adder, {
      ...common,
      chosen: (what) => {
        this.isAdded = true;
        this.adder.hidePopover();
        this.put(what, this.addAt);
      },
    });
    const taken = (tile) => {
      const { type, section, value } = tile.dataset;
      if (value) return { type, value, within: this.values.holdersOf(value), blocks: [this.values.elementFor(value) ?? readyIn(value)] };
      if (type) return { type, blocks: [catalog.needs(type) || !catalog.textOf(type) ? catalog.example(type) : catalog.example(type)] };
      return { type: SECTION, section, blocks: this.blocksOf(catalog.sections.find(({ name }) => name === section)) };
    };
    for (const root of [this.add.root, this.adder, $('[data-start]', this)]) this.dragging.from(root, '[data-type], [data-section]', taken);
    this.dragging.from(this.tree.root, '[role="treeitem"]', ({ dataset: { id } }) => this.tree.naming !== id && ({ id, type: book.find(id).type, blocks: [book.find(id)] }));
    const edit = (edits, more = {}) => Boolean(book.edit(edits, { about: [this.chosen], ...more, by: 'panel' }));
    this.named = new Named({ ...common, design: this.design, edit, question: (what) => this.question(what), copyLook: () => this.copyText(false), lookLike: () => this.lookLike() });
    this.panel = new Panel($('.build-panel', this), {
      ...common,
      play: (id) => this.frame.tell('play', { id }),
      pictures: this.library,
      choose: (id) => this.choose(id, 'panel'),
      waiting: this.waiting,
      write: (words, more) => this.putWords(words, more),
      edit,
      named: this.named,
      name: (id, name) => this.name(id, name),
      hide: (id, isHidden) => this.hide(id, isHidden),
      leftOut: (back) => this.leftOut(back),
      kinds: this.kinds,
      values: this.values,
      become: (id, kind) => this.become(id, kind),
      act: (what) => this.act(what),
      writeCss: () => this.showCss('element'),
    });
    this.code = new Code($('.build-code:not(.build-css)', this), { ...common, chosen: (id) => this.choose(id, 'code'), half: (isHalf) => this.halfWritten(isHalf) });
    const css = $('.build-css', this);
    if (css) {
      this.css = new Css(css, {
        ...common, design: this.design, picture: (then) => this.library.choose(then), half: (isHalf, what) => this.halfCss(isHalf, what), aimed: () => this.cssHere(),
        stray: (text) => this.beside(`css ${crypto.randomUUID()}`, { title: 'css-taken', text: 'css-taken-text', words: text }),
      });
    }
    this.find = new Find($('#build-add', this), {
      ...common,
      commands: () => this.commands(),
      page: this.entryId,
      choose: (id) => {
        this.choose(id, 'tree');
        this.toPage();
      },
      back: () => this.toPage(),
    });
    const side = $('#build-design', this);
    if (side) this.tokens = new Tokens(side, { design: this.design, say, names: this.panel, waiting: this.waiting, save: () => this.saveDesign(), letGo: () => this.leaveDesign(), question: (what) => this.question(what) });
    const start = $('[data-start] [data-tiles]', this);
    // A header or a footer can begin as any of its own.
    const first = isPart ? catalog.sections : FIRST.map((name) => catalog.sections.find((section) => section.name === name));
    start.append(...first.map((section) => sectionTile(section, { sample, look, isPart })));
    start.addEventListener('click', ({ target }) => {
      const { section } = target.closest('[data-section]')?.dataset ?? {};
      if (section) this.put({ section: catalog.sections.find(({ name }) => name === section) }, { end_of: null });
    });
    $('[data-begin-empty]', this).addEventListener('click', () => this.put({ type: SECTION }, { end_of: null }));
  }

  // ---- Showing.

  /** Show the page as on another screen. What the choices in the panel are for is another thing, and chosen there. */
  lookAs(width) {
    for (const input of $$('[name="width"]', this)) input.checked = input.value === width;
    for (const button of $$('[data-look-as]', this)) button.setAttribute('aria-pressed', String(button.dataset.lookAs === width));
    // Where the picker is in a menu, it's always said.
    $('[data-looks]', this).textContent = this.catalog.widths.find(({ name }) => name === width).label;
    this.frame.as(width);
  }

  /** Show it from right to left or the other way, to see that it holds in other languages. Only here. */
  turnRound(dir = this.frame.dir === 'rtl' ? 'ltr' : 'rtl') {
    if (dir !== this.frame.dir) this.frame.turn(dir);
    for (const button of $$('[data-do="turn-round"]', this)) button.setAttribute('aria-pressed', String(dir === 'rtl'));
  }

  /** Show the page, and everything that is drawn small beside it, in the design as it is now. */
  wear() {
    const { css, faces, own } = this.design.now;
    this.look = lookOf(this.siteLook + css + own, this.look);
    // The letters of what is drawn small belong to the window itself.
    if (!this.faces) document.adoptedStyleSheets.push(this.faces = new CSSStyleSheet());
    if (this.faceRules !== faces) this.faces.replaceSync(faces);
    this.faceRules = faces;
    // The frame counts as another site. See `for_building`.
    this.frame.tell('design', { css, own, faces: faces.replaceAll('.woff2"', '.woff2?frame"') });
  }

  /** The design of the site is another one, or somebody tries one out. */
  designed({ isNewStyle }) {
    const { design, panel } = this;
    this.wear();
    if (isNewStyle) {
      this.frame.screens(design.now.tokens.screen);
      this.showPage(true);
    }
    panel.redesigned();
    this.tokens?.show();
    this.css?.changed('design');
    this.showSteps();
    if (!design.isTried) this.waiting.drop('design');
    else {
      this.waiting.set('design', {
        kept: { kind: 'design', draft: design.draft },
        title: this.say('design-held'),
        text: this.say('design-held-text'),
        acts: [{ label: 'design-save', run: () => this.saveDesign() }, { label: 'waiting-show', run: () => this.showSide('design') }, { label: 'design-let-go', run: () => this.leaveDesign() }],
      });
    }
  }

  leaveDesign() {
    const { draft } = this.design;
    this.design.letGo();
    this.leftOut(() => this.design.bring(draft));
  }

  async saveDesign() {
    // A field that somebody is still in is told first.
    if (this.tokens?.root.contains(document.activeElement)) document.activeElement.blur();
    if (!this.design.isTried) return;
    const { was, problem } = await this.design.save();
    if (problem) toast(this.say(problem === 'clash' ? 'design-clash' : 'design-failed'));
    else {
      toast(this.say('design-saved'), async () => {
        const back = await this.design.send(was);
        toast(this.say(back.problem ? (back.problem === 'clash' ? 'undo-clashed' : 'design-failed') : 'undone'));
      });
    }
  }

  /** `by` is where it was changed. The frame gets the words that aren't stored too, and leaves them where they stand. It also gets the
   * texts with a space around them: the HTML of a page has none there, and whoever goes on writing would take away the space that
   * somebody else has just written. */
  showPage(isAll, by) {
    const held = [...this.waiting.all.values()].filter(({ held, isBeside }) => held && !isBeside).map(({ id, held }) => [id, held]);
    const known = new Set(held.map(([id]) => id));
    for (const { id, props: { text, marks = [] } = {} } of this.book.found.values()) if (typeof text === 'string' && text !== text.trim() && !known.has(id)) held.push([id, { text, marks }]);
    const { wanted, ...page } = this.book.ask({ do: 'show', all: isAll });
    if (page.first_heading !== this.heading) {
      this.heading = page.first_heading;
      this.share();
    }
    // Without a title the page is called what its first heading says, and nobody reads that twice.
    const title = this.headline.title.trim() ? this.headline.value : this.say('no-title');
    const hasTitle = page.has_title || (!this.headline.title.trim() && Boolean(this.heading));
    this.frame.show({ ...page, title, has_title: hasTitle, heard: this.heardLast, held, isMine: ['undo', 'redo', 'remove', 'code', 'paste', 'kind'].includes(by) });
    clearTimeout(this.wants);
    if (wanted.length) this.wants = setTimeout(() => this.askPlugins(wanted), 300);
  }

  /** Get what only the site knows of some elements, from the plugins that they're from. They show an example until it's here, and
   * the next change asks again when it doesn't come. */
  async askPlugins(wanted) {
    const { status, body } = await this.saver.send('POST', this.askPluginsAt, wanted.map(({ asks }) => asks));
    if (status !== 200) return;
    const given = Object.fromEntries(wanted.map(({ key }, index) => [key, body.given[index] ?? null]));
    this.book.ask({ do: 'give_from_plugins', given, pictures: body.pictures });
    if (Object.values(given).some((one) => one !== null)) this.showPage(false);
  }

  show(isAll, by) {
    const { book } = this;
    // The frame says in a moment what was written there last, and where.
    if (this.writing && !book.find(this.writing) && book.before.found?.has(this.writing)) this.gone = book.before;
    for (const { id, key, held, isBeside } of this.waiting.all.values()) {
      if (held && !isBeside && !book.find(id)) this.beside(key, { title: by === 'site' ? 'taken-title' : 'words-held', text: by === 'site' ? 'taken-text' : 'words-removed', words: held.text, marks: held.marks, from: book.before.page, ids: [id] });
    }
    // Before anything else is chosen there: the frame has to see for itself that what somebody writes in is gone.
    this.showPage(isAll, by);
    if (this.chosen && !book.find(this.chosen)) {
      // After Enter or a join, the frame has chosen the other element already.
      if (['split', 'join'].includes(by)) this.chosen = null;
      else this.choose(null, 'gone');
    }
    this.tree.show(this.chosen);
    this.panel.open(this.chosen);
    this.offerFields();
    this.marks?.place(this.chosen);
    this.code.changed(by);
    this.css?.changed(by);
    this.showSteps();
    $('[data-start]', this).hidden = book.page.root.length > 0;
    const { length } = book.reminders;
    const missing = $('[data-missing]', this);
    missing.hidden = !length;
    reword($('span', missing), this.countReminders());
  }

  /** Whether there's something to undo, or to do again. */
  showSteps() {
    const { book, css } = this;
    for (const [name, can] of [['undo', book.undoes || css?.canTurn('undo')], ['redo', book.redoes || css?.canTurn('redo')]]) for (const button of $$(`[data-do="${name}"]`, this)) button.disabled = !can;
  }

  /** Choose an element, or nothing. `by` is where, so that the place somebody works in stays as it is. */
  choose(id, by) {
    if (by !== 'again') this.isPicked = !['undo', 'remove', 'gone', 'missing', 'words'].includes(by);
    if (this.chosen === id && !['again', 'undo'].includes(by)) return;
    this.chosen = id;
    this.dataset.chosen = id ?? '';
    if (by !== 'frame') this.frame.tell('choose', { id, scroll: by !== 'drag' });
    if (by === 'gone') return;
    this.offerFields();
    this.tree.show(id);
    this.panel.open(id);
    this.marks?.place(id);
    this.code.choose(id);
    this.css?.choose(id);
  }

  /** The fields that can be put where something new goes now. */
  offerFields() {
    this.add.fieldsAt(this.chosen && this.book.find(this.chosen) ? this.holderOf(this.placeToAdd()) : null);
  }

  /** On a phone, what is at the sides on a computer comes from below. */
  sheet(name) {
    const now = this.dataset.sheet === name ? null : name;
    if (now) this.dataset.sheet = now;
    else delete this.dataset.sheet;
    for (const button of $$('[data-sheet-for]', this)) button.setAttribute('aria-expanded', String(button.dataset.sheetFor === now));
    if (now === 'add' || now === 'tree') this.tab(now);
    if (isSmall()) this.openBeside(['code', 'css'].includes(now) ? now : null);
  }

  tab(name) {
    this.dataset.side = name;
    for (const tab of $$('.build-left [role="tab"]', this)) {
      const isHere = tab.dataset.tab === name;
      tab.setAttribute('aria-selected', String(isHere));
      tab.tabIndex = isHere ? 0 : -1;
      $(`#${tab.getAttribute('aria-controls')}`, this).hidden = !isHere;
    }
  }

  /** Show what is at the side, wherever that is on this screen. */
  showSide(name) {
    if (isSmall()) {
      if (!['add', 'tree'].includes(this.dataset.sheet)) this.sheet('add');
    } else if (this.isBeside && !$('.build-left', this).offsetWidth) this.openBeside(null);
    this.tab(name);
  }

  /** Open the page as `code`, or the `css`, beside the page, or close whichever of them is open. There's room for one. */
  openBeside(name) {
    const was = this.isBeside ?? null;
    if (name === was) return;
    this.isBeside = name;
    this.toggleAttribute('data-code', Boolean(name));
    this.dataset.beside = name ?? '';
    for (const button of $$('[data-do="code"]', this)) button.setAttribute('aria-pressed', String(name === 'code'));
    if (was === 'css') this.css.open(false);
    if (was === 'code') this.code.open(false);
    if (name === 'css') this.css.open(true, this.chosen);
    if (name === 'code') {
      this.code.open(true);
      this.code.choose(this.chosen);
    }
    this.showSteps();
  }

  openCode(isOpen) {
    this.openBeside(isOpen ? 'code' : null);
  }

  /** Write CSS for `what`: the `element` that is chosen, the `page`, or the whole `site`. */
  showCss(what, id = this.chosen) {
    if (!this.css) return;
    if (id && id !== this.chosen && this.book.find(id)) this.choose(id, 'panel');
    if (isSmall()) {
      if (this.dataset.sheet !== 'css') this.sheet('css');
    } else this.openBeside('css');
    this.css.aim(what);
    this.css.input.focus();
  }

  /** CSS that is only half written waits, for each place by itself. */
  halfCss(isHalf, { key, what, id, text }) {
    const name = `css ${key}`;
    if (!isHalf) {
      this.waiting.drop(name);
      return;
    }
    this.waiting.set(name, {
      kept: { kind: 'css', what, id, text },
      title: this.say('css-held'),
      text: this.say(`css-held-${what}`),
      acts: [{ label: 'waiting-show', run: () => this.showCss(what, id ?? undefined) }, { label: 'waiting-let-go', run: () => {
        const was = this.css.letGo(key);
        this.leftOut(() => this.css.bring(was) || this.cssBeside(text));
      } }],
    });
  }

  /** What is half written says so where somebody writes it. A notice is for what they don't see. */
  cssHere() {
    const here = this.css?.isOpen ? `css ${this.css.key}` : null;
    for (const notice of $$('[data-waits^="css "]', this)) notice.toggleAttribute('data-here', notice.dataset.waits === here);
  }

  /** CSS that has no place any more, or whose place has other CSS that waits. */
  cssBeside(text) {
    this.beside(`css ${crypto.randomUUID()}`, { title: 'css-brought', text: 'css-brought-text', words: text });
  }

  announce(name, gaps) {
    this.announceText(this.say(name, gaps));
  }

  announceText(text) {
    const place = $('[data-announce]', this);
    // The same words twice are news too.
    place.textContent = text + (place.textContent.endsWith('\u00a0') ? '' : '\u00a0');
  }

  // ---- What isn't on the page as it's stored. See `waiting.js`.

  /** Words that somebody wrote in an element, on the page or in the panel. They're on the page, or they wait where they stand. */
  putWords({ id, text, marks }, more = {}) {
    const key = `words ${id}`;
    if (!this.book.find(id)) {
      const thing = this.waiting.get(key);
      if (thing) this.waiting.set(key, { words: text, held: { text, marks } });
      return false;
    }
    if (this.book.edit([{ do: 'replace_text', block: id, text, marks }], { about: [id], ...more, isQuiet: true })) {
      this.waiting.drop(key);
      return true;
    }
    // As long as it can't be on the page, what was done to it is gone through here.
    const was = this.waiting.get(key);
    const steps = was?.held && !was.isBeside ? { step: more.key, before: more.key === was.step ? was.before : [...was.before, was.held] } : { step: more.key, before: [] };
    this.leftBehind = null;
    this.hold({ id, text, marks, after: [], ...steps });
    if (more.by !== 'frame') this.showPage(false);
    return true;
  }

  /** Words that can't be on the page as they are wait where they stand, with the steps `before` and `after` them. */
  hold({ id, text, marks, step, before, after }) {
    const key = `words ${id}`;
    const count = [...text].length;
    this.waiting.set(key, {
      id, step, before, after,
      held: { text, marks },
      kept: { kind: 'words' },
      title: this.say('words-held'),
      text: count > MOST ? this.say('words-too-long', { count: count.toLocaleString(), most: MOST.toLocaleString() }) : this.say('words-not-possible'),
      acts: [{ label: 'waiting-show', run: () => this.write(id) }, { label: 'copy-words', run: () => this.copyWords(text) }, { label: 'waiting-let-go', run: () => this.letGo(key) }],
    });
  }

  copyWords(text) {
    navigator.clipboard?.writeText(text).then(() => this.announce('copied'), () => {});
  }

  letGo(key) {
    const again = () => {
      this.showPage(true);
      this.panel.build();
    };
    const back = this.waiting.leave(key);
    again();
    this.leftOut(() => { back(); again(); });
  }

  /** Something was let go. One press brings it `back`. */
  leftOut(back) {
    toast(this.say('left-out'), back);
  }

  /** Go through the steps of words that wait. Whether there were any. */
  turnWords(what) {
    const { waiting } = this;
    const show = () => {
      this.showPage(true);
      this.panel.build();
      this.announce(what === 'undo' ? 'undone' : 'redone');
      return true;
    };
    if (what === 'redo' && this.leftBehind) {
      const { id, text, after } = this.leftBehind;
      if ((this.book.find(id)?.props?.text ?? '') !== text) return false;
      this.leftBehind = null;
      this.hold({ id, ...after.at(-1), step: null, before: [], after: after.slice(0, -1) });
      return show();
    }
    const id = this.writing ?? this.chosen;
    const thing = waiting.get(`words ${id}`);
    if (!thing?.held || thing.isBeside) return false;
    const [before, after] = [[...thing.before], [...thing.after]];
    if (what === 'undo' && !before.length) {
      waiting.drop(thing.key);
      this.leftBehind = { id, text: this.book.find(id).props?.text ?? '', after: [...after, thing.held] };
      return show();
    }
    const [from, to] = what === 'undo' ? [before, after] : [after, before];
    if (!from.length) return false;
    to.push(thing.held);
    this.hold({ id, ...from.pop(), step: null, before, after });
    return show();
  }

  /** Words that have no place on the page any more. They're in a notice, where they can be read, changed and copied. With the page
   * `from`, they can be put back. */
  beside(key, { title, text, words, from, ids, marks, code }) {
    const back = {
      label: 'put-back',
      run: (now) => this.putBack(key, { from, ids, words: words === undefined ? undefined : now, marks, written: words }),
    };
    return this.waiting.set(key, {
      isBeside: true, words, held: undefined, title: this.say(title), text: this.say(text),
      kept: { kind: 'words', title, text, from, ids, marks, code },
      back: () => this.frame.focus(),
      acts: [...(from ? [back] : []), ...(code ? [{ label: 'code-go-on', run: (now) => this.goOnWithCode(key, now) }] : []), ...(words === undefined ? [] : [{ label: 'copy-words', run: (now) => this.copyWords(now) }]), { label: 'waiting-let-go', run: () => this.leftOut(this.waiting.leave(key)) }],
    });
  }

  /** `marks` are those of the words that were `written` there, before somebody went on in the notice. */
  putBack(key, { from, ids, words, marks, written }) {
    const { book } = this;
    const [id] = ids;
    // Somebody else can have put it back already. These words were written on what was there before that.
    const wasThere = Boolean(book.find(id));
    const isThere = book.putBack(from, ids);
    const element = book.find(id);
    if (!isThere || !element) {
      toast(this.say('not-put-back'));
      return false;
    }
    this.waiting.drop(key);
    const before = wasThere && [...elementsOf(from.root)].find((one) => one.id === id);
    if (before && words !== undefined) {
      // They want the words as they were, and not together with what is there now. To them, that is nothing they have seen.
      if (words === before.props?.text) this.saver.neverSaw(id);
      else this.saver.wroteOver([{ ...before, slots: undefined }]);
    }
    if (words !== undefined && words !== (element.props?.text ?? '')) this.putWords({ id, text: words, marks: marks ? moveMarks(marks, written, words) : moveMarks(element.props?.marks ?? [], element.props?.text ?? '', words) }, { by: 'back' });
    this.choose(id, 'again');
    this.announce('added', { name: this.catalog.label(element.type) });
    return true;
  }

  /** Somebody else took away the element that was being written in. The words go on in a notice, with the cursor. */
  strayed({ id, text, marks, at, isHere }) {
    this.writing = null;
    const from = this.gone?.found.has(id) ? this.gone.page : null;
    if (!text && !from) return;
    const { notice } = this.beside(`words ${id}`, { title: 'taken-title', text: 'taken-text', words: text, marks, from, ids: [id] });
    if (!isHere || at === null) return;
    const field = $('textarea', notice);
    field.focus();
    field.setSelectionRange(at, at);
  }

  /** What two did at the same time was put together, and some of it isn't where it was put. */
  parted({ mine, leftOut, elsewhere }) {
    const find = (id) => [...elementsOf(mine.root)].find((element) => element.id === id);
    for (const id of leftOut) {
      const element = find(id);
      const waits = this.waiting.get(`words ${id}`);
      if (!element || waits?.isBeside) continue;
      // Words that wait there are newer than those on the page: a text that is too long has more than what could be stored.
      const { text, marks } = waits?.held ?? element.props ?? {};
      this.beside(`words ${id}`, { title: 'taken-title', text: text === undefined ? 'taken-element' : 'taken-text', words: text ?? this.catalog.excerpt(element) ?? '', marks, from: mine, ids: [id] });
    }
    if (elsewhere.length) toast(this.say('put-elsewhere'));
  }

  halfWritten(isHalf) {
    if (!isHalf) {
      this.waiting.drop('code');
      return;
    }
    this.waiting.set('code', {
      kept: { kind: 'code' },
      title: this.say('code-held'),
      text: this.say('code-held-text'),
      acts: [{ label: 'waiting-show', run: () => this.showCode() }, { label: 'waiting-let-go', run: () => this.leaveCode() }],
    });
  }

  leaveCode() {
    const kept = this.code.kept();
    this.code.letGo();
    this.leftOut(() => {
      if (this.code.isHalf) this.codeBeside(kept);
      else {
        if (!this.code.isOpen) this.openCode(true);
        this.code.bring(kept);
      }
    });
  }

  showCode() {
    if (isSmall()) {
      if (this.dataset.sheet !== 'code') this.sheet('code');
    } else if (!this.code.isOpen) this.openCode(true);
    this.code.input.focus();
  }

  /** Half-written code that waited, because there was other code already. The two change places. */
  goOnWithCode(key, text) {
    const { code } = this.waiting.get(key).kept;
    const other = this.code.isHalf && this.code.kept();
    this.waiting.drop(key);
    if (!this.code.isOpen) this.openCode(true);
    this.code.bring({ page: code, text });
    this.code.input.focus();
    if (other) this.codeBeside(other);
  }

  codeBeside({ page, text }) {
    this.beside(`code ${crypto.randomUUID()}`, { title: 'code-brought', text: 'code-brought-text', words: text, code: page });
  }

  /** What a window that was closed had besides the page. Gives what has no place here. */
  bringAside(all) {
    const homeless = [];
    for (const { kind, words, ...more } of all) {
      if (kind === 'design') this.design.join(more.draft) || homeless.push({ kind, ...more });
      else if (kind === 'css') this.css?.bring(more) || this.cssBeside(more.text);
      else if (kind === 'code' && this.code.isHalf) this.codeBeside(more);
      else if (kind === 'code') {
        if (!this.code.isOpen) this.openCode(true);
        this.code.bring(more);
      } else if (words || more.from) this.beside(`kept ${crypto.randomUUID()}`, { title: 'words-brought', text: 'words-brought-text', ...more, words });
    }
    return homeless;
  }

  refused(says) {
    toast(this.say('not-possible'));
    console.info(says);
  }

  // ---- What somebody does.

  /** Where something new goes when nobody has said where: after what is chosen, or in it when it's empty. */
  placeToAdd() {
    const { chosen, book, catalog } = this;
    if (!chosen) return { end_of: null };
    return catalog.kind(book.find(chosen).type)?.holds ? { end_of: chosen } : { after: chosen };
  }

  /** The id of what a place is in, or null for the page. */
  holderOf(at) {
    const [[where, id]] = Object.entries(at);
    return where.endsWith('_of') ? id : this.book.ownerOf(id);
  }

  /** The nearest place from `at` and outwards that takes this type. */
  placeFor(type, at) {
    const { book, catalog } = this;
    // What it was to be beside can be gone by now.
    const [beside] = Object.values(at);
    let place = beside === null || book.find(beside) ? at : { end_of: null };
    for (let holder = this.holderOf(place); ; holder = this.holderOf(place)) {
      if (type !== SECTION && catalog.takes(holder && book.find(holder).type, type)) return place;
      if (holder === null) return catalog.takes(null, type) ? place : null;
      place = { after: holder };
    }
  }

  /** Whether the page is made of sections, so that what is put on the page itself gets one around it. */
  get isOfSections() {
    const { root } = this.book.page;
    return !root.length || root.some(({ type }) => type === SECTION);
  }

  /** Whether something stands on the page as it is, with no section around it. */
  isWhole(type) {
    return [SECTION, 'core/content'].includes(type) || Boolean(this.catalog.kind(type)?.alone);
  }

  /** Something new was pressed or dropped. Some of it has to be chosen first, such as a picture. */
  put({ type, section, value }, wanted) {
    const { catalog } = this;
    if (section) return this.insert(this.blocksOf(section), wanted);
    if (value) {
      const at = this.placeFor(type, wanted);
      if (!at) return this.announce('not-possible');
      const holder = this.holderOf(at);
      if (/^(field|row)\./.test(value)) {
        const element = this.values.elementFor(value, holder);
        // What is in a row is only there, where each of them is shown.
        return element ? this.insert([structuredClone(element)], at) : this.announce('not-possible');
      }
      const isInList = holder !== null && [holder, ...this.book.above(holder)].some((id) => this.book.find(id).type === 'core/entries');
      return this.insert([readyIn(value, isInList ? 'core/entries' : null)], at);
    }
    const at = this.placeFor(type, wanted);
    if (!at) return this.announce('not-possible');
    const needs = catalog.needs(type);
    if (needs?.type === 'image') return this.library.choose((props, pictures) => this.insert([catalog.fresh(type, props)], at, { pictures }));
    if (needs) return this.askFor('video', { text: '', value: '' }, (value) => this.insert([catalog.fresh(type, { [needs.name]: value })], at) !== null);
    return this.insert([catalog.fresh(type)], at);
  }

  /** The elements of a section that is made already. */
  blocksOf({ text, is_ready: isReady }) {
    return this.sample({ text, is_ready: isReady }).blocks;
  }

  insert(blocks, wanted, { pictures } = {}) {
    let at = this.placeFor(blocks[0].type, wanted);
    if (!at) return null;
    const isLoose = this.holderOf(at) === null && this.isOfSections && !this.isWhole(blocks[0].type);
    const all = isLoose ? [{ type: SECTION, slots: { default: blocks } }] : blocks;
    // Each new one is after the one before, so they are put there from the last.
    const edits = [...all].reverse().map((block) => ({ do: 'insert', block, at }));
    if ('end_of' in at || 'before' in at) edits.reverse();
    at = null;
    const ids = this.book.edit(edits, { pictures, by: 'add' });
    if (!ids) return null;
    const outer = this.outermost(ids);
    const id = isLoose ? this.book.inside(outer)[0].id : outer;
    this.choose(id, 'new');
    this.announce('added', { name: this.catalog.label(this.book.find(id).type) });
    const [first] = this.wordsIn(id);
    // Whoever puts a text on the page wants to write it. A whole section is looked at first.
    if (first && blocks.length === 1 && blocks[0].type !== SECTION && !this.book.find(first).props?.text) this.write(first);
    else {
      this.frame.focus();
      if (this.isByKeys) this.frame.tell('back');
    }
    this.isByKeys = false;
    return ids;
  }

  outermost(ids) {
    return ids.find((id) => !ids.includes(this.book.ownerOf(id))) ?? ids[0];
  }

  /** The elements in this one that somebody can write in, with itself. */
  wordsIn(id) {
    const { type, style } = this.book.find(id);
    // Nobody writes what comes from the entry.
    if (style?.from?.text) return [];
    if (this.catalog.textOf(type)) return [id];
    return this.book.inside(id).flatMap((child) => this.wordsIn(child.id));
  }

  write(id, at) {
    this.frame.focus();
    this.frame.tell('write', { id, at });
  }

  /** Something was let go. */
  land({ id, type, section, value, blocks }, at) {
    if (id) return this.move(id, at);
    if (section) return this.insert(blocks, at);
    return this.put({ type, value }, at);
  }

  move(id, wanted) {
    const { type } = this.book.find(id);
    const at = this.catalog.takes(null, type) || this.holderOf(wanted) !== null ? wanted : null;
    if (!at) return;
    const isLoose = this.holderOf(at) === null && !this.isWhole(type) && this.isOfSections;
    const edits = [{ do: 'move', block: id, at }];
    if (isLoose && this.book.ownerOf(id) !== null) edits.push({ do: 'wrap', blocks: [id], in: { type: SECTION } });
    if (this.book.edit(edits, { about: [id], by: 'move' })) {
      this.choose(id, 'again');
      this.announce('moved', { name: this.catalog.nameOf(this.book.find(id)) });
    }
  }

  act(what, id = this.chosen) {
    const { book, catalog } = this;
    const element = book.find(id);
    if (!element) return;
    const owner = book.ownerOf(id);
    const [before, after] = book.beside(id);
    const acts = {
      up: () => (before ? this.move(id, { before }) : this.announce('is-first')),
      down: () => (after ? this.move(id, { after }) : this.announce('is-last')),
      out: () => owner && this.choose(owner, 'out'),
      'point-in': () => this.shift(id, 'pointIn'),
      'point-out': () => this.shift(id, 'pointOut'),
      leave: () => {
        if (this.shift(id, 'pointOut')) return;
        const at = owner && this.placeFor(element.type, { after: owner });
        if (at) this.move(id, at);
      },
      enter: () => !this.shift(id, 'pointIn') && before && catalog.takes(book.find(before).type, element.type) && this.move(id, { end_of: before }),
      copy: () => {
        const ids = book.edit([{ do: 'duplicate', block: id }], { about: [id], by: 'copy' });
        if (!ids) return;
        this.choose(this.outermost(ids), 'new');
        this.announce('copied');
      },
      remove: () => {
        const next = after ?? before ?? owner;
        if (!book.edit([{ do: 'remove', block: id }], { about: [id], by: 'remove' })) return;
        // The next press of the same key takes away nothing, unless it's in the tree, where the next one is seen to be chosen.
        this.choose(next, this.tree.root.contains(document.activeElement) ? 'tree' : 'remove');
        if (!next && document.activeElement === this.frame.element) this.add.search.focus();
        toast(this.say('removed', { name: catalog.nameOf(element) }), () => this.turn('undo'));
      },
      hide: () => this.hide(id, catalog.hiddenOn(element).length < catalog.widths.length),
      write: () => (this.wordsIn(id).length ? this.write(this.wordsIn(id)[0]) : this.openPanel()),
    };
    acts[what]?.();
  }

  /** Make a text another kind of text. Whoever writes in it goes on at its end. */
  become(id, kind) {
    const become = this.kinds.become(id, kind);
    if (!become) return;
    const isWriting = this.writing === id;
    if (isWriting) this.frame.tell('stop');
    if (!this.book.edit(become.edits, { about: [id, become.id], by: 'kind' })) return;
    this.choose(become.id, 'again');
    this.announce('kind-is', { name: this.say(`kind-${kind}`) });
    if (isWriting) this.write(become.id);
  }

  /** Move a point into the one before it, or out of the one that it's in. Whether it could go there. */
  shift(id, way) {
    const edits = this.kinds[way](id);
    if (!edits || !this.book.edit(edits, { about: [id], by: 'move' })) return false;
    this.choose(id, 'again');
    this.announce('moved', { name: this.catalog.nameOf(this.book.find(id)) });
    return true;
  }

  /** Call an element something, or, without a name, what it is. */
  name(id, name) {
    this.book.edit([{ do: 'set_style', block: id, style: { called: name } }], { about: [id], by: 'panel' });
  }

  /** Whether an element is seen, on every screen. */
  hide(id, isHidden) {
    const [widest, ...others] = this.catalog.widths.map(({ name }) => name);
    const style = { [widest]: { hidden: isHidden || null }, ...Object.fromEntries(others.map((name) => [name, { hidden: null }])) };
    if (!this.book.edit([{ do: 'set_style', block: id, style }], { about: [id], by: 'panel' })) return;
    this.announce(isHidden ? 'now-hidden' : 'now-shown', { name: this.catalog.nameOf(this.book.find(id)) });
  }

  openPanel() {
    this.panel.go('content');
    if (isSmall() && this.dataset.sheet !== 'panel') this.sheet('panel');
    $('.build-panel [data-fields] :is(input, textarea, select, button)', this)?.focus();
  }

  /** Undo, or do again. Somebody who writes stays in the text, with the cursor where it was changed. */
  turn(what) {
    const { book, code, css, writing } = this;
    if (code.turn(what) || css?.turn(what)) {
      this.showSteps();
      return;
    }
    if (what === 'undo') code.untyped = [];
    // What isn't on the page is what was done last there.
    if (this.turnWords(what)) return;
    const before = new Map(book.found);
    const about = book.turn(what);
    if (about === false) toast(this.say('undo-clashed'));
    if (!about) return;
    this.announce(what === 'undo' ? 'undone' : 'redone');
    const id = about.find((one) => book.find(one));
    if (!id || (book.find(writing) && about.includes(writing))) return;
    const [was, now] = [before.get(id), book.find(id)].map((element) => element?.props?.text);
    if (writing && was !== undefined && now !== undefined && was !== now) {
      let at = 0;
      while (at < Math.min(was.length, now.length) && was[at] === now[at]) at += 1;
      this.choose(id, 'undo');
      this.write(id, at);
    } else this.choose(id, 'undo');
  }

  /** An address for a link or a video. `done` says whether it's right. */
  askFor(name, { value }, done) {
    const dialog = $('#build-address', this);
    const input = $('input', dialog);
    $('h2', dialog).textContent = this.say(`${name}-title`);
    $('.help', dialog).textContent = this.say(`${name}-help`);
    $('[data-unlink]', dialog).hidden = name !== 'link' || !value;
    input.value = value;
    this.leads.isOn = name === 'link';
    input.placeholder = this.leads.isOn ? this.say('menu-add-find') : 'https://';
    input.removeAttribute('aria-invalid');
    const wrong = $('.error', dialog);
    wrong.hidden = true;
    this.answer = (typed) => {
      const address = typed === null ? null : toAddress(typed);
      const isRight = (typed === null || Boolean(address)) && done(address) !== false;
      if (isRight) {
        this.isAnswered = true;
        dialog.close();
      } else {
        wrong.hidden = false;
        input.setAttribute('aria-invalid', 'true');
        input.focus();
      }
    };
    this.isAnswered = false;
    // Whoever changes their mind is back in the text, at the same words.
    dialog.addEventListener('close', () => {
      if (this.isAnswered || name !== 'link') return;
      this.frame.focus();
      this.frame.tell('back');
    }, { once: true });
    dialog.showModal();
    input.select();
    this.leads.show(this.leads.isOn ? value : '');
    this.leads.offer();
  }

  async copyText(isCut) {
    const { chosen, book } = this;
    if (!chosen) return;
    const { text, lines } = book.ask({ do: 'text' });
    const [, first, last] = lines.find(([id]) => id === chosen);
    const all = text.split('\n').slice(first - 1, last);
    const space = /^ */.exec(all[0])[0].length;
    this.copied = all.map((line) => line.slice(space)).join('\n');
    // On the clipboard it's a text that anybody can read, and that the code view takes too.
    navigator.clipboard?.writeText(this.copied).catch(() => {});
    if (isCut) this.act('remove');
    else this.announce('copied');
  }

  /** What was copied last, here or anywhere else: `{ text, html, files }`. */
  async pasted() {
    const { clipboard } = navigator;
    try {
      if (!clipboard?.read) return { text: await clipboard.readText(), files: [] };
      const [item] = await clipboard.read();
      const read = async (type) => (item?.types.includes(type) ? (await item.getType(type)).text() : '');
      const [text, html] = [await read('text/plain'), await read('text/html')];
      const picture = item?.types.find((type) => type.startsWith('image/'));
      // Programs for writing put a picture of the words beside them.
      const files = picture && !text ? [new File([await item.getType(picture)], `${this.say('picture')}.${picture.slice(6).split('+')[0]}`, { type: picture })] : [];
      return { text, html, files };
    } catch {
      return { text: this.copied ?? '', files: [] };
    }
  }

  /** Give what is chosen the look of the element that was copied, on this page or on another one. */
  async lookLike() {
    const { chosen } = this;
    const { text } = await this.pasted();
    if (!chosen || !this.book.find(chosen)) return;
    const worn = /^\s*<[a-z]/i.test(text) && this.book.wear([chosen], text);
    if (!worn) toast(this.say('look-nothing'));
    else this.announce('look-pasted');
  }

  async pasteText() {
    const { text, html, files } = await this.pasted();
    const at = this.chosen ? { after: this.chosen } : { end_of: null };
    if (files.length) return this.bringPictures(files, at);
    const isOurs = /^\s*<[a-z]/i.test(text);
    const answer = isOurs ? this.book.ask({ do: 'read', text }) : blocksFrom({ html, text });
    if (answer.error) return toast(this.say('paste-wrong'));
    if (answer.blocks.length) this.insert(answer.blocks.map(withoutIds), at);
    if (answer.left) toast(this.say('pictures-left-out'));
    if (answer.without_css) toast(this.say('css-left-out'));
  }

  /** Something with a form of its own was pasted in a text. Nobody writes there until it's on the page. When it can't be, the page
   * is as it was, and the words are kept. */
  pasteInText({ id, from, to, html, text }) {
    const { blocks, left } = blocksFrom({ html, text });
    const beside = () => this.beside(`pasted ${crypto.randomUUID()}`, { title: 'pasted-title', text: 'pasted-text', words: text || blocks.map((block) => this.catalog.excerpt(block)).join('\n\n') });
    if (!blocks.length) {
      if (this.book.find(id)) this.write(id, from);
    } else if (!this.book.find(id)) beside();
    else {
      // Words that wait there are what somebody sees, and pastes into.
      const key = `words ${id}`;
      const { held } = this.waiting.get(key) ?? {};
      const { edits, id: last, at } = pasteEdits(this.book, { id, from, to, held }, blocks, (type, place) => this.placeFor(type, place));
      if (this.book.edit(edits, { about: [id, last], by: 'paste', isQuiet: true })) {
        // They go on waiting when nothing was done to them.
        if (edits.some(({ block }) => block === id)) this.waiting.drop(key);
        this.choose(last, 'new');
        this.frame.focus();
        if (at !== null) this.write(last, at);
      } else {
        this.write(id, from);
        toast(this.say('not-possible'));
        beside();
      }
    }
    if (left) toast(this.say('pictures-left-out'));
  }

  /** Pictures from the device, one after the other, so that they stand as they were chosen. What was dropped on nothing that takes
   * a picture comes where something new goes. */
  async bringPictures(files, at) {
    let place = at ?? this.placeToAdd();
    for (const file of files) {
      await this.library.upload(file, { then: (props, pictures) => {
        const ids = this.insert([this.catalog.fresh('core/picture', props)], place, { pictures });
        if (ids) place = { after: ids.find((id) => this.book.find(id).type === 'core/picture') };
        return Boolean(ids);
      } });
    }
  }

  /** Files are only for the page. Beside it they do nothing, and above all the browser doesn't open them instead of the page. */
  listenToFiles() {
    const isOnStart = (event) => Boolean(event.target.closest?.('[data-start]'));
    // While an icon is chosen, files are icons: see `icons.js`.
    const isForPage = ({ dataTransfer }) => dataTransfer?.types.includes('Files') && !this.icons.open;
    addEventListener('dragover', (event) => {
      if (!isForPage(event)) return;
      event.preventDefault();
      event.dataTransfer.dropEffect = isOnStart(event) ? 'copy' : 'none';
    });
    addEventListener('drop', (event) => {
      if (!isForPage(event)) return;
      event.preventDefault();
      if (isOnStart(event)) this.bringPictures([...event.dataTransfer.files], { end_of: null });
    });
  }

  // ---- What the frame says.

  hears() {
    return {
      chose: ({ id }) => this.choose(id, 'frame'),
      wrote: ({ id, text, marks, step, number }) => {
        this.heardLast = number;
        this.putWords({ id, text, marks }, { key: `write ${id} ${step}`, by: 'frame' });
      },
      writing: ({ id, isDone }) => {
        this.writing = id;
        this.isPicked = Boolean(isDone);
        this.toggleAttribute('data-writing', Boolean(id));
      },
      stray: (what) => this.strayed(what),
      stale: () => this.showPage(true),
      strip: ({ height }) => $('.build-told', this).style.setProperty('--strip', `${height}px`),
      joined: (what) => this.join(what),
      split: (what) => this.split(what),
      pasted: (what) => this.pasteInText(what),
      files: ({ files, at }) => this.bringPictures(files, at),
      link: ({ href }) => this.askFor('link', { value: href }, (address) => {
        this.frame.focus();
        this.frame.tell('link', { href: address });
      }),
      lifted: ({ id, width, x, y, isByKeys }) => {
        const element = this.book.find(id);
        if (!element) return;
        this.dragging.lifted({ id, type: element.type, element, width, x, y });
        this.carried = isByKeys ? { says: this.say('lifted', { name: this.catalog.nameOf(element) }) } : null;
      },
      moved: (at) => this.dragging.moved(at),
      visited: (at) => this.dragging.visited(at),
      place: ({ at }) => this.carried && at && this.announcePlace(at),
      dropped: ({ at }) => this.dragging.dropped({ at }),
      do: ({ what, id }) => this.act(what, id),
      add: ({ at, x, y, isByKeys }) => {
        this.isByKeys = isByKeys;
        this.openAdder(at, this.frame.outside({ x, y }));
      },
      open: () => this.openPanel(),
      key: (event) => this.key(event),
    };
  }

  /** Enter in a text, or several paragraphs that were pasted: what is new goes on in elements of its own. They're there already,
   * and somebody writes in the last one. When it can't be, the page is as it was, and what was pasted is kept. */
  split({ from, after, blocks, gone, words, number }) {
    this.heardLast = number;
    const news = [...blocks].reverse().map(({ text, marks, ...block }) => ({ do: 'insert', block: { ...block, props: { text, ...(marks.length && { marks }) } }, at: { after } }));
    const edits = [...(from ? [{ do: 'replace_text', block: from.id, text: from.text, marks: from.marks }] : []), ...news, ...gone.map((block) => ({ do: 'remove', block }))];
    if (this.book.edit(edits, { about: [from?.id ?? after], by: 'split', isQuiet: true })) {
      if (from) this.waiting.drop(`words ${from.id}`);
      this.choose(blocks.at(-1).id, 'frame');
      return;
    }
    this.showPage(true);
    this.choose(from?.id ?? null, 'words');
    if (from) this.write(from.id, from.text.length);
    toast(this.say('not-possible'));
    // Somebody else took the text away in the same moment. What is said about it already has all but the last of it.
    if (from && !this.book.find(from.id)) this.beside(`words ${from.id}`, { title: 'taken-title', text: 'taken-text', words: [from, ...blocks].map((one) => one.text).filter(Boolean).join('\n\n') });
    else if (words) this.beside(`pasted ${number}`, { title: 'pasted-title', text: 'pasted-text', words });
  }

  /** Two texts are one. */
  join({ keep: { id, text, marks }, gone, number }) {
    this.heardLast = number;
    const edits = [{ do: 'replace_text', block: id, text, marks }, { do: 'remove', block: gone }];
    if (this.book.edit(edits, { about: [gone, id], by: 'join', isQuiet: true })) {
      this.waiting.drop(`words ${id}`);
      this.waiting.drop(`words ${gone}`);
      this.choose(id, 'frame');
      return;
    }
    this.showPage(true);
    this.write(gone, 0);
    toast(this.say('not-possible'));
  }

  /** Where something that is carried with the keyboard would land. */
  announcePlace(at) {
    const [[where, id]] = Object.entries(at);
    const element = id && this.book.find(id);
    const name = element ? [this.catalog.nameOf(element), this.catalog.excerpt(element)].filter(Boolean).join(': ') : this.say('canvas');
    // What can be done with it comes along with the first place, or only the last of the two would be read.
    this.announceText([this.carried.says, this.say(where === 'before' ? 'lands-before' : 'lands-in', { name })].filter(Boolean).join(' '));
    this.carried.says = null;
  }

  openAdder(at, { clientX, clientY }) {
    this.addAt = at;
    const holder = this.holderOf(at);
    this.more.begin();
    this.more.only(holder && this.book.find(holder).type, [holder, ...(holder ? this.book.above(holder) : [])].some((id) => id && this.book.find(id).type === 'core/entries'), holder);
    const { adder } = this;
    this.isAdded = false;
    adder.showPopover();
    const { offsetWidth: width, offsetHeight: height } = adder;
    adder.style.left = `${Math.max(12, Math.min(clientX - width / 2, innerWidth - width - 12))}px`;
    adder.style.top = `${clientY + height + 12 < innerHeight ? clientY + 8 : Math.max(12, Math.min(clientY - height - 40, innerHeight - height - 12))}px`;
    if (matchMedia('(pointer: fine)').matches) this.more.search.focus();
  }

  /** A key that isn't for a text. Whether it did something. */
  key({ key, shiftKey, altKey, mod, isAgain }) {
    const { chosen, book } = this;
    if (this.dragging.now) {
      if (key === 'Escape') this.dragging.cancel();
      return true;
    }
    // Only what somebody chose themselves, and once for each press.
    const remove = () => (this.isPicked ? isAgain || this.act('remove') : this.chosen && this.announce('choose-first'));
    const acts = mod ? {
      z: () => this.turn(shiftKey ? 'redo' : 'undo'), y: () => this.turn('redo'), d: () => this.act('copy'), c: () => this.copyText(false), x: () => this.copyText(true),
      v: () => (shiftKey ? this.lookLike() : this.pasteText()), s: () => this.flush().then((isSaved) => isSaved && this.announce('saved')), e: () => this.openCode(!this.code.isOpen), ']': () => this.act('point-in'), '[': () => this.act('point-out'), k: () => this.findToAdd(), '/': () => this.findToAdd(),
    } : {
      Escape: () => (chosen ? this.choose(book.ownerOf(chosen), 'keys') : null),
      Enter: () => this.act('write'), Delete: remove, Backspace: remove,
      ArrowUp: () => (altKey ? this.act('up') : this.go(-1)), ArrowDown: () => (altKey ? this.act('down') : this.go(1)),
      ArrowLeft: () => (altKey ? this.act('leave') : chosen && book.ownerOf(chosen) && this.choose(book.ownerOf(chosen), 'keys')),
      ArrowRight: () => (altKey ? this.act('enter') : book.inside(chosen)[0] && this.choose(book.inside(chosen)[0].id, 'keys')),
    };
    const act = acts[mod ? key.toLowerCase() : key];
    act?.();
    return Boolean(act);
  }

  /** The next or the one before, in the order of the page. */
  go(by) {
    const ids = [...this.tree.seen()].map(([{ id }]) => id);
    const at = ids.indexOf(this.chosen);
    const next = ids[at < 0 ? (by > 0 ? 0 : ids.length - 1) : at + by];
    if (next) this.choose(next, 'keys');
  }

  /** What somebody can do right now, for whoever would rather write it than look for it. */
  commands() {
    const { say, chosen, book, catalog, design } = this;
    const element = book.find(chosen);
    const mod = (key) => (isMac ? `⌘${key}` : `Ctrl ${key}`);
    const press = (selector) => () => $(selector, this).click();
    // What is done to an element is seen on the page, and the next key is for it there.
    const act = (what) => () => { this.act(what, chosen); this.toPage(); };
    return [
      ...(element ? [
        { label: say('rename'), icon: PENCIL, keys: 'F2', run: () => { this.showSide('tree'); this.tree.rename(chosen); } },
        { label: say(catalog.hiddenOn(element).length ? 'show' : 'hide'), icon: catalog.hiddenOn(element).length ? EYE : CLOSED, run: () => { this.hide(chosen, !catalog.hiddenOn(element).length); this.toPage(); } },
        { label: say('copy'), icon: use('album'), keys: mod('D'), run: act('copy') },
        { label: say('up'), icon: use('up'), run: act('up') }, { label: say('down'), icon: use('lower'), run: act('down') },
        ...this.kinds.for(chosen).filter((kind) => kind !== this.kinds.of(chosen)).map((kind) => ({ label: `${say('kind')}: ${say(`kind-${kind}`)}`, icon: PENCIL, run: () => { this.become(chosen, kind); this.toPage(); } })),
        ...(this.kinds.pointIn(chosen) ? [{ label: say('point-in'), icon: use('indent'), keys: mod(']'), run: act('point-in') }] : []),
        ...(this.kinds.pointOut(chosen) ? [{ label: say('point-out'), icon: use('outdent'), keys: mod('['), run: act('point-out') }] : []),
        { label: say('look-copy'), icon: use('album'), keys: mod('C'), run: () => this.copyText(false) },
        { label: say('look-paste'), icon: use('album'), keys: isMac ? '⇧⌘V' : 'Ctrl Shift V', run: () => this.lookLike() },
        { label: say('remove'), icon: use('trash'), run: act('remove') },
      ] : []),
      ...(book.undoes ? [{ label: say('undo'), icon: use('undo'), keys: mod('Z'), run: () => this.turn('undo') }] : []),
      ...(book.redoes ? [{ label: say('redo'), icon: use('redo'), keys: isMac ? '⇧⌘Z' : 'Ctrl Y', run: () => this.turn('redo') }] : []),
      ...catalog.widths.map(({ name, label }) => ({ label: say('show-on', { width: label }), icon: use(`on-${name}`), run: () => this.lookAs(name) })),
      { label: say('turn-round'), icon: use('turn'), run: () => this.turnRound() },
      { label: say('code'), icon: use('code'), keys: mod('E'), run: () => this.showCode() },
      ...(this.css ? [
        ...(element && element.type !== 'core/css' ? [{ label: say('css-element'), icon: use('code'), run: () => this.showCss('element') }] : []),
        { label: say('css-page'), icon: use('code'), run: () => this.showCss('page') },
        ...(design.may('change_site_css') ? [{ label: say('css-site'), icon: use('code'), run: () => this.showCss('site') }] : []),
      ] : []),
      { label: say('tree'), icon: use('list'), run: () => { this.showSide('tree'); this.tree.focus(); } },
      ...(design.mayChange ? [{ label: say('design-change'), icon: use('design'), run: () => { this.showSide('design'); $('#build-tab-design', this).focus(); } }] : []),
      { label: say('preview'), icon: EYE, run: press('[data-preview]') },
      { label: say('page-details'), icon: use('settings'), run: () => this.openPage() },
      { label: say('history'), icon: use('log'), run: press('[data-history]') },
      ...($('[data-do="publish"]:not([disabled])', this) ? [{ label: $('[data-do="publish"] .is-long', this).textContent, icon: use('upload'), run: () => this.publish() }] : []),
    ];
  }

  /** Ask somebody something. Gives the name that they wrote, true when there's none to write, or null when they changed their mind. */
  question({ title, text = '', name, yes, most, isDanger = false }) {
    const dialog = $('#build-question', this);
    const [field, input] = [$('.field', dialog), $('input', dialog)];
    $('h2', dialog).textContent = title;
    $('p', dialog).textContent = text;
    $('p', dialog).hidden = !text;
    field.hidden = name === undefined;
    input.disabled = name === undefined;
    input.value = name ?? '';
    if (most) input.maxLength = most;
    const button = $('[data-yes]', dialog);
    button.textContent = yes;
    button.className = `button ${isDanger ? 'button-danger' : 'button-solid'}`;
    return new Promise((answered) => {
      let answer = null;
      $('form', dialog).onsubmit = () => { answer = name === undefined ? true : input.value.trim() || null; };
      dialog.addEventListener('close', () => answered(answer), { once: true });
      dialog.showModal();
      if (name !== undefined) input.select();
    });
  }

  findToAdd() {
    this.showSide('add');
    this.add.search.focus();
    this.add.search.select();
  }

  /** The keyboard goes on at the page, and on a phone the page is seen. */
  toPage() {
    if (isSmall()) this.sheet(null);
    this.frame.focus();
  }

  // ---- Buttons, keys, and leaving.

  listen() {
    document.addEventListener('keydown', (event) => {
      const { target, key, shiftKey, altKey } = event;
      if (event.defaultPrevented || document.querySelector('dialog[open]')) return;
      const mod = isMac ? event.metaKey : event.ctrlKey;
      const isField = target.isContentEditable || target.matches?.('input:not([type="checkbox"], [type="color"]), textarea, select');
      const isCode = target.closest?.('.build-code');
      const letter = key.toLowerCase();
      // In a field, its own keys come first. In the code, undo is that of the page as soon as the code is whole: both are the same.
      if (isField && !(mod && (['s', 'e', 'k', '/'].includes(letter) || (isCode && ['z', 'y'].includes(letter))))) return;
      if (!mod && target.closest?.('button, a, [role="tab"], [popover]') && key !== 'Escape' && !['Delete', 'Backspace'].includes(key)) return;
      if (this.adder.matches(':popover-open')) return;
      if (this.key({ key, shiftKey, altKey, mod, isAgain: event.repeat })) event.preventDefault();
    });
    for (const button of $$('[data-do]', this)) {
      button.addEventListener('click', () => ({
        undo: () => this.turn('undo'), redo: () => this.turn('redo'), code: () => this.openCode(!this.code.isOpen), publish: () => this.publish(), missing: () => this.showMissing(), marks: () => this.openPage(), page: () => this.openPage(), 'turn-round': () => this.turnRound(),
      })[button.dataset.do]());
    }
    for (const button of $$('[data-css]', this)) button.addEventListener('click', () => this.showCss(button.dataset.css));
    for (const button of $$('[data-sheet-for]', this)) button.addEventListener('click', () => this.sheet(button.dataset.sheetFor));
    for (const button of $$('[data-close-sheet]', this)) button.addEventListener('click', () => (isSmall() ? this.sheet(null) : this.openBeside(null)));
    // These come and go with what the site says. Without this, they are plain buttons of a form.
    this.addEventListener('click', (event) => {
      const button = event.target.closest('[data-front-page]');
      if (!button) return;
      event.preventDefault();
      this.chooseFront(button.dataset.frontPage || null);
    });
    for (const tab of $$('.build-left [role="tab"]', this)) {
      tab.addEventListener('click', () => this.tab(tab.dataset.tab));
      tab.addEventListener('keydown', ({ key }) => {
        if (!['ArrowLeft', 'ArrowRight'].includes(key)) return;
        const all = $$('.build-left [role="tab"]', this);
        const by = (key === 'ArrowRight') === (getComputedStyle(tab).direction === 'rtl') ? -1 : 1;
        const other = all[(all.indexOf(tab) + by + all.length) % all.length];
        this.tab(other.dataset.tab);
        other.focus();
      });
    }
    for (const input of $$('[name="width"]', this)) {
      input.addEventListener('change', () => this.lookAs(input.value));
    }
    for (const button of $$('[data-look-as]', this)) button.addEventListener('click', () => this.lookAs(button.dataset.lookAs));
    this.adder.addEventListener('toggle', ({ newState }) => {
      if (newState !== 'closed' || this.isAdded || !this.isByKeys) return;
      this.isByKeys = false;
      this.frame.focus();
    });
    // Whoever closes the window in the middle of a field has it told first.
    addEventListener('beforeunload', () => this.contains(document.activeElement) && 'late' in document.activeElement.dataset && document.activeElement.blur(), { capture: true });
    this.headline.addEventListener('input', () => {
      this.share();
      this.showPage(false);
      this.saver.changed();
    });
    const address = $('#build-address', this);
    this.leads = new Leads($('input', address), this.say('leads-list'));
    $('input', address).after(...this.leads.under);
    $('form', address).addEventListener('submit', (event) => {
      event.preventDefault();
      this.answer($('input', address).value);
    });
    $('[data-unlink]', address).addEventListener('click', () => this.answer(null));
    this.leaving = new Leaving(this.saver, {
      isDone: () => this.saver.isSaved(),
      leave: async (go) => {
        if (await this.flush()) go();
        else (this.querySelector('.build-panel [aria-invalid="true"]') ?? $('[data-notices]', this)).focus();
      },
    });
    if (isMac) for (const [name, key] of [['mod', '⌘'], ['alt', '⌥']]) for (const place of $$(`[data-${name}]`, this)) place.textContent = key;
    this.listenToFiles();
  }

  /** What others do. */
  heard({ name, entry, picture, design, front_page: isFrontPage, version, action, by, why }) {
    if (name === 'end' && why === 'signed_out') return this.saver.stop('signed-out');
    if (isFrontPage) return refresh();
    if (design !== undefined) return design > this.design.stored.version && this.design.read();
    // Nobody knows what was missed meanwhile.
    if (name !== 'news') {
      this.design.read();
      refresh();
      this.marks.want();
    }
    if (name !== 'news' || picture) return this.saver.pull();
    if (entry !== this.saver.id) return;
    if (by?.name) this.names[by.user] = by.name;
    const isMe = by?.kind === 'user' && by.user === this.me;
    // This page did it, and knows, also when a tool did it here.
    if (action === 'edit' && this.saver.made.has(version)) return;
    if (!isMe) this.announce('heard-change', { name: this.whoIs(by) });
    if (!['edit', 'keep'].includes(action)) {
      this.saver.made.clear();
      refresh();
    }
    this.marks.want();
    this.saver.pull();
  }

  /** What to call whoever did something: a person, or the tool that they used. */
  whoIs(by) {
    const tool = by?.kind !== 'user' && by?.tool;
    return (tool && (this.names[tool] ?? tool)) || this.names[by?.user] || by?.name || this.say('overwritten-someone');
  }

  // ---- Saving and publishing.

  save(ask, entry) {
    const model = modelFor(ask);
    this.entry = entryFrom(entry, model);
    this.saver = new Saver({
      entry, me: this.me, model,
      now: () => this.details.filled({ ...this.entry, title: this.headline.title, page: this.book.page }),
      arrived: (next, stored) => {
        this.entry = next;
        this.library.learn(stored.pictures);
        const isDifferent = this.icons.learn(stored.icons);
        this.headline.show(next.title);
        this.details.show(next);
        this.share();
        this.book.arrived(next.page, stored.pictures);
        // An icon can have another drawing on a page that says the same.
        if (isDifferent) this.show(false, 'site');
        return this.frame.whenShown();
      },
      isBusy: () => Boolean(this.dragging.now),
      told: (state) => this.told(state),
      stranded: (words, letGo) => this.stranded(words, letGo),
      overwrote: (...clash) => this.overwrote(...clash),
      parted: (what) => this.parted(what),
      refused: (part, error) => this.details.refused(part, error),
      isWithoutLost: async () => false,
      aside: {
        waiting: this.waiting,
        get isEmpty() { return this.waiting.isEmpty; },
        holds: () => this.waiting.holds(),
        keep: () => this.waiting.keep().map((kept) => (kept.kind === 'code' ? this.code.kept() : kept)),
        bring: (all) => this.bringAside(all),
      },
    });
  }

  /** Save all of it now. What is carried is let go first, where it was. Whether that worked. */
  async flush() {
    await this.dragging.stop();
    return this.saver.flush();
  }

  /** What others see where somebody shares the page. */
  share() {
    const { search_picture: own, main_picture: main, stays } = this.details.filled(this.entry).fields;
    if ('part' in this.dataset) this.frame.tell('stays', { stays: Boolean(stays) });
    const picture = own?.picture ?? main?.picture;
    this.details.share(this.headline.value, picture ? this.library.shotOf(picture) : null, this.heading);
  }

  /** What is said about saving. Only here is anything called saved. */
  told(state) {
    const place = $('[data-save]', this);
    const [title, text, ...ways] = PROBLEMS[state] ?? [];
    const { onScreen } = this.waiting;
    const says = title ? (state === 'offline' ? title : 'not-saved') : state === 'saved' && onScreen ? (onScreen === 'short' ? 'saving' : 'not-all-saved') : state;
    place.textContent = this.say(says);
    place.dataset.save = title ? state : says;
    const problem = $('[data-problem-saving]', this);
    if (state !== 'saving') problem.hidden = !title;
    if (title) {
      const { isKept } = this.saver;
      const about = `${state} ${isKept}`;
      if (problem.dataset.about !== about) {
        Object.assign(problem.dataset, { state, about });
        $('b', problem).textContent = this.say(title);
        $('p', problem).textContent = this.say(isKept || ['gone', 'may-not'].includes(state) ? text : 'offline-unkept');
        $('.buttons', problem).replaceChildren(...ways.map((way) => this.way(way)));
      }
      return;
    }
    if (state !== 'saved') return;
    const { version, entry } = this.saver;
    this.marks?.settled(version);
    this.leaving?.sayVersion();
    this.details.saved(entry);
    const { status, unpublished_changes: isChanged } = entry;
    const button = $('[data-do="publish"]', this);
    if (!button) return;
    const isLive = status === 'publish';
    button.disabled = isLive && !isChanged;
    reword($('.is-long', button), this.say(isLive ? 'publish-changes' : 'publish'));
  }

  /** What can be done about a problem. A window where somebody signs in says so to this one, which goes on by itself. */
  way(name) {
    if (name === 'sign-in-again') return make('a', { className: 'button button-solid button-small', href: '/dashboard/sign-in', target: '_blank', rel: 'opener' }, this.say(name));
    const button = make('button', { type: 'button', className: 'button button-line button-small' }, this.say(name));
    button.addEventListener('click', () => this.saver.again());
    return button;
  }

  /** Somebody else had changed the same thing. What they wrote is shown, and it's in the history. `page` is as it was before: what
   * was taken away can be put back from there. */
  overwrote({ theirs, by, what, block }, page, read) {
    const isMine = by?.kind === 'user' && by.user === this.me;
    const isWords = what === undefined || what === 'text';
    const name = this.whoIs(by);
    const title = this.say(isWords ? 'overwritten-title' : isMine ? 'overwritten-choice-own' : 'overwritten-choice');
    const text = isWords ? this.say(isMine ? 'overwritten-own' : by?.kind === 'user' ? 'overwritten-text' : 'overwritten-ai', { name }) : this.say(isMine ? 'overwritten-choice-own-text' : 'overwritten-choice-text', { name });
    const { notice, close } = this.quoted(title, text, this.catalog.said({ what, theirs, type: this.book.find(block)?.type }, this.panel) || this.say(theirs === null && isWords ? 'overwritten-removed' : 'value-empty'), read);
    if (typeof theirs?.text === 'string' && block && !this.book.find(block) && [...elementsOf(page.root)].some(({ id }) => id === block)) {
      const back = make('button', { type: 'button', className: 'button button-line button-small' }, this.say('put-back'));
      back.addEventListener('click', () => this.putBack(null, { from: page, ids: [block], words: theirs.text, marks: theirs.marks ?? [], written: theirs.text }) && close());
      $('button', notice).before(back);
    }
    return () => notice.remove();
  }

  /** Something that isn't on the page, to read. `read` hears that somebody has. */
  quoted(title, text, words, read) {
    const notice = $('template[data-clash]', this).content.firstElementChild.cloneNode(true);
    const close = () => {
      notice.remove();
      read();
    };
    for (const [part, says] of [['b', title], ['p', text], ['blockquote', words]]) $(part, notice).textContent = says;
    $('button', notice).addEventListener('click', close);
    $('[data-notices]', this).append(notice);
    return { notice, close };
  }

  /** Words that are kept in this browser, and can't be put on the page by themselves. */
  stranded(words, letGo) {
    this.quoted(this.say('stranded-title'), this.say('stranded-text'), words, letGo);
  }

  async publish() {
    this.frame.tell('stop');
    const news = 'part' in this.dataset ? await this.beforePublishing() : [];
    if ((news.length || this.book.reminders.length || this.waiting.told.length) && !(await this.remind(news))) return;
    if (!(await this.flush())) return;
    const button = $('[data-do="publish"]', this);
    button.setAttribute('aria-busy', 'true');
    const { ok, status, json } = await api('POST', `/entries/${this.saver.id}/publish`, { version: this.saver.version });
    button.removeAttribute('aria-busy');
    if (!ok) {
      const why = this.whyNot(status, json?.error);
      toast(why);
      if (json?.error.code === 'needs_title') this.headline.refused(why);
      // The front page has its own address too, and nobody sees it until there's something wrong with it.
      if (json?.error.code === 'taken') {
        this.taken = this.details.at('slug')?.now();
        this.details.refused('slug', json.error);
      }
      this.saver.pull();
      return;
    }
    this.letGoOfTaken();
    this.saver.made.add(json.version);
    this.saver.pull();
    refresh();
    toast(this.say('published'));
  }

  /** The address that something else had isn't what this page asks for any more, or is free by now. */
  letGoOfTaken() {
    if (this.taken === undefined) return;
    this.taken = undefined;
    this.details.refused('slug', null);
  }

  /** Make this page the front page, or the newest posts. It counts at once, and isn't a part of what is saved. Visitors get a page
   * that isn't published when it is. */
  async chooseFront(page) {
    const { ok, json } = await api('GET', '/front-page');
    const chosen = ok && (await api('POST', '/front-page', { version: json.version, page }));
    const isSeen = chosen?.ok && chosen.json.languages.some((one) => one.page?.id === page);
    if (chosen?.ok) toast(this.say(!page ? 'one-front-posts' : isSeen ? 'one-front-page' : 'one-front-waits'));
    else toast(this.say('not-possible'));
    await refresh();
    // The button can be gone by now.
    if (document.activeElement === document.body) $('[data-notices]', this).focus({ preventScroll: true });
  }

  /** Why the site didn't publish it, and what to do about it. */
  whyNot(status, { code, free, fields, plugins } = {}) {
    if (plugins?.length) return plugins.map(({ name, why }) => this.say(why ? 'publish-says-no' : 'publish-silent', { plugin: name, why })).join(' ');
    if (code === 'taken') return this.say(free ? 'address-taken' : 'address-taken-now', { free });
    if (code === 'fields') return fields.map(({ label, message }) => this.say(message === 'is required' ? 'field-missing' : 'field-wrong', { field: label })).join(' ');
    const reasons = {
      needs_title: 'part' in this.dataset ? 'needs-title-part' : 'needs-title', above_unpublished: 'above-unpublished', in_trash: 'in-trash-first', overtaken: 'publish-again', read_again: 'publish-again', busy: 'publish-again',
      refused: 'refused-text', signed_out: 'signed-out-here', other_person: 'other-person-text', not_found: 'gone-text', too_much: 'publish-wait', disk_full: 'disk-full-text', invalid: 'not-possible',
    };
    return this.say(reasons[code] ?? (status ? 'publish-failed' : 'publish-offline'));
  }

  /** What happens to the site when this template is published, as the site says it: `[{ title, text }]`. */
  async beforePublishing() {
    try {
      const answer = await fetch(`/dashboard/templates/${this.saver.id}/before`, { headers: { accept: 'application/json', ...asMe() } });
      return answer.ok ? (await answer.json()).says : [];
    } catch {
      // Publishing says what is wrong, if anything is.
      return [];
    }
  }

  /** What stands on the page without a word from whoever makes it, or what people who listen to it would miss. */
  countReminders() {
    const { reminders } = this.book;
    const kind = reminders.length && reminders.every(({ lacks }) => lacks === 'words') ? 'examples' : 'missing';
    return reminders.length === 1 ? this.say(`${kind}-one`) : this.say(`${kind}-many`, { count: reminders.length });
  }

  /** What to know once more before everybody sees it: `news` about the site, what is only an example, and what people who listen to
   * the page would miss. It never stops anybody. */
  remind(news = []) {
    const dialog = $('#build-reminder', this);
    const examples = this.book.reminders.filter(({ lacks }) => lacks === 'words');
    const reminders = this.book.reminders.filter(({ lacks }) => lacks !== 'words');
    const { told } = this.waiting;
    const first = told.length ? 'not-with' : news.length ? null : examples.length ? 'examples' : 'missing';
    const title = $('h2', dialog);
    title.textContent = told.length ? this.say('not-with') : news.length ? news[0].title : this.countReminders();
    const text = $('#build-reminder-text', dialog);
    text.textContent = first ? this.say(`${first}-text`) : news[0].text;
    const list = $('ul', dialog);
    /** Nothing is done "anyway" when there's nothing that speaks against it. */
    const go = $('[data-go]', dialog);
    const label = () => {
      go.textContent = this.say(told.length || this.book.reminders.length ? 'publish-without' : 'publish');
    };
    label();
    /** What comes after the first says what it is. */
    const about = (kind, all) => (all.length && kind !== first ? [make('li', { className: 'build-reminders-about' }, this.say(`${kind}-text`))] : []);
    return new Promise((answered) => {
      let isGoing = false;
      const left = told.map(({ title, text, acts, notice }) => {
        const button = make('button', { type: 'button', className: 'button button-line button-small' }, this.say('waiting-show'));
        button.addEventListener('click', () => {
          dialog.close();
          const show = acts.find(({ label }) => label === 'waiting-show');
          if (show) show.run();
          else notice.querySelector('textarea:not([hidden]), button')?.focus();
        });
        return make('li', {}, make('span', {}, make('b', {}, title), ' ', text), button);
      });
      const texts = examples.map(({ element, text: words }) => {
        const show = make('button', { type: 'button', className: 'button button-line button-small' }, this.say('examples-write'));
        show.addEventListener('click', () => {
          dialog.close();
          this.showMissing(element);
          if (!isSmall()) this.frame.tell('write', { id: element });
        });
        const keep = make('button', { type: 'button', className: 'button button-quiet button-small' }, this.say('examples-right'));
        keep.addEventListener('click', () => {
          this.book.edit([{ do: 'set_style', block: element, style: { example: null } }], { about: [element], by: 'panel' });
          const next = row.nextElementSibling ?? row.previousElementSibling;
          row.remove();
          if (first === 'examples') {
            const isLeft = this.book.reminders.length > 0;
            title.textContent = isLeft ? this.countReminders() : this.say('examples-none');
            text.hidden = !isLeft;
          }
          label();
          (next?.querySelector('button') ?? go).focus();
          this.announce('examples-kept');
        });
        const row = make('li', { className: 'is-example' }, make('q', {}, words), make('span', { className: 'buttons' }, show, keep));
        return row;
      });
      text.hidden = false;
      const more = news.slice(told.length ? 0 : 1).map(({ title, text }) => make('li', {}, make('span', {}, make('b', {}, title), ' ', text)));
      list.replaceChildren(...left, ...more, ...about('examples', examples), ...texts, ...about('missing', reminders), ...reminders.map(({ element, lacks }) => {
        const found = this.book.find(element);
        const button = make('button', { type: 'button', className: 'button button-line button-small' }, this.say(lacks === 'name' ? 'give-name' : 'describe'));
        button.addEventListener('click', () => {
          dialog.close();
          this.showMissing(element);
        });
        const shot = found.props?.picture && this.library.shotOf(found.props.picture);
        return make('li', {}, make('span', { className: 'build-picture' }, shot || ''), make('span', {}, make('b', {}, this.catalog.label(found.type)), ' ', this.say(`lacks-${lacks}`)), button);
      }));
      go.onclick = () => {
        isGoing = true;
        dialog.close();
      };
      dialog.addEventListener('close', () => answered(isGoing), { once: true });
      dialog.showModal();
    });
  }

  /** Go to what lacks something: the next one, when somebody asks again. */
  showMissing(id) {
    const all = this.book.reminders.map(({ element }) => element);
    const to = id ?? all[(all.indexOf(this.chosen) + 1) % all.length];
    this.choose(to, 'missing');
    if (isSmall() && this.dataset.sheet !== 'panel') this.sheet('panel');
    this.panel.remind();
  }
}

function* elementsOf(elements) {
  for (const element of elements) {
    yield element;
    yield* elementsOf(element.slots?.default ?? []);
  }
}

/** Something that is put on the page once more is another one. */
const withoutIds = ({ id, slots, ...element }) => ({ ...element, ...(slots && { slots: Object.fromEntries(Object.entries(slots).map(([name, inside]) => [name, inside.map(withoutIds)])) }) });

customElements.define('c-builder', Builder);
