// Moving a picture with a mouse or a finger, and dropping files in the text. What is dragged follows the pointer, and a line
// shows where it lands.
import { follow } from '../ghost.js';
import { $ } from '../media/common.js';
import { dropping } from '../media/drop.js';
import { pressing } from '../pressing.js';

/** How far from the edges of the window the page begins to scroll, and how fast. */
const [TOP, BOTTOM, SPEED] = [110, 60, 9];
/** How far the pointer goes before a press is a drag. */
const NEAR = 5;

/** How a picture looks now, as an element of its own. */
export function copyOfShot(figure) {
  const shot = $('.picture-shot :is(img, canvas)', figure);
  const copy = shot?.cloneNode();
  if (copy instanceof HTMLCanvasElement) copy.getContext('2d').drawImage(shot, 0, 0);
  copy?.removeAttribute('data-moving');
  if (copy?.dataset.still) copy.src = copy.dataset.still;
  return copy;
}

export class Dragging {
  constructor(pictures) {
    this.pictures = pictures;
    this.text = pictures.editor.text;
    this.line = Object.assign(document.createElement('div'), { className: 'drop-line' });
    // A picture is dragged by itself with a mouse, and by its handle with a finger, so that a page can still be scrolled.
    this.text.addEventListener('pointerdown', (event) => {
      const figure = event.target.closest('[data-picture]');
      const isHandle = event.target.closest('[data-grip]') || (event.pointerType === 'mouse' && event.target.closest('.picture-shot') && !event.target.closest('button'));
      if (!event.button && figure && isHandle && figure.dataset.state !== 'empty') this.begin(event, figure);
    });
    // The browser's own way of dragging pictures would be in the way.
    pictures.editor.addEventListener('dragstart', (event) => event.target.closest?.('[data-picture]') && event.preventDefault());
    dropping((event) => this.over(event), (files, event) => pictures.drop(files, this.under(event)));
  }

  /** The element of the text that comes after a height in the window, or nothing for the end. */
  after(y) {
    return [...this.text.children].filter((one) => !one.matches('.is-moving')).find((one) => {
      const { top, height } = one.getBoundingClientRect();
      return y < top + height / 2;
    }) ?? null;
  }

  /** Where files would land: in a place that is empty, or before a line. */
  under(event) {
    const figure = event.target.closest?.('[data-picture][data-state="empty"]');
    if (figure) return { figure, place: this.pictures.places.get(figure) };
    const element = this.after(event.clientY);
    return { element, before: this.lineOf(element) };
  }

  /** The first line in an element of the text. */
  lineOf(element) {
    if (!element) return null;
    const { dataset } = element.matches('[data-block], [data-raw], [data-picture]') ? element : $('[data-block], [data-raw]', element);
    return dataset.block ?? dataset.raw ?? dataset.picture;
  }

  over(event) {
    for (const one of this.pictures.editor.querySelectorAll('.picture.is-over')) one.classList.remove('is-over');
    if (!event || !this.pictures.mayUpload) {
      this.line.remove();
      return;
    }
    const { figure, element } = this.under(event);
    figure?.classList.add('is-over');
    if (figure) this.line.remove();
    else this.showLine(element);
  }

  /** In the middle of the space between two elements. */
  showLine(element) {
    const frame = this.text.parentElement;
    if (!this.line.isConnected) frame.append(this.line);
    const all = [...this.text.children];
    const before = element ? all[all.indexOf(element) - 1] : all.at(-1);
    const { top } = frame.getBoundingClientRect();
    const [above, below] = [before?.getBoundingClientRect().bottom, element?.getBoundingClientRect().top];
    this.line.style.top = `${((above ?? below - 16) + (below ?? above + 24)) / 2 - top}px`;
  }

  begin(down, figure) {
    const place = this.pictures.places.get(figure);
    let ghost;
    let at = down;
    const show = () => {
      follow(ghost, at);
      this.showLine(this.after(at.clientY));
    };
    const scroll = () => {
      if (!ghost) return;
      const by = at.clientY < TOP ? -SPEED : at.clientY > innerHeight - BOTTOM ? SPEED : 0;
      if (by) {
        scrollBy({ top: by, behavior: 'instant' });
        show();
      }
      requestAnimationFrame(scroll);
    };
    const move = (event) => {
      if (event.pointerId !== down.pointerId) return;
      // It was let go where nobody could hear it.
      if (!event.buttons) {
        end(false);
        return;
      }
      at = event;
      if (!ghost) {
        if (Math.hypot(at.clientX - down.clientX, at.clientY - down.clientY) < NEAR) return;
        ghost = Object.assign(document.createElement('div'), { className: 'ghost' });
        const shot = copyOfShot(figure);
        if (shot) ghost.append(shot);
        else {
          ghost.classList.add('ghost-files');
          ghost.textContent = figure.dataset.name;
        }
        document.body.append(ghost);
        document.documentElement.classList.add('is-dragging');
        figure.classList.add('is-moving');
        pressing.letUp();
        requestAnimationFrame(scroll);
      }
      show();
    };
    const stop = new AbortController();
    const end = (isDropped) => {
      stop.abort();
      if (!ghost) return;
      const before = this.lineOf(this.after(at.clientY));
      ghost.remove();
      ghost = null;
      this.line.remove();
      document.documentElement.classList.remove('is-dragging');
      figure.classList.remove('is-moving');
      // It can have been taken away by someone else meanwhile.
      if (isDropped && place.isThere) this.pictures.moveTo(place, before);
      if (figure.isConnected) figure.focus({ preventScroll: true });
    };
    const { signal } = stop;
    addEventListener('pointermove', move, { signal });
    addEventListener('pointerup', (event) => event.pointerId === down.pointerId && end(true), { signal });
    addEventListener('pointercancel', (event) => event.pointerId === down.pointerId && end(false), { signal });
    addEventListener('keydown', (event) => {
      if (event.key !== 'Escape' || !ghost) return;
      event.preventDefault();
      event.stopPropagation();
      end(false);
    }, { signal, capture: true });
  }
}
