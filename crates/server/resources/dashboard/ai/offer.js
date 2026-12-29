// Offers this page's tools to an AI in the browser, where the browser has such a thing. In every other browser, nothing more than
// this is loaded.
import { hasTools } from './browser.js';

if (hasTools()) import('./tools.js').then(({ Tools }) => new Tools(document.body.dataset).offer());
