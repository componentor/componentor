// Gradients in the panel: a few that people choose with colors and a direction, and the text of any other. What each means is the
// core's to say: here a fill is only taken apart as far as the fields can show it.
import { drawing } from './add.js';
import { color, make, newId, number, segments, select, whole } from './controls.js';

const SHADE = String.raw`(#[\da-f]{6,8}|color\.[\w-]+|transparent)(?:\/([\d.]+)%)?`;
const LINEAR = new RegExp(String.raw`^linear\(([\d.]+)deg, ${SHADE}, ${SHADE}\)$`);
const GLOW = new RegExp(String.raw`^radial\(([\d.]+)% [\d.]+% at ([\d.]+%) ([\d.]+%), ${SHADE}, transparent\)$`);
const PLAIN = new RegExp(`^${SHADE}$`);

/** The directions that a gradient can go in, each with an arrow. */
const WAYS = [[0, 'M12 19V5M6 11l6-6 6 6'], [90, 'M5 12h14M13 6l6 6-6 6'], [120, 'M6.500 8.500l11 7M12 17l5.500-1.500-1-5.500'], [180, 'M12 5v14M6 13l6 6 6-6']];
/** Where the middle of a glow can be. */
const PLACES = ['50% 0%', '0% 0%', '100% 0%', '50% 50%', '0% 100%', '50% 100%', '100% 100%'];
const SIZES = [40, 60, 90];

const shade = (name, part) => ({ color: name, part: part === undefined ? 100 : Number(part) });
const written = ({ color: name, part }) => (part >= 100 || name === 'transparent' ? name : `${name}/${part}%`);

/** What a fill is made of, when the fields can show all of it. */
export function read(value) {
  if (!value) return { kind: '' };
  if (value === 'none') return { kind: 'none' };
  const plain = PLAIN.exec(value);
  if (plain) return { kind: 'plain', one: shade(plain[1], plain[2]) };
  const linear = LINEAR.exec(value);
  if (linear) return { kind: 'linear', way: Number(linear[1]), one: shade(linear[2], linear[3]), other: shade(linear[4], linear[5]) };
  const glow = GLOW.exec(value);
  if (glow) return { kind: 'glow', size: Number(glow[1]), at: `${glow[2]} ${glow[3]}`, one: shade(glow[4], glow[5]) };
  return { kind: 'own' };
}

export function write({ kind, one, other, way, size, at }) {
  if (kind === 'plain') return written(one);
  if (kind === 'linear') return `linear(${way}deg, ${written(one)}, ${written(other)})`;
  if (kind === 'glow') return `radial(${size}% ${size}% at ${at}, ${written(one)}, transparent)`;
  return kind || null;
}

/** What each kind begins with. */
const STARTS = {
  plain: { one: shade('#000000', 50) },
  linear: { way: 120, one: shade('color.accent'), other: shade('color.surface') },
  glow: { size: 60, at: PLACES[0], one: shade('color.accent', 40) },
};

