// Only for the design of the library: it stands in for the server, so everything can be tried. A file that someone
// chooses is drawn here in the page, and is never sent anywhere. The list of uploads, dropping files and stopping what
// moves are the real ones.
import { $, $$, counted, drawn, toast, words } from '/dashboard/media/common.js';
import { dropping } from '/dashboard/media/drop.js';
import '/dashboard/media/moving.js';
import { Uploads } from '/dashboard/media/uploads.js';

const more = $('[data-more-words]')?.dataset ?? {};
const copy = (shot) => {
  const twin = shot.cloneNode(true);
  if (shot instanceof HTMLCanvasElement) twin.getContext('2d').drawImage(shot, 0, 0);
  return twin;
};

/** Pretends to send something: `step` gets each percent. Returns what stops it. */
const send = (step, done) => {
  let percent = 0;
  const timer = setInterval(() => {
    percent = Math.min(100, percent + 4);
    step(percent);
    if (percent === 100) {
      clearInterval(timer);
      done();
    }
  }, 90);
  return () => clearInterval(timer);
};

// Searching, in the library and in the dialog.
const search = (within, matches = () => true) => {
  const field = $('[data-search]', within);
  const show = () => {
    const text = field.value.trim().toLowerCase();
    const tiles = $$('[data-tile]', within);
    for (const tile of tiles) tile.hidden = !(tile.dataset.words ?? tile.textContent).toLowerCase().includes(text) || !matches(tile);
    $('[data-none]', within).hidden = tiles.some((tile) => !tile.hidden);
  };
  field.addEventListener('input', show);
  field.addEventListener('keydown', (event) => event.key === 'Enter' && event.preventDefault());
  return show;
};

/* The library */
const library = $('[data-library-page]');
if (library) {
  const list = $('c-list', library);

  let shown = 'all';
  const by = $('[data-by]', library);
  const show = search(list, (tile) => (shown === 'all' || 'undescribed' in tile.dataset) && (!by.value || $(`.by-${by.value}`, tile)));
  by.addEventListener('change', show);
  for (const tab of $$('[data-show]', library)) {
    const open = () => {
      shown = tab.dataset.show;
      for (const other of $$('[data-show]', library)) other.toggleAttribute('aria-current', false);
      tab.setAttribute('aria-current', 'page');
      show();
    };
    tab.addEventListener('click', (event) => {
      event.preventDefault();
      open();
    });
    if (location.hash === `#${tab.dataset.show}`) open();
  }

  const tile = (row, name) => {
    const made = $('[data-new-tile]').content.cloneNode(true).firstElementChild;
    const shot = $('canvas, img', row);
    if (shot) $('.tile-view', made).append(shot);
    $('b', made).textContent = name;
    made.dataset.words = name;
    $('.check', made).ariaLabel = name;
    made.classList.add('is-new');
    $('.tile-drop', list).after(made);
    list.hidden = false;
    $('.drop-area')?.remove();
    show();
  };
  const uploads = new Uploads({
    // One at a time, so that every state can be seen.
    atOnce: 1,
    send: (file, tell, signal) => new Promise((done) => {
      let stop = send((percent) => tell('sending', percent / 100), () => {
        tell('making');
        const wait = setTimeout(() => done({ picture: { name: file.name.replace(/\.\w+$/, '') } }), 900);
        stop = () => clearTimeout(wait);
      });
      signal.addEventListener('abort', () => stop());
    }),
    arrived: ({ name }, row) => tile(row, name),
  });
  for (const field of $$('[data-files="library"]')) {
    field.addEventListener('change', () => {
      uploads.take([...field.files]);
      field.value = '';
    });
  }
  for (const button of $$('[data-pick]')) {
    button.addEventListener('click', () => $(`[data-from="${button.dataset.pick}"]`).click());
  }
  const curtain = $('[data-drop-window]');
  dropping((event) => (curtain.hidden = !event), (files) => uploads.take(files));

  // Several to the trash at once. Pages that use them are named first.
  const ask = $('#trash-many');
  const chosen = () => $$('.tile:has([data-row]:checked)', list);
  const toTrash = () => {
    const gone = chosen().map((one) => [one, one.nextSibling]);
    for (const [one] of gone) one.remove();
    $('form', list).reset();
    toast(counted(words('trashedOne'), words('trashed'), gone.length), () => {
      for (const [one, before] of gone.toReversed()) $('[data-tiles]').insertBefore(one, before);
      toast(words('restored'));
    });
  };
  $('[data-trash-chosen]').addEventListener('click', () => {
    const pages = [...new Set(chosen().flatMap((one) => (one.dataset.used ? one.dataset.used.split('|') : [])))];
    if (!pages.length) {
      toTrash();
      return;
    }
    $('[data-used-by]').replaceChildren(...pages.map((page) => {
      const item = document.createElement('li');
      item.textContent = page;
      return item;
    }));
    ask.returnValue = '';
    ask.showModal();
  });
  ask.addEventListener('close', () => ask.returnValue === 'trash' && toTrash());
}

