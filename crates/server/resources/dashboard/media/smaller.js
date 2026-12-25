// Makes a picture smaller in the browser when it's too large for the site, so that nobody has to do it by hand. It's turned
// the right way, keeps what is seen through, and gets the colors that all screens show. One that moves is never done,
// because only its first picture would be left.

/** More pixels than any copy on the site has, and as many as every browser can draw. */
export const MOST = 16_000_000;
/** The longest side that the site's copies can have. */
const LONGEST = 16_383;
/** How good a photo is saved again, from 0 to 1. */
const GOOD = 0.92;
/** How much smaller each side gets when the file is still too large. */
const STEP = 0.75;
const SMALLEST = 1_000_000;
/** The longest side of a drawing that becomes a picture, which is that of the site's largest copy. */
const DRAWN = 2560;
/** How long a browser may take for that. Nothing can stop it while it draws, so at worst this one page is slow, and what
 * comes too late isn't sent. */
const PATIENCE = 30_000;

const text = (bytes, at, length) => String.fromCharCode(...bytes.subarray(at, at + length));
const viewOf = (bytes) => new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);

/** Whether a GIF has one picture. Each block says how long it is, and it must be right to the end: browsers also find their
 * way around what doesn't belong there, and then we can't know what comes after it. */
function standsInGif(bytes) {
  const table = (packed) => (packed & 128 ? 3 * 2 ** ((packed & 7) + 1) : 0);
  let at = 13 + table(bytes[10]);
  let pictures = 0;
  while (at < bytes.length) {
    const kind = bytes[at];
    if (kind === 0x3b) return pictures === 1;
    if (kind === 0x2c) {
      pictures += 1;
      at += 11 + table(bytes[at + 9]);
    } else if (kind === 0x21) at += 2;
    else return false;
    while (bytes[at]) at += bytes[at] + 1;
    at += 1;
  }
  return false;
}

/** The pieces of a PNG or a WebP: `{ kind, from, to, data }`, where `data` is what is in it. Stops at one that is cut off. */
function* pieces(bytes, isPng) {
  const view = viewOf(bytes);
  for (let from = isPng ? 8 : 12; from + 8 <= bytes.length;) {
    const size = view.getUint32(isPng ? from : from + 4, !isPng);
    const data = from + 8;
    const to = data + size + (isPng ? 4 : size % 2);
    if (to > bytes.length) return;
    yield { kind: text(bytes, isPng ? from + 4 : from, 4), from, to, data: bytes.subarray(data, data + size) };
    from = to;
  }
}

/** How a camera was held, from 1 to 8, out of what it wrote. */
function turnIn(note) {
  const order = text(note, 0, 4);
  const isLittle = order === 'II*\0';
  if (note.length < 8 || (!isLittle && order !== 'MM\0*')) return 1;
  const view = viewOf(note);
  const list = view.getUint32(4, isLittle);
  if (list + 2 > note.length) return 1;
  for (let index = 0, at = list + 2; index < view.getUint16(list, isLittle) && at + 12 <= note.length; index += 1, at += 12) {
    const value = view.getUint16(at + 8, isLittle);
    if (view.getUint16(at, isLittle) === 0x112) return value >= 1 && value <= 8 ? value : 1;
  }
  return 1;
}

/** A PNG or a WebP without what a camera wrote about how it was held, and what that was. Only some browsers follow it in
 * these files, so we do it ourselves. */
function turned(bytes, isPng) {
  const notes = [...pieces(bytes, isPng)].filter(({ kind }) => kind === (isPng ? 'eXIf' : 'EXIF'));
  if (!notes.length) return { parts: [bytes], turn: 1 };
  const parts = [];
  let at = 0;
  for (const { from, to } of notes) {
    parts.push(bytes.slice(at, from));
    at = to;
  }
  parts.push(bytes.slice(at));
  if (!isPng) {
    const [first] = parts;
    viewOf(first).setUint32(4, parts.reduce((all, { length }) => all + length, 0) - 8, true);
    // It said here that there is such a note.
    if (text(first, 12, 4) === 'VP8X') first[20] &= ~8;
  }
  return { parts, turn: turnIn(notes[0].data) };
}

