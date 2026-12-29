// As it was released in 0.3.0. The test "words that a window of 0.3.0 kept" writes in this editor. Never change it.
// What comes from the clipboard, cleaned to what the page format knows. The HTML is only read: it's parsed in a
// document of its own, where nothing runs and nothing is loaded, and only text, a few kinds of elements and links
// that are allowed come out of it.
import { DEEPEST, isId, newId, newLine, newPicture, tidy, toClipboard, withRuns } from './page.js';
import { clean, isAddress, runsOf } from './text.js';

const SKIP = new Set('SCRIPT STYLE TEMPLATE NOSCRIPT HEAD TITLE META LINK IFRAME OBJECT EMBED SVG MATH CANVAS AUDIO VIDEO SELECT TEXTAREA BUTTON INPUT'.split(' '));
const BLOCKS = new Set(('ADDRESS ARTICLE ASIDE BLOCKQUOTE BODY CAPTION CENTER DD DETAILS DIV DL DT FIELDSET FIGCAPTION FIGURE FOOTER FORM H1 H2 H3 H4 H5 H6 '
  + 'HEADER HR LEGEND LI MAIN NAV OL P PRE SECTION SUMMARY TABLE TBODY TFOOT THEAD TR UL').split(' '));

const MOST_WORDS = 2000;
/** What is said about a picture that was copied here, or null. It can come from anywhere, so nothing in it is trusted. The site
 * decides whether there is such a picture. */
function pictureOf(node) {
  try {
    const { picture, description, decorative, caption, width } = JSON.parse(node.dataset.picture);
    if (!/^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/.test(picture)) return null;
    const words = (text) => (typeof text === 'string' ? [...clean(text).replace(/\s/g, ' ')].slice(0, MOST_WORDS).join('') : '');
    return newPicture({ picture, description: words(description), decorative: decorative === true, caption: words(caption), width: width === 'wide' ? 'wide' : 'text' });
  } catch {
    return null;
  }
}

/** Read HTML from any program as a piece of a page. `left` is how many pictures were left out: they are somewhere else, and
 * nothing is loaded from there. */
export function fromHtml(html) {
  const { body } = new DOMParser().parseFromString(html, 'text/html');
  const lines = [];
  const ordered = {};
  const moved = new Set();
  let left = 0;
  // The line that is being read. Its kind and place are decided when its first text comes.
  let runs = [];
  let place = {};
  const end = () => {
    const text = trimmed(runs);
    runs = [];
    if (!text.length) return;
    const line = withRuns(newLine({ type: 'paragraph', level: undefined, quote: null, lists: [], ...place.line }), text);
    if (place.id && !moved.has(place.id)) {
      line.id = place.id;
      moved.add(place.id);
    }
    // More text in the same item is a new line in it, not a new item.
    const before = lines.at(-1);
    if (place.item && before && before.item === place.item) Object.assign(before.line, withRuns(before.line, [...runsOf(before.line), { text: '\n' }, ...text]));
    else lines.push({ line, item: place.item });
  };
  const read = (node, look, where) => {
    if (node.nodeType === Node.TEXT_NODE) {
      let text = clean(node.data);
      if (!look.pre) text = text.replace(/[ \t\n\r\f]+/g, ' ');
      if (look.space) text = text.replace(/\u00a0/g, ' ');
      if (!text) return;
      if (!runs.length) place = where;
      runs.push({ text, bold: look.bold, italic: look.italic, href: look.href, pre: look.pre });
      return;
    }
    if (node.nodeType !== Node.ELEMENT_NODE || SKIP.has(node.tagName.toUpperCase()) || node.hidden) return;
    const { tagName: tag } = node;
    if (tag === 'IMG') {
      // One pixel is there to count readers.
      if (!(Number(node.getAttribute('width') ?? 2) < 2)) left += 1;
      return;
    }
    if (tag === 'FIGURE' && node.dataset.picture) {
      const line = pictureOf(node);
      if (line) {
        end();
        const { id } = node.dataset;
        if (id && isId(id) && !moved.has(id)) {
          line.id = id;
          moved.add(id);
        }
        lines.push({ line });
        return;
      }
    }
    // As text: the page's own policy keeps the browser from reading it.
    const written = node.getAttribute('style') ?? '';
    const style = (name) => written.match(new RegExp(`(?:^|[;\\s])${name}\\s*:\\s*([^;]+)`, 'i'))?.[1].trim().toLowerCase();
    const [weight, slant] = [style('font-weight'), style('font-style')];
    // Office programs write the bullet as text, and say here that it isn't.
    if (/mso-list:\s*ignore/i.test(written) || style('display') === 'none') return;
    if (tag === 'BR') {
      if (!runs.length) place = where;
      runs.push({ text: '\n' });
      return;
    }
    const own = { ...look, space: look.space || node.classList.contains('Apple-converted-space') };
    if (/^(B|STRONG|TH)$/.test(tag)) own.bold = true;
    if (/^(I|EM|CITE|DFN|VAR)$/.test(tag)) own.italic = true;
    if (weight) own.bold = /^(bold|bolder|[6-9]00)/.test(weight) || undefined;
    if (slant) own.italic = /^(italic|oblique)/.test(slant) || undefined;
    if (tag === 'PRE' || /^(pre|break-spaces)/.test(style('white-space'))) own.pre = true;
    if (tag === 'A') {
      const href = (node.getAttribute('href') ?? '').trim();
      own.href = isAddress(href) && !href.startsWith('#') ? href : undefined;
    }

    if (!BLOCKS.has(tag)) {
      for (const child of node.childNodes) read(child, own, where);
      // The cells of a table are on one line.
      if (/^T[DH]$/.test(tag) && node.nextElementSibling && runs.length) runs.push({ text: '\t' });
      return;
    }
    end();
    let inside = where;
    const heading = tag.match(/^H([1-6])$/);
    if (heading) {
      // The biggest heading of a page is its title.
      inside = { ...where, line: { ...where.line, type: 'heading', level: Math.max(Number(heading[1]), 2), lists: [] }, item: null };
      own.bold = look.bold;
    } else if (tag === 'BLOCKQUOTE') {
      inside = { ...where, line: { ...where.line, quote: where.line.quote ?? newId() } };
    } else if (tag === 'UL' || tag === 'OL') {
      const id = newId();
      ordered[id] = tag === 'OL';
      inside = { ...where, item: null, line: { ...where.line, type: 'item', lists: [...where.line.lists, id].slice(0, DEEPEST) } };
    } else if (tag === 'LI') {
      const lists = where.line.lists.length ? where.line.lists : [newId()];
      inside = { ...where, item: node, line: { ...where.line, type: 'item', lists } };
    } else if (/mso-list:\s*l\d+/i.test(written)) {
      inside = { ...where, line: { ...where.line, type: 'item', lists: officeLists(node, written) } };
    }
    const id = node.dataset.id;
    if (id && isId(id)) inside = { ...inside, id };
    for (const child of node.childNodes) read(child, own, inside);
    end();
  };
  // Lists from office programs are paragraphs that say their list and level.
  const office = new Map();
  const officeLists = (node, written) => {
    const [, list, level = '1'] = written.match(/mso-list:\s*(l\d+)(?:\s+level(\d+))?/i);
    const lists = [];
    for (let at = 1; at <= Math.min(Number(level), DEEPEST); at += 1) {
      const key = `${list} ${at}`;
      if (!office.has(key)) {
        office.set(key, newId());
        ordered[office.get(key)] = /^\s*\(?[0-9a-z]{1,4}[.)]/i.test(node.textContent);
      }
      lists.push(office.get(key));
    }
    return lists;
  };
  for (const child of body.childNodes) read(child, {}, { line: { type: 'paragraph', quote: null, lists: [] } });
  end();
  return { ...tidy({ lines: lines.map(({ line }) => line), ordered }), moved, left };
}