/** `kinds` are those that make sense here, and the first is the one that people want most. */
export function fill({ id, name, tokens, names, say, none, own, changed, wrong, kinds = ['linear', 'glow'] }) {
  let now = { kind: '' };
  const send = (more, isDone = true) => {
    now = { ...now, ...more };
    return changed(write(now), { isDone });
  };
  const kind = select({
    id,
    none,
    choices: [...kinds, 'none', 'own'].map((value) => ({ value, label: say(`fill-${value}`) })),
    changed(value) {
      // Whoever goes from one kind to another keeps the color.
      if (value === 'own') {
        now = { ...now, kind: 'own' };
        put();
        text.element.focus();
        return;
      }
      const start = STARTS[value];
      now = { kind: value ?? '', ...start, ...(start && now.one && { one: { ...now.one, part: value === 'plain' ? start.one.part : now.one.part } }) };
      changed(write(now), { isDone: true });
      put();
    },
  });

  const parts = [];
  /** One of the fields under the kind, for the kinds that have it. */
  const part = (words, of, made, get) => {
    const field = make('div', { className: 'field' }, make(made.isGroup ? 'span' : 'label', { className: 'field-label', id: `${made.id}-label`, ...(!made.isGroup && { for: made.id }) }, words), made.element);
    if (made.isGroup) made.element.setAttribute('aria-labelledby', `${made.id}-label`);
    parts.push({ field, of, show: () => made.show(get(now)) });
    return field;
  };
  const shadeOf = (which, words, of) => {
    const [colorId, partId] = [newId(), newId()];
    const picked = color({ id: colorId, tokens, own, none: say('fill-nothing'), names, wrong, changed: (value, { isDone }) => send({ [which]: { ...now[which], color: value ?? 'transparent' } }, isDone) });
    const much = number({ id: partId, min: 0, max: 100, whole: true, none: '100', changed: (value, { isDone }) => send({ [which]: { ...now[which], part: value ?? 100 } }, isDone) });
    return [
      part(words, of, { ...picked, id: colorId }, (all) => (all[which]?.color === 'transparent' ? undefined : all[which]?.color)),
      part(say('fill-part'), of, { ...much, id: partId }, (all) => all[which]?.part),
    ];
  };
  const wayId = newId();
  const ways = make('div', { id: wayId, className: 'build-segments', role: 'group' }, ...WAYS.map(([angle, path]) => {
    const button = make('button', { type: 'button', title: `${angle}°`, 'aria-label': `${angle}°`, 'aria-pressed': 'false' }, drawing(path));
    button.addEventListener('click', () => send({ way: angle }) !== false && put());
    button.dataset.way = angle;
    return button;
  }));
  const angle = number({ id: `${wayId}-own`, min: 0, max: 359, whole: true, none: '', changed: (value, { isDone }) => value !== null && send({ way: value }, isDone) });
  angle.element.setAttribute('aria-label', say('fill-angle'));
  const way = {
    id: wayId,
    isGroup: true,
    element: make('div', { className: 'build-length' }, ways, angle.element),
    show(value) {
      for (const button of ways.children) button.setAttribute('aria-pressed', String(Number(button.dataset.way) === value));
      angle.show(value);
    },
  };
  const [atId, sizeId] = [newId(), newId()];
  const at = select({ id: atId, isNeeded: true, choices: PLACES.map((value, index) => ({ value, label: say(`fill-at-${index}`) })), changed: (value) => send({ at: value }) });
  const size = segments({ id: sizeId, isNeeded: true, choices: SIZES.map((value, index) => ({ value, label: say(`fill-size-${index}`) })), changed: (value) => { send({ size: value }); put(); } });
  const text = whole({ id: `${id}-text`, placeholder: 'linear(120deg, #e8662a, #f58a1f)', wrong, changed, read: (value) => value || null });
  text.element.setAttribute('aria-label', say('fill-own'));
  const under = make('div', { className: 'build-fill', role: 'group', 'aria-label': say('fill-parts') },
    ...shadeOf('one', say('fill-one'), ['plain', 'linear', 'glow']),
    ...shadeOf('other', say('fill-other'), ['linear']),
    part(say('fill-way'), ['linear'], way, (all) => all.way),
    part(say('fill-at'), ['glow'], { ...at, id: atId }, (all) => all.at),
    part(say('fill-size'), ['glow'], { ...size, id: sizeId }, (all) => all.size),
    part(say('fill-own-help'), ['own'], { ...text, id: `${id}-text` }, () => shown));

  let shown;
  const put = () => {
    const isKnown = now.kind !== 'glow' || PLACES.includes(now.at);
    if (!isKnown) now = { kind: 'own' };
    kind.show(now.kind);
    for (const { field, of, show } of parts) {
      field.hidden = !of.includes(now.kind);
      if (!field.hidden) show();
    }
    under.hidden = !parts.some(({ field }) => !field.hidden);
  };
  return {
    element: make('div', { className: 'build-length', 'data-fill': name }, kind.element, under),
    bring(typed) {
      now = { kind: 'own' };
      put();
      text.bring(typed);
    },
    show(value) {
      const isNew = value !== shown;
      shown = value;
      // Whoever has chosen to write one of their own hasn't written it yet.
      if (!isNew && now.kind === 'own') return;
      now = read(value);
      put();
    },
  };
}