/** What a file is, by what is in it: its name or its type can be wrong. `null` when it isn't certain that it's a picture
 * that stands still. Otherwise `{ isPhoto, parts, turn }`: what to give to the browser, and how to turn it then. */
export function still(bytes) {
  const plain = { isPhoto: false, parts: [bytes], turn: 1 };
  if (bytes[0] === 0xff && bytes[1] === 0xd8 && bytes[2] === 0xff) return { ...plain, isPhoto: true };
  if (text(bytes, 0, 3) === 'GIF') return standsInGif(bytes) ? plain : null;
  if (text(bytes, 0, 8) === '\x89PNG\r\n\x1a\n') {
    for (const { kind } of pieces(bytes, true)) {
      if (kind === 'acTL') return null;
      if (kind === 'IDAT') return { ...plain, ...turned(bytes, true) };
    }
    return null;
  }
  if (text(bytes, 0, 4) === 'RIFF' && text(bytes, 8, 4) === 'WEBP') {
    const kinds = [...pieces(bytes, false)].map(({ kind }) => kind);
    const canMove = (kinds[0] === 'VP8X' && (bytes[20] & 2) !== 0) || kinds.includes('ANIM') || kinds.includes('ANMF');
    return !canMove && kinds.some((kind) => kind === 'VP8 ' || kind === 'VP8L') ? { ...plain, ...turned(bytes, false) } : null;
  }
  if (text(bytes, 4, 4) === 'ftyp') {
    // AVIF and HEIC say what they are in words of four letters. Some of them are for films.
    const words = text(bytes, 8, Math.min(viewOf(bytes).getUint32(0), 256) - 8).match(/.{4}/gs) ?? [];
    const isPicture = words.some((word) => ['avif', 'heic', 'heix'].includes(word));
    return isPicture && !words.some((word) => ['avis', 'msf1', 'hevc', 'hevx'].includes(word)) ? plain : null;
  }
  return text(bytes, 0, 2) === 'BM' ? plain : null;
}

/** Turn what is drawn next, on a sheet of this size, as a camera says it. */
function turn(context, how, width, height) {
  const [a, b, c, d] = [[1, 0, 0, 1], [-1, 0, 0, 1], [-1, 0, 0, -1], [1, 0, 0, -1], [0, 1, 1, 0], [0, 1, -1, 0], [0, -1, -1, 0], [0, -1, 1, 0]][how - 1];
  context.setTransform(a, b, c, d, a + c < 0 ? width : 0, b + d < 0 ? height : 0);
}

/** Whether anything in it is seen through. A strip at a time, because all of it takes much memory. */
function isClear(canvas) {
  const context = canvas.getContext('2d');
  for (let y = 0; y < canvas.height; y += 256) {
    const { data } = context.getImageData(0, y, canvas.width, Math.min(256, canvas.height - y));
    for (let at = 3; at < data.length; at += 4) if (data[at] < 255) return true;
  }
  return false;
}

/** A canvas as a file, or `null` when this browser can't write that kind. */
const saved = (canvas, type) => new Promise((resolve) => {
  canvas.toBlob((blob) => resolve(blob?.type === type ? blob : null), type, GOOD);
});

/** The smallest file that is still the same picture. */
async function file(canvas, isPhoto) {
  if (isPhoto || !isClear(canvas)) return saved(canvas, 'image/jpeg');
  return (await saved(canvas, 'image/webp')) ?? saved(canvas, 'image/png');
}

/** The picture of `original` with at most so many pixels, in a file of at most so many bytes: `{ file, width, height }`.
 * `null` when it can't be done here: it moves or could move, it's a drawing, or this browser can't read it. */
