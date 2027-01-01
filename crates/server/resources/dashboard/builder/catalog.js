// What a page can be made of, as the core says it: every element with its settings and its look, and what they're called.

const PAGE = null;
const UNKNOWN = 'M4.500 4.500h15v15h-15ZM9.500 9.500a2.500 2.500 0 1 1 3.500 2.300c-.7.300-1 .8-1 1.700M12 16.500h.01';

export class Catalog {
  /** `hints` is what stands in an empty text, by the type of the element. `design` is that of the site, with its values and named
   * styles, `own` are the icons of the site's own, and `says` has the words of the code that aren't about any element. `menus` are
   * those of the site: what each is called in a page, and for people. */
  constructor({ elements, styles, motion, ...more }, { hints, design, own, says, menus = [], types = [] }) {
    Object.assign(this, more, { elements, design, own, hints, says });
    /** The places that have a menu, and every menu of the site, to choose from. */
    this.menus = menus.map(([value, label]) => ({ value, label }));
    /** The types of the site, each with the fields that can be shown by themselves, and those that a list can choose by. */
    this.types = types;
    this.kinds = new Map(elements.map((kind) => [kind.type, kind]));
    this.styles = new Map(styles.map((group) => [group.name, group]));
    /** Everything that can be said about how something moves, by its name. */
    this.motion = new Map(motion.map((property) => [property.name, property]));
  }

  get tokens() {
    return this.design.now.tokens;
  }

  /** Whether whoever works here may write CSS. */
  get mayWriteCss() {
    return this.design.may('write_css');
  }

  /** What one of the site's own fonts is called, by its short name. */
  fontName(short) {
    return this.design.now.fonts.find(({ font }) => font === short)?.name;
  }

  /** The named styles for one kind of element, each with its short name. */
  namedFor(type) {
    return Object.entries(this.design.now.styles).filter(([, style]) => style.for === type);
  }

  kind(type) {
    return this.kinds.get(type);
  }

  /** What can be said about how this kind of element moves. */
  motionOf(kind) {
    return (kind?.motion ?? []).map((name) => this.motion.get(name));
  }

  label(type) {
    return this.kind(type)?.label ?? type.split('/').pop();
  }

  /** What somebody calls an element, or else its kind. */
  nameOf({ type, style }) {
    return style?.called ?? this.label(type);
  }

  /** What an icon is called, a built-in one or one of the site's own. */
  iconName(value) {
    return this.icons.find(({ name }) => name === value)?.label ?? this.own.nameOf(value) ?? '';
  }

  iconOf(type) {
    return this.kind(type)?.icon ?? UNKNOWN;
  }

  /** The names of the widths that an element isn't seen on. */
  hiddenOn({ style = {} }) {
    let isHidden = false;
    return this.widths.map(({ name }) => name).filter((name) => {
      isHidden = style[name]?.hidden ?? isHidden;
      return isHidden;
    });
  }

  /** What the frame has to know of each kind. */
  forFrame() {
    return Object.fromEntries(this.elements.map(({ type, label, holds, only_in: onlyIn, alone, from }) => {
      // Where the text of one from a plugin stands on the page is known to nobody but the plugin. It's written in the panel.
      const text = from ? undefined : this.textOf(type);
      return [type, { label, holds, only_in: onlyIn, alone, ...(text && { text: text.type === 'rich_text' ? 'rich' : 'plain', hint: this.hints[type.slice(5)] ?? '' }) }];
    }));
  }

  /** The setting with the text that is written right on the page. */
  textOf(type) {
    return this.kind(type)?.settings.find(({ name, type: is }) => name === 'text' && ['rich_text', 'text'].includes(is));
  }

  /** Whether an element of `type` can be in one of type `holder`, which is null for the page itself. */
  takes(holder, type) {
    const { only_in: onlyIn, alone } = this.kind(type) ?? {};
    if (holder === PAGE) return !onlyIn;
    if (alone) return false;
    const { holds } = this.kind(holder) ?? {};
    if (onlyIn && !onlyIn.includes(holder)) return false;
    return holds === 'anything' || Boolean(holds?.includes(type));
  }