/* One picture, and the trash */
document.addEventListener('click', ({ target }) => {
  const button = target.closest('button');
  if (!button) return;
  const { said } = button.dataset;
  if ('keepPicture' in button.dataset) button.closest('.notice').remove();
  if ('restore' in button.dataset) {
    const row = button.closest('li');
    const rest = $$('[data-trash] li').filter((other) => other !== row);
    row.remove();
    $('[data-trash-count]').textContent = rest.length;
    $('[data-trash]').hidden = !rest.length;
    $('[data-trash-empty]').hidden = rest.length > 0;
    $('[data-restore]', rest[0] ?? document)?.focus();
    toast(said);
  }
});
$('#empty-trash')?.addEventListener('close', ({ target }) => {
  if (target.returnValue !== 'empty') return;
  $('[data-trash]').hidden = true;
  $('[data-trash-empty]').hidden = false;
  $('[data-trash-count]').textContent = 0;
});
for (const dialog of $$('#trash, #replace')) {
  dialog.addEventListener('close', () => {
    const answer = $('[data-toast-after]', dialog);
    if (dialog.returnValue !== answer.value) return;
    if (dialog.id === 'replace') {
      const shot = $('canvas', dialog);
      $('.look-view').replaceChildren(copy(shot));
    }
    toast(answer.dataset.toastAfter);
    dialog.returnValue = '';
  });
}
for (const button of $$('#replace [data-use]')) button.disabled = true;
$('[data-files="version"]')?.addEventListener('change', async ({ target }) => {
  const shot = target.files[0] && await drawn(target.files[0], 1600);
  if (!shot) return;
  const place = target.closest('.tile-new');
  $('canvas', place)?.remove();
  place.prepend(shot);
  $('#replace [data-use]').disabled = false;
});

/* A picture in a page */
const blocks = $('[data-blocks]');
const picker = $('#picker');
const template = $('[data-empty-picture]');
let picking;

if (picker) {
  const chosen = () => $('[name="picture"]:checked', picker);
  search(picker);
  picker.addEventListener('change', () => ($('[data-use]', picker).disabled = !chosen()));
  picker.addEventListener('dblclick', ({ target }) => target.closest('.tile') && $('[data-use]', picker).click());
  picker.addEventListener('close', () => {
    if (picker.returnValue !== 'use' || !chosen()) return;
    const image = $('img', chosen().closest('.tile')).cloneNode();
    image.src = image.src.replace('-480', '-1200');
    image.alt = chosen().dataset.description;
    place(picking, image, image.alt);
    chosen().checked = false;
    $('[data-use]', picker).disabled = true;
    picker.returnValue = '';
  });
  $('[data-files="picker"]').addEventListener('change', ({ target }) => {
    const [file] = target.files;
    target.value = '';
    picker.close();
    if (file) upload(picking, file);
  });
}

