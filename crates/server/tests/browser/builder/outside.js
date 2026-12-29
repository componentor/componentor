// The part of the drag trial that is outside the frame: where things are taken from, the ghost, and what is said aloud.
//
// The ghost is always here, above the frame. So it can go anywhere on the screen, and it never waits for an answer from
// the frame: it moves in the same event as the pointer. Only the line that shows where something lands comes from
// inside.
const START = 4;

/** `heard` gets everything that the frame says and that isn't about the ghost. */
export function dragging({ frame, ghost, live, heard = () => {} }) {
  let drag = null;
  const tell = (message) => frame.contentWindow.postMessage(message, '*');
  const inFrame = (x, y) => {
    const { left, top } = frame.getBoundingClientRect();
    return { x: x - left - frame.clientLeft, y: y - top - frame.clientTop };
  };

  function lift({ html, width, height, dx, dy }) {
    drag = { dx, dy };
    ghost.style.width = `${width}px`;
    ghost.style.height = `${height}px`;
    // What is in the ghost can come from an element of someone else, so it's as shut in as the page.
    const picture = document.createElement('iframe');
    picture.setAttribute('sandbox', '');
    picture.tabIndex = -1;
    picture.srcdoc = `<style>body{margin:0;font:16px sans-serif;overflow:hidden}</style>${html}`;
    ghost.replaceChildren(picture);
    ghost.hidden = false;
  }

  function follow(x, y) {
    ghost.style.transform = `translate(${x - drag.dx}px, ${y - drag.dy}px)`;
  }

  function end() {
    drag = null;
    ghost.hidden = true;
    ghost.replaceChildren();
  }

  /** Something that isn't on the page yet, and can be dragged there. */
  function source(item, { html, width = 240, height = 48 }) {
    let from = null;
    item.addEventListener('pointerdown', (event) => {
      if (event.button || !event.isPrimary) return;
      from = { x: event.clientX, y: event.clientY };
      // From now on the pointer is this element's, also above the frame, which would take it otherwise.
      item.setPointerCapture(event.pointerId);
    });
    item.addEventListener('pointermove', (event) => {
      if (!from) return;
      const { clientX: x, clientY: y } = event;
      if (!drag) {
        if (Math.hypot(x - from.x, y - from.y) < START) return;
        lift({ html, width, height, dx: 16, dy: 16 });
        tell({ do: 'new', html });
      }
      follow(x, y);
      tell({ do: 'over', ...inFrame(x, y) });
    });
    item.addEventListener('pointerup', () => {
      if (drag) tell({ do: 'drop' });
      from = null;
      end();
    });
    for (const name of ['pointercancel', 'lostpointercapture']) {
      item.addEventListener(name, () => {
        if (from && drag) cancel();
        from = null;
      });
    }
    // The same without dragging. The focus stays here, and the frame is told what was pressed: Firefox takes a moment to
    // move the focus into a frame, and loses the keys of that moment.
    item.addEventListener('keydown', (event) => {
      const by = { ArrowDown: 1, ArrowUp: -1 }[event.key];
      if (event.key === 'Enter' && !drag) {
        tell({ do: 'new', html, keys: true });
        lift({ html, width, height, dx: 0, dy: 0 });
      } else if (event.key === 'Enter' && !from) {
        tell({ do: 'drop' });
        end();
      } else if (by && drag && !from) tell({ do: 'step', by });
      else return;
      event.preventDefault();
    });
  }

  function cancel() {
    tell({ do: 'cancel' });
    end();
  }

  addEventListener('keydown', (event) => {
    if (event.key === 'Escape' && drag) cancel();
  });

  addEventListener('message', ({ source: from, data }) => {
    // The frame has no origin to compare, so this is what says who it is.
    if (from !== frame.contentWindow || typeof data?.say !== 'string') return;
    const { left, top } = frame.getBoundingClientRect();
    const [x, y] = [Number(data.x) + left + frame.clientLeft, Number(data.y) + top + frame.clientTop];
    if (data.say === 'lifted') {
      lift(data);
      follow(x, y);
    } else if (data.say === 'moved' && drag) follow(x, y);
    else if (data.say === 'ended') end();
    else if (data.say === 'aloud') live.textContent = String(data.text).slice(0, 200);
    heard(data);
  });

  return { source };
}