export async function smaller(original, { bytes, pixels }) {
  if (!(pixels >= 1 && bytes >= 1)) throw new RangeError('a picture has at least one pixel');
  const known = still(new Uint8Array(await original.arrayBuffer()));
  if (!known) return null;
  const isOnItsSide = known.turn > 4;
  let picture;
  try {
    // This turns a photo the right way, and needs no address for it.
    picture = await createImageBitmap(new Blob(known.parts), { imageOrientation: 'from-image' });
    const [wide, high] = isOnItsSide ? [picture.height, picture.width] : [picture.width, picture.height];
    let scale = Math.min(1, Math.sqrt(pixels / (wide * high)), LONGEST / Math.max(wide, high));
    for (;;) {
      const size = [wide, high].map((side) => Math.max(1, Math.floor(side * scale)));
      const [width, height] = size;
      const canvas = Object.assign(document.createElement('canvas'), { width, height });
      const context = canvas.getContext('2d');
      context.imageSmoothingQuality = 'high';
      turn(context, known.turn, width, height);
      context.drawImage(picture, 0, 0, ...(isOnItsSide ? [height, width] : size));
      context.resetTransform();
      const blob = await file(canvas, known.isPhoto);
      // Some browsers keep the memory of a canvas until it has no size.
      Object.assign(canvas, { width: 0, height: 0 });
      if (!blob) return null;
      if (blob.size <= bytes) return { file: new File([blob], original.name, { type: blob.type }), width, height };
      if (width * height < SMALLEST) return null;
      scale *= STEP;
    }
  } catch {
    // It isn't a picture that this browser knows. The site says what it is.
    return null;
  } finally {
    picture?.close();
  }
}

/** How large a drawing says it is, as `[width, height]`. */
function sizeOf(root) {
  const seen = (root.getAttribute('viewBox') ?? '').trim().split(/[\s,]+/).map(Number);
  if (seen.length === 4 && seen[2] > 0 && seen[3] > 0) return seen.slice(2);
  // In pixels, whatever it's written in. A part of the page's size says nothing here, and then it's the usual one.
  const said = (side, usual) => {
    try {
      const { unitType, value } = root[side].baseVal;
      return root.hasAttribute(side) && unitType !== SVGLength.SVG_LENGTHTYPE_PERCENTAGE && value > 0 ? value : usual;
    } catch {
      return usual;
    }
  };
  const sides = [said('width', 300), said('height', 150)];
  root.setAttribute('viewBox', `0 0 ${sides.join(' ')}`);
  return sides;
}

/** A drawing as an ordinary picture that looks the same: `{ file, width, height }`. This browser does the work that would
 * be too much for every visitor's. As a picture, a drawing runs nothing and fetches nothing. `null` when it can't be drawn
 * here, or takes too long. */
export async function asPicture(original, { bytes, pixels }) {
  if (!(pixels >= 1 && bytes >= 1)) throw new RangeError('a picture has at least one pixel');
  const until = performance.now() + PATIENCE;
  const drawing = new DOMParser().parseFromString(await original.text(), 'image/svg+xml');
  const root = drawing.documentElement;
  if (root.localName !== 'svg') return null;
  const [wide, high] = sizeOf(root);
  let scale = Math.min(DRAWN / Math.max(wide, high), Math.sqrt(pixels / (wide * high)));
  // Rounded down, because the site counts every pixel.
  const whole = () => [wide, high].map((side) => Math.max(1, Math.floor(side * scale)));
  for (const [name, side] of [['width', whole()[0]], ['height', whole()[1]]]) {
    root.setAttribute(name, side);
    root.style?.removeProperty(name);
  }
  const src = URL.createObjectURL(new Blob([new XMLSerializer().serializeToString(drawing)], { type: 'image/svg+xml' }));
  try {
    const image = Object.assign(new Image(), { src });
    let late;
    const isThere = await Promise.race([
      image.decode().then(() => true),
      new Promise((stop) => { late = setTimeout(stop, PATIENCE, false); }),
    ]);
    clearTimeout(late);
    if (!isThere) return null;
    for (;;) {
      const [width, height] = whole();
      const canvas = Object.assign(document.createElement('canvas'), { width, height });
      canvas.getContext('2d').drawImage(image, 0, 0, width, height);
      const blob = await saved(canvas, 'image/png');
      Object.assign(canvas, { width: 0, height: 0 });
      if (!blob || performance.now() > until) return null;
      const name = `${original.name.replace(/\.svgz?$/i, '')}.png`;
      if (blob.size <= bytes) return { file: new File([blob], name, { type: blob.type }), width, height };
      if (width * height < SMALLEST) return null;
      scale *= STEP;
    }
  } catch {
    return null;
  } finally {
    URL.revokeObjectURL(src);
  }
}