const select = (figure) => {
  for (const other of $$('.picture[data-selected]')) if (other !== figure && !other.closest('[data-states]')) other.toggleAttribute('data-selected', false);
  figure?.toggleAttribute('data-selected', true);
};
const describedAs = (figure) => $('[data-description]', figure)?.value.trim();
const isMissing = (figure) => figure.dataset.state === 'placed' && !describedAs(figure) && !$('[data-decoration]', figure)?.checked;
/** Everything that says whether a picture has a description follows from here. */
const update = (figure) => {
  const text = describedAs(figure);
  $('.over-missing', figure).hidden = !isMissing(figure);
  figure.ariaLabel = text ? `${figure.dataset.name}: ${text}` : figure.dataset.name;
  const shot = $('.picture-shot img', figure);
  if (shot) shot.alt = text ?? '';
  const counter = $('[data-next-missing]');
  if (counter) {
    const missing = $$('.picture', $('[data-post]')).filter(isMissing).length;
    counter.textContent = missing ? counted(counter.dataset.one, counter.dataset.many, missing) : counter.dataset.none;
    counter.disabled = !missing;
  }
  if (figure.matches('.is-main')) {
    const main = $('.picture-shot :is(img, canvas)', figure);
    $('[data-shared]')?.replaceChildren(...(main ? [copy(main)] : []));
  }
};
const show = (figure, shot) => {
  const view = $('.picture-view', figure);
  view.classList.toggle('is-drawing', Boolean(shot.src?.endsWith('.svg')));
  $$('.ways-in, .ways-close, .over-stop', view).forEach((part) => part.remove());
  let frame = $('.picture-shot', view);
  if (!frame) {
    frame = document.createElement('div');
    frame.className = 'picture-shot';
    view.prepend(frame);
  }
  frame.replaceChildren(shot);
};
function place(figure, shot, description = '') {
  show(figure, shot);
  figure.dataset.state = 'placed';
  $('[data-strip]', figure).hidden = true;
  $('[data-description]', figure).value = description;
  update(figure);
  select(figure);
  figure.focus();
}
async function upload(figure, file) {
  const shot = await drawn(file, 1600);
  if (!shot) return;
  show(figure, shot);
  figure.dataset.state = 'uploading';
  const strip = $('[data-strip]', figure);
  strip.hidden = false;
  const kept = describedAs(figure);
  figure.stop = send((percent) => {
    $('.bar', strip).value = percent;
    $('[data-percent]', strip).textContent = `${percent} %`;
  }, () => place(figure, shot, kept));
}
const emptyPicture = (after) => {
  const figure = template.content.cloneNode(true).firstElementChild;
  if (after?.parentElement === blocks) after.after(figure);
  else blocks.append(figure);
  return figure;
};
const remove = (figure) => {
  figure.stop?.();
  if (!template || figure.closest('[data-states]')) return;
  if (figure.matches('.is-main')) {
    const fresh = $('[data-empty-main]').content.cloneNode(true).firstElementChild;
    figure.replaceWith(fresh);
    update(fresh);
    fresh.focus();
    if (figure.dataset.state === 'placed') {
      toast(more.pictureRemoved, () => {
        fresh.replaceWith(figure);
        update(figure);
      });
    }
    return;
  }
  const [parent, before] = [figure.parentElement, figure.nextSibling];
  const { state } = figure.dataset;
  (figure.previousElementSibling ?? $('[data-add-picture]')).focus?.();
  figure.remove();
  update($('.picture'));
  if (state === 'placed') {
    toast(more.pictureRemoved, () => {
      parent.insertBefore(figure, before);
      update(figure);
      figure.focus();
    });
  }
};

