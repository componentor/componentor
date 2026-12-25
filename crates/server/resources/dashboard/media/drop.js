// Dragging files over the window. Our own ghost says how many there are, because the browser's is different everywhere.
import { counted, words } from './common.js';

const isFiles = ({ dataTransfer }) => dataTransfer?.types.includes('Files');
/** Whether the pointer went out of the window, and not only from one element to the next. */
const isOutside = ({ relatedTarget, clientX: x, clientY: y }) => relatedTarget === null && (x <= 0 || y <= 0 || x >= innerWidth || y >= innerHeight);

/** `over` hears every move, and `null` when it ends. `drop` gets the files with their event. */
export function dropping(over, drop) {
  let ghost;
  const end = () => {
    ghost?.remove();
    ghost = undefined;
    over(null);
  };
  addEventListener('dragover', (event) => {
    if (!isFiles(event)) return;
    event.preventDefault();
    if (!ghost) {
      ghost = document.createElement('div');
      ghost.className = 'ghost ghost-files';
      ghost.textContent = counted(words('file'), words('files'), event.dataTransfer.items.length || 1);
      document.body.append(ghost);
    }
    ghost.style.transform = `translate(${event.clientX + 14}px, ${event.clientY + 14}px)`;
    over(event);
  });
  addEventListener('dragleave', (event) => ghost && isOutside(event) && end());
  addEventListener('drop', (event) => {
    if (!isFiles(event)) return;
    event.preventDefault();
    drop([...event.dataTransfer.files], event);
    end();
  });
  // No pointer moves while something is dragged. So it was let go somewhere else, or Escape was pressed.
  addEventListener('pointermove', () => ghost && end());
}
