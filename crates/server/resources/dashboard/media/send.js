// Sends one file to the API, and tells how it goes. The answer is a stream of events, so that nobody has to ask.
//
// A picture that is too large for the site is made smaller here and sent then, so whoever chose it only hears that it was.
import { asMe } from './api.js';
import { MOST, asPicture, smaller } from './smaller.js';
import { Lost } from './uploads.js';

/** What the site says about a picture that it would take if it were smaller. */
const TOO_LARGE = ['too_large', 'too_many_pixels', 'too_heavy'];
/** What it says about a drawing that is safe, but too much work for browsers. */
const TOO_DETAILED = ['too_much', 'huge_effect', 'too_deep'];
/** The first time, only the size of the file can be known, or that a drawing is too detailed. After that, the site has
 * said the rest. */
const TRIES = 3;

const isTooDetailed = (picture) => picture?.kind === 'suspicious' && picture.found.every(({ what }) => TOO_DETAILED.includes(what));

/** What the server says in its stream, from the text that has come so far. */
function* events(text) {
  for (const event of text.split('\n\n')) {
    const name = event.match(/^event: ?(.*)$/m)?.[1];
    const data = event.match(/^data: ?(.*)$/m)?.[1];
    if (name && data) yield [name, JSON.parse(data)];
  }
}

/** Gives the function that `Uploads` wants. `address` gets the file, and says where to. `largest` is how many bytes a file
 * can have, and `large` what to say about more. The answer has `made` if another file was sent than the one that was
 * chosen: `{ width, height, isDrawn }`. */
export const sendTo = (address, { largest, large }) => async (file, tell, signal) => {
  const bytes = Number(largest);
  let pixels = MOST;
  // A drawing that was made into a picture once is drawn again when that is too large, so that it stays sharp.
  let isDrawn = false;
  let said = file.size > bytes
    ? { error: { code: 'picture', message: large, picture: { kind: 'too_large' } } }
    : await send(address(file), file, tell, signal);
  for (let tries = 0; tries < TRIES; tries += 1) {
    const { kind, most } = said.error?.picture ?? {};
    const isDetailed = isTooDetailed(said.error?.picture);
    isDrawn ||= isDetailed;
    if (!isDetailed && !TOO_LARGE.includes(kind)) break;
    // There's no room for any, so it can't be made to fit.
    if (most !== undefined && !(most >= 1)) break;
    // The site knows best how many it has room for.
    if (kind === 'too_many_pixels' || kind === 'too_heavy') pixels = Math.min(pixels, most);
    tell('making');
    const made = await (isDrawn ? asPicture : smaller)(file, { bytes, pixels });
    if (signal.aborted) return {};
    if (!made) break;
    const { width, height } = made;
    said = { ...await send(address(made.file), made.file, tell, signal), made: { width, height, isDrawn } };
  }
  return said;
};

const send = (address, file, tell, signal) => new Promise((resolve, reject) => {
  // Only this tells how much of a file has been sent, in every browser.
  const request = new XMLHttpRequest();
  request.open('POST', address);
  request.setRequestHeader('content-type', 'application/octet-stream');
  request.setRequestHeader('accept', 'text/event-stream');
  for (const [name, value] of Object.entries(asMe())) request.setRequestHeader(name, value);
  let read = 0;
  let last = null;
  const hear = () => {
    if (!request.getResponseHeader('content-type')?.startsWith('text/event-stream')) return;
    const whole = request.responseText.lastIndexOf('\n\n') + 2;
    if (whole <= read + 1) return;
    for (const [name, data] of events(request.responseText.slice(read, whole))) {
      if (name === 'making') tell('making');
      else if (name === 'in_line') tell('waiting');
      else last = data;
    }
    read = whole;
  };
  request.upload.addEventListener('progress', ({ loaded, total }) => tell('sending', total ? loaded / total : 0));
  request.upload.addEventListener('load', () => tell('making'));
  request.addEventListener('progress', hear);
  request.addEventListener('load', () => {
    hear();
    try {
      last ??= JSON.parse(request.responseText);
    } catch {
      // Something in between answered, or the server stopped before it was done.
    }
    if (last) resolve(last);
    else reject(new Lost());
  });
  request.addEventListener('error', () => reject(new Lost()));
  // Whoever stopped it doesn't wait for an answer.
  request.addEventListener('abort', () => resolve({}));
  signal.addEventListener('abort', () => request.abort());
  request.send(file);
});