document.addEventListener('focusin', ({ target }) => select(target.closest('.picture')));
document.addEventListener('pointerdown', ({ target }) => {
  if (!target.closest('.picture, dialog')) select(null);
});
document.addEventListener('input', ({ target }) => {
  const figure = target.closest('.picture');
  if (figure) update(figure);
});
document.addEventListener('click', ({ target }) => {
  const figure = target.closest('.picture');
  const button = target.closest('button');
  if (!figure || !button) return;
  const { dataset } = button;
  if ('library' in dataset) {
    picking = figure;
    picker.showModal();
  }
  if ('remove' in dataset) remove(figure);
  if (dataset.wide) {
    figure.classList.toggle('is-wide', dataset.wide === 'yes');
    for (const other of $$('[data-wide]', figure)) other.ariaPressed = String(other === button);
  }
  if ('describe' in dataset) {
    const panel = $('.picture-describe', figure);
    const open = button.matches('.over-missing') || panel.hidden;
    panel.hidden = !open;
    $('.picture-tools [data-describe]', figure).ariaExpanded = String(open);
    if (open) $('textarea', panel).focus();
  }
  if ('caption' in dataset) {
    $('figcaption', figure).hidden = false;
    $('figcaption textarea', figure).focus();
  }
});
document.addEventListener('focusout', ({ target }) => {
  if (target.matches('[data-caption-text]') && !target.value.trim() && !target.closest('[data-states]')) target.parentElement.hidden = true;
});
document.addEventListener('change', ({ target }) => {
  if (target.dataset.files !== 'element') return;
  const [file] = target.files;
  if (file) upload(target.closest('.picture'), file);
});
document.addEventListener('keydown', (event) => {
  const { target, key } = event;
  if (target.matches('.picture') && (key === 'Delete' || key === 'Backspace')) {
    event.preventDefault();
    remove(target);
  }
  if (target.matches('.picture') && key === 'Enter') $('.picture-tools button', target)?.focus();
  // A picture moves past one element at a time.
  if (target.matches('[data-grip]') && (key === 'ArrowUp' || key === 'ArrowDown')) {
    event.preventDefault();
    const figure = target.closest('.picture');
    if (figure.parentElement !== blocks) return;
    const other = key === 'ArrowUp' ? figure.previousElementSibling : figure.nextElementSibling;
    if (!other || other.matches('h1')) return;
    if (key === 'ArrowUp') other.before(figure);
    else other.after(figure);
    target.focus();
    figure.scrollIntoView({ block: 'nearest' });
    $('[data-announce]').textContent = '';
    requestAnimationFrame(() => ($('[data-announce]').textContent = $('[data-announce]').dataset.moved));
  }
  // Arrows go between the tools, as in every toolbar.
  const bar = target.closest?.('.picture-tools');
  if (bar && (key === 'ArrowLeft' || key === 'ArrowRight')) {
    event.preventDefault();
    const tools = $$('button', bar);
    tools.at((tools.indexOf(target) + (key === 'ArrowRight' ? 1 : -1)) % tools.length).focus();
  }
});

/** The place between two elements that is nearest to a height in the window. The title stays first. */
const gap = (y) => [...blocks.children].filter((one) => !one.matches('h1, .drop-line, .is-moving'))
  .find((one) => { const box = one.getBoundingClientRect(); return y < box.top + box.height / 2; }) ?? null;
const line = document.createElement('div');
line.className = 'drop-line';
const showLine = (before) => {
  if (line.isConnected && line.nextElementSibling === before) return;
  blocks.insertBefore(line, before);
  // In the middle of the space between the two.
  const top = blocks.getBoundingClientRect().top;
  const above = line.previousElementSibling?.getBoundingClientRect().bottom ?? top;
  const below = before?.getBoundingClientRect().top ?? above + 24;
  line.style.top = `${(above + below) / 2 - top}px`;
};

