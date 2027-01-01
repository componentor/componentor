// What can be said of a look without any page: how two are put together, what one can be called, and whether two colors can be
// read on each other.

/** From the widest. */
const WIDTHS = ['base', 'tablet', 'phone'];

/** What a named style can't have: pictures belong to the page that they're on, and so do icons of the site's own. */
const isOnlyHere = (name, value) => ['hidden', 'backPicture', 'backVideo'].includes(name) || (name === 'bullet' && /^[\da-f-]{36}$/i.test(value));

/** What somebody has chosen for how an element itself looks, and a named style can have. Whether it's seen at all isn't a look. */
export const ownLook = (style = {}) => Object.fromEntries(WIDTHS.map((width) => {
  const look = Object.fromEntries(Object.entries(style[width] ?? {}).filter(([name, value]) => !isOnlyHere(name, value)));
  return [width, look];
}).filter(([, look]) => Object.keys(look).length));

/** The look of `named` with `own` on top of it, as they're seen together: what is chosen for a wide screen counts on the
 * narrower ones too, except for columns. */
export function together(named, own) {
  const all = structuredClone(named);
  WIDTHS.forEach((width, index) => {
    for (const [name, value] of Object.entries(own[width] ?? {})) {
      (all[width] ??= {})[name] = value;
      if (name === 'columns') continue;
      for (const narrower of WIDTHS.slice(index + 1)) delete all[narrower]?.[name];
    }
  });
  return Object.fromEntries(Object.entries(all).filter(([, look]) => Object.keys(look).length));
}

/** A short name that no other style has. */
export function shortFor(name, taken) {
  const plain = name.toLowerCase().replace(/æ/g, 'ae').replace(/ø/g, 'o').normalize('NFD').replace(/[^a-z\d]+/g, ' ').trim().replace(/ /g, '-').slice(0, 26).replace(/-+$/, '') || 'style';
  let [short, number] = [plain, 2];
  while (taken.includes(short)) short = `${plain}-${number++}`;
  return short;
}

/** How much light a color such as `#7a4a21` gives. */
const lightOf = (color) => {
  const [r, g, b] = [1, 3, 5].map((at) => parseInt(color.slice(at, at + 2), 16) / 255).map((part) => (part <= .04045 ? part / 12.92 : ((part + .055) / 1.055) ** 2.4));
  return .2126 * r + .7152 * g + .0722 * b;
};
export const contrast = (one, other) => {
  const [more, less] = [lightOf(one), lightOf(other)].sort((a, b) => b - a);
  return (more + .05) / (less + .05);
};
