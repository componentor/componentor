// How an element moves, in the panel: which of its choices have something to say now, and the button that shows it on the page.
// What moves in the page is in `canvas/motion.js`.
import { make } from './controls.js';
import { drawing } from './add.js';

const PLAY = 'M8 5.500v13l10.500-6.500Z';
/** Whoever has asked their device for less motion gets none, here as on the site. */
const isStill = matchMedia('(prefers-reduced-motion: reduce)');

/** Whether a choice changes anything, with what is chosen already in `motion`. */
export function isNeeded(name, { seen, scroll, hover } = {}) {
  if (['each', 'speed', 'delay'].includes(name)) return Boolean(seen);
  if (name === 'strength') return Boolean((seen && seen !== 'fade') || scroll || hover);
  return true;
}

export class Play {
  constructor({ say, play }) {
    this.button = make('button', { type: 'button', className: 'button button-line' }, drawing(PLAY), say('play'));
    this.button.addEventListener('click', play);
    this.help = make('p', { className: 'help' });
    this.place = make('div', { className: 'build-play' }, this.button, this.help);
    this.say = say;
  }

  show({ seen, scroll, hover } = {}) {
    const isAny = Boolean(seen || scroll || hover);
    this.button.hidden = !isAny || isStill.matches;
    this.help.textContent = this.say(isAny && isStill.matches ? 'motion-still' : 'motion-help');
  }
}