if (blocks) {
  // A picture is dragged by itself with a mouse, and by its handle with a finger, so that a page can still be scrolled.
  blocks.addEventListener('pointerdown', (down) => {
    const figure = down.target.closest('.picture');
    const grip = down.target.closest('[data-grip]');
    const shot = down.target.closest('.picture-shot');
    if (down.button || !figure || figure.dataset.state !== 'placed' || !(grip || (shot && down.pointerType === 'mouse'))) return;
    let ghost;
    let scroll = 0;
    let at = down;
    const place = () => {
      ghost.style.transform = `translate(${at.clientX + 14}px, ${at.clientY + 14}px)`;
      showLine(gap(at.clientY));
    };
    const along = () => {
      if (!ghost) return;
      scroll = at.clientY < 110 ? -9 : at.clientY > innerHeight - 60 ? 9 : 0;
      if (scroll) {
        scrollBy({ top: scroll, behavior: 'instant' });
        place();
      }
      requestAnimationFrame(along);
    };
    const move = (event) => {
      if (event.pointerId !== down.pointerId) return;
      at = event;
      if (!ghost) {
        if (Math.hypot(at.clientX - down.clientX, at.clientY - down.clientY) < 5) return;
        ghost = document.createElement('div');
        ghost.className = 'ghost';
        ghost.append(copy($('.picture-shot :is(img, canvas)', figure)));
        document.body.append(ghost);
        document.documentElement.classList.add('is-dragging');
        figure.classList.add('is-moving');
        requestAnimationFrame(along);
      }
      place();
    };
    const end = (drop) => {
      removeEventListener('pointermove', move);
      removeEventListener('pointerup', up);
      removeEventListener('pointercancel', cancel);
      removeEventListener('keydown', key);
      if (!ghost) return;
      if (drop) line.replaceWith(figure);
      line.remove();
      ghost.remove();
      ghost = undefined;
      document.documentElement.classList.remove('is-dragging');
      figure.classList.remove('is-moving');
      figure.focus({ preventScroll: true });
      select(figure);
    };
    const up = (event) => event.pointerId === down.pointerId && end(true);
    const cancel = () => end(false);
    const key = (event) => event.key === 'Escape' && end(false);
    addEventListener('pointermove', move);
    addEventListener('pointerup', up);
    addEventListener('pointercancel', cancel);
    addEventListener('keydown', key);
  });
  // The browser's own way of dragging pictures would be in the way.
  blocks.addEventListener('dragstart', (event) => event.preventDefault());

  const last = () => $('.picture[data-selected]', blocks) ?? blocks.lastElementChild;
  $('[data-add-picture]').addEventListener('pointerdown', (event) => event.preventDefault());
  $('[data-add-picture]').addEventListener('click', () => {
    const figure = emptyPicture(last());
    figure.scrollIntoView({ block: 'center' });
    figure.focus({ preventScroll: true });
  });
  document.addEventListener('paste', (event) => {
    const files = [...event.clipboardData.files].filter(({ type }) => type.startsWith('image/'));
    if (!files.length) return;
    event.preventDefault();
    const here = $('.picture[data-selected][data-state="empty"]', blocks);
    files.forEach((file, index) => upload(index === 0 && here ? here : emptyPicture(last()), file));
  });
  const emptyUnder = (event) => event.target.closest?.('.picture[data-state="empty"]');
  dropping((event) => {
    for (const one of $$('.picture.is-over')) one.classList.remove('is-over');
    if (!event) line.remove();
    else if (emptyUnder(event)) {
      line.remove();
      emptyUnder(event).classList.add('is-over');
    } else showLine(gap(event.clientY));
  }, ([first, ...rest], event) => {
    let figure = emptyUnder(event);
    if (!figure) {
      figure = template.content.cloneNode(true).firstElementChild;
      blocks.insertBefore(figure, gap(event.clientY));
    }
    upload(figure, first);
    for (const file of rest) {
      const next = emptyPicture(figure);
      upload(next, file);
      figure = next;
    }
  });
}

/* Before publishing */
const reminder = $('#reminder');
if (reminder) {
  const rows = $('[data-reminders]');
  const button = $('[value="publish"]', reminder);
  const missing = () => $$('.picture', $('[data-post]')).filter(isMissing);
  $('[data-publish]').addEventListener('click', () => {
    const pictures = missing();
    if (!pictures.length) {
      toast(more.published);
      return;
    }
    const title = $('h2', reminder);
    title.textContent = counted(title.dataset.one, title.dataset.many, pictures.length);
    const answer = () => (button.textContent = missing().length ? button.dataset.without : button.dataset.with);
    rows.replaceChildren(...pictures.map((figure) => {
      const row = $('[data-reminder]').content.cloneNode(true).firstElementChild;
      $('.tile-view', row).append(copy($('.picture-shot :is(img, canvas)', figure)));
      const [text, decoration] = [$('textarea', row), $('.check', row)];
      // The same description, in two places.
      text.addEventListener('input', () => {
        $('[data-description]', figure).value = text.value;
        update(figure);
        answer();
      });
      decoration.addEventListener('change', () => {
        $('[data-decoration]', figure).checked = decoration.checked;
        update(figure);
        answer();
      });
      return row;
    }));
    answer();
    reminder.returnValue = '';
    reminder.showModal();
  });
  reminder.addEventListener('close', () => reminder.returnValue === 'publish' && toast(more.published));
  $('[data-next-missing]').addEventListener('click', () => {
    const [figure] = missing();
    figure.scrollIntoView({ block: 'center' });
    $('.over-missing', figure).click();
  });
}