  /** What to choose before an element can be there at all, such as the picture. */
  needs(type) {
    const setting = this.kind(type)?.settings.find(({ required, type: is }) => required && ['image', 'video'].includes(is));
    return setting && { name: setting.name, type: setting.type };
  }

  /** A new one, ready to be written in: nobody has to take away an example first. */
  fresh(type, props = {}) {
    const inside = (...elements) => ({ slots: { default: elements } });
    switch (type) {
      case 'core/heading': return { type, props: { level: 2, text: '', ...props } };
      case 'core/icon': return { type, props: { icon: 'star', ...props } };
      case 'core/grid': return { type, ...inside(this.fresh('core/container'), this.fresh('core/container')) };
      case 'core/list': return { type, ...inside(this.fresh('core/list-item')) };
      case 'core/accordion': return { type, props, ...inside(this.fresh('core/accordion-item'), this.fresh('core/accordion-item')) };
      case 'core/accordion-item': return { type, props: { text: '', ...props }, ...inside(this.fresh('core/paragraph')) };
      case 'core/counter': return { type, props: { number: 100, ...props } };
      case 'core/carousel': return { type, props, ...inside(...Array.from({ length: 3 }, () => this.fresh('core/container'))) };
      case 'core/quote': return { type, ...inside(this.fresh('core/paragraph')) };
      default: {
        // Whoever makes a plugin says how its elements begin.
        const { from, example: { given, ...example } = {} } = this.kind(type) ?? {};
        return from ? { type, ...example, props: { ...example.props, ...props } } : { type, props };
      }
    }
  }

  /** One with something in it, to show what it is. */
  example(type) {
    const { example: { given, ...example } = {} } = this.kind(type);
    return { type, ...example };
  }

  /** What somebody else had made of one part of an element, in words. `names` knows what the tokens are called. */
  said({ what = '', theirs, type }, names) {
    if (theirs === null || theirs === undefined || theirs === '') return '';
    if (typeof theirs === 'object') return theirs.text ?? this.excerpt(theirs);
    const [part, name] = [what.slice(0, what.indexOf(':')), what.slice(what.indexOf(':') + 1)];
    if (!['setting', 'style'].includes(part)) return String(theirs);
    if (part === 'style' && ['css', 'class'].includes(name)) return `${this.says(name)}: ${String(theirs).trim().replace(/\s+/g, ' ').slice(0, 120)}`;
    const [width, property] = name.includes('.') ? name.split('.') : ['base', name];
    const known = part === 'setting' ? this.kind(type)?.settings.find((one) => one.name === name)
      : width === 'motion' ? this.motion.get(property) : [...this.styles.values()].flatMap(({ properties }) => properties).find((one) => one.name === property);
    const choice = ({ menu: this.menus, entry_type: this.types }[known?.type] ?? known?.choices)?.find(({ value }) => value === theirs)?.label;
    const value = choice ?? (known?.type === 'icon' ? this.iconName(theirs) || names.say('menu-icon-gone') : null) ?? (typeof theirs === 'boolean' ? names.say(theirs ? 'value-yes' : 'value-no') : /^color\./.test(theirs) ? names.colorName(theirs) : /^[a-z]+\.[\w-]+$/.test(theirs) ? names.tokenName(theirs) : String(theirs));
    const where = ['base', 'motion'].includes(width) ? '' : ` (${names.widthName(width)})`;
    return known ? `${known.label}${where}: ${value}` : value;
  }

  /** What an element says, in a few words. */
  excerpt({ type, props = {}, slots, style }) {
    const from = style?.from?.text ?? style?.from?.picture;
    if (from) return this.wordsOf(from);

    const own = [props.text, props.caption, props.description, props.title, props.label].find((words) => typeof words === 'string' ? words.trim() : words?.text?.trim());
    const words = typeof own === 'string' ? own : own?.text;
    if (words) return words.trim().replace(/\s+/g, ' ').slice(0, 60);
    if (type === 'core/icon') return this.iconName(props.icon);
    for (const child of slots?.default ?? []) {
      const found = this.excerpt(child);
      if (found) return found;
    }
    return '';
  }
}
