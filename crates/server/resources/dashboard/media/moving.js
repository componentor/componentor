// Pictures that move can be stopped. They stand still from the start for those who asked for less motion, and that is
// in the page itself, so it holds without scripts too.
import { $, $$ } from './common.js';

const still = matchMedia('(prefers-reduced-motion: reduce)');

const say = (button, isStopped) => {
  button.toggleAttribute('data-stopped', isStopped);
  button.ariaLabel = isStopped ? button.dataset.play : button.dataset.pause;
};

document.addEventListener('click', ({ target }) => {
  const button = target.closest?.('[data-stop]');
  if (!button) return;
  const shot = button.previousElementSibling;
  const isStopped = !button.hasAttribute('data-stopped');
  const image = $('img', shot);
  // From now on, the button decides.
  $('source', shot)?.remove();
  image.src = isStopped ? image.dataset.still : image.dataset.moving;
  say(button, isStopped);
});

/** Say how a button begins, for a picture that has come since. */
export const begin = (button) => say(button, still.matches);

for (const button of $$('[data-stop]')) begin(button);
