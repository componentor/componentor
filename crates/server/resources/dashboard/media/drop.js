// Dragging files over the window. Our own ghost says how many there are, because the browser's is different everywhere.
import { follow } from '../ghost.js';
import { counted, words } from './common.js';

const isFiles = ({ dataTransfer }) => dataTransfer?.types.includes('Files');
/** Whether the pointer went out of the window, and not only from one element to the next. */
const isOutside = ({ relatedTarget, clientX: x, clientY: y }) => relatedTarget === null && (x <= 0 || y <= 0 || x >= innerWidth || y >= innerHeight);

/** A field that takes files itself, wherever on the page files are dropped otherwise. It hears `files` with a list of them. */
const takerOf = ({ target }) => target.closest?.('[data-takes-files]');

/** `over` hears every move, and `null` when it ends. `drop` gets the files with their event. Where files have a place only
 * now and then, `isFor` says whether it's now. A window that is open is above everything else, so the ghost is in it. */
export function dropping(over, drop, isFor = () => true) {
  let ghost;
  let taker;
  const at = (element) => {
    if (element === taker) return;
    taker?.classList.remove('is-over');
    taker = element;
    taker?.classList.add('is-over');
  };
  const end = () => {
    ghost?.remove();
    ghost = undefined;
    at(null);
    over(null);
  };
  addEventListener('dragover', (event) => {
    if (!isFiles(event)) return;
    event.preventDefault();
    at(takerOf(event));
    if (!taker && !isFor()) {
      event.dataTransfer.dropEffect = 'none';
      if (ghost) end();
      return;
    }
    if (!ghost) {
      ghost = document.createElement('div');
      ghost.className = 'ghost ghost-files';
      ghost.textContent = counted(words('file'), words('files'), event.dataTransfer.items.length || 1);
      (document.querySelector('dialog:modal, .build-icons:popover-open') ?? document.body).append(ghost);
    }
    follow(ghost, event);
    over(taker ? null : event);
  });
  addEventListener('dragleave', (event) => ghost && isOutside(event) && end());
  addEventListener('drop', (event) => {
    if (!isFiles(event)) return;
    event.preventDefault();
    const own = takerOf(event);
    if (own) own.dispatchEvent(new CustomEvent('files', { detail: [...event.dataTransfer.files] }));
    else if (isFor()) drop([...event.dataTransfer.files], event);
    end();
  });
  // No pointer moves while something is dragged. So it was let go somewhere else, or Escape was pressed.
  addEventListener('pointermove', () => ghost && end());
}
