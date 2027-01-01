// Small things that the scripts for pictures share.
export const $ = (selector, from = document) => from.querySelector(selector);
export const $$ = (selector, from = document) => [...from.querySelectorAll(selector)];

/** The words of the page, from the elements that hold them for scripts. */
export const words = (name) => $('[data-words-for-script]').dataset[name];
/** `#` in a text about many is the number. */
export const counted = (one, many, count) => (count === 1 ? one : many.replace('#', () => count));

/** Other words on a button, which somebody may be pressing at that moment. The text stays the same text: when what was under the
 * pointer is gone when it's let go, Safari doesn't take it for a press. */
export function reword(element, text) {
  if (element.firstChild instanceof Text && element.childNodes.length === 1) element.firstChild.data = text;
  else element.textContent = text;
}

/** What to say about a picture that was made anew here: a drawing that is an ordinary picture now, or one that is smaller. */
export function madeText({ width, height, isDrawn }) {
  if (isDrawn) return words('drawn');
  const number = (side) => side.toLocaleString(document.documentElement.lang);
  return words('smaller').replace('WIDTH', number(width)).replace('HEIGHT', number(height));
}

/** Say what was done. `undo` takes it back. */
export const toast = (text, undo) => $('c-toasts').show(text, undo && { label: words('undo'), run: undo });

let last = Promise.resolve();
/** What is in a file, drawn small in the page, so it's never fetched from anywhere. `null` when this browser can't
 * read it as a picture. One at a time, because an open photo takes much memory. */
export function drawn(file, width = 480) {
  const work = async () => {
    try {
      const picture = await createImageBitmap(file, { imageOrientation: 'from-image', resizeWidth: width, resizeQuality: 'medium' });
      const canvas = document.createElement('canvas');
      Object.assign(canvas, { width: picture.width, height: picture.height, ariaLabel: file.name, role: 'img' });
      canvas.getContext('2d').drawImage(picture, 0, 0);
      picture.close();
      return canvas;
    } catch {
      return null;
    }
  };
  last = last.then(work);
  return last;
}