/** Without the space around a line and next to other space. */
function trimmed(runs) {
  const kept = [];
  let last = '\n';
  for (const run of runs) {
    let text = '';
    for (const character of run.text) {
      // A space at the start of a line, or after another one, is there for the HTML and not for the reader.
      if (!run.pre && character === ' ' && /[ \n]/.test(last)) continue;
      text += character;
      last = character;
    }
    if (text) kept.push({ ...run, text });
  }
  while (kept.length && /[\s]$/.test(kept.at(-1).text)) {
    kept.at(-1).text = kept.at(-1).text.trimEnd();
    if (!kept.at(-1).text) kept.pop();
  }
  while (kept.length && /^\s/.test(kept[0].text)) {
    kept[0].text = kept[0].text.trimStart();
    if (!kept[0].text) kept.shift();
  }
  // Other programs often write an ordinary space as one that doesn't break. It stays where it means something:
  // after a number, and beside the signs that French has a space before.
  const whole = kept.map(({ text }) => text).join('');
  const plain = whole.replace(/(?<![\d«])\u00a0(?![:;!?»%])/g, ' ');
  let at = 0;
  return kept.map((run) => ({ ...run, text: plain.slice(at, (at += run.text.length)) }));
}

/** Read plain text: an empty line begins a new paragraph, and other line breaks stay. */
export function fromText(text) {
  const parts = clean(text).split(/\n[ \t]*\n\s*/).map((part) => part.replace(/^\n+|\s+$/g, '')).filter(Boolean);
  return { lines: parts.map((part) => newLine({ text: part })), ordered: {} };
}

/** What someone pasted or dropped, as a piece of a page. */
export function fromTransfer(transfer) {
  const html = transfer.getData('text/html');
  if (html) {
    const piece = fromHtml(html);
    if (piece.lines.length || piece.left) return { ...piece, isRich: true };
  }
  return fromText(transfer.getData('text/plain') || transfer.getData('text/uri-list'));
}

/** `addressOf` gives where a picture is, for other programs. */
export function toTransfer(transfer, piece, addressOf) {
  const { html, text } = toClipboard(piece, addressOf);
  transfer.setData('text/html', html);
  transfer.setData('text/plain', text);
}
