// Only for the design page: it stands in for the server, so the parts can be tried. The parts
// themselves are in /dashboard/parts.js.
const toasts = document.querySelector('c-toasts');

// Links that lead nowhere yet stay where they are.
document.addEventListener('click', (event) => {
  if (event.target.closest('a[href="#"], a[href^="#page-"], .part-top + * a[href="#table"]')) event.preventDefault();
});
for (const form of document.querySelectorAll('form:not(.look, [method="dialog"])')) {
  form.addEventListener('submit', (event) => event.preventDefault());
}

// Language and colors at once, and the address remembers them.
const look = document.querySelector('.look');
look?.addEventListener('change', ({ target }) => {
  const query = new URLSearchParams(new FormData(look));
  if (target.name === 'language') {
    location.replace(`?${query}${location.hash}`);
    return;
  }
  history.replaceState(null, '', `?${query}${location.hash}`);
  document.documentElement.dataset.theme = target.value;
  for (const link of document.querySelectorAll('a[href^="/dev/design/"]')) link.search = query;
});

// States that HTML has no attribute for, or that would be in the way without scripts.
for (const box of document.querySelectorAll('[data-partly]')) box.indeterminate = true;

for (const button of document.querySelectorAll('[data-toast]')) {
  button.addEventListener('click', () => {
    const { toast, action, after } = button.dataset;
    toasts.show(toast, action && { label: action, run: () => toasts.show(after) });
  });
}

for (const button of document.querySelectorAll('.move')) {
  button.addEventListener('click', () => button.toggleAttribute('data-moved'));
}

// A change is shown in the page and in the history, and both follow the same press.
const places = (change) => document.querySelectorAll(`[data-change="${change}"]`);
const set = (element, undone) => {
  const { change } = element.dataset;
  for (const place of change ? places(change) : [element]) place.toggleAttribute('data-undone', undone);
};
const keep = (edit) => {
  // Kept text is ordinary text again. The history still has the change.
  const undone = edit.hasAttribute('data-undone');
  for (const gone of edit.querySelectorAll(undone ? 'ins' : 'del')) gone.remove();
  for (const text of edit.querySelectorAll('ins, del')) text.replaceWith(...text.childNodes);
  edit.querySelector('.edit-who').remove();
  edit.querySelector('.edit-end').remove();
  edit.classList.remove('edit');
  const review = edit.closest('.write')?.querySelector('[data-review]');
  if (!review) return;
  const left = edit.closest('.write').querySelectorAll('.edit').length;
  const title = review.querySelector('b');
  if (left === 1) title.textContent = title.dataset.left;
  if (left === 0) review.remove();
};
document.addEventListener('click', ({ target }) => {
  const button = target.closest('button');
  if (!button) return;
  const { undo, keep: kept, undoAll, keepAll } = button.dataset;
  const edits = () => button.closest('.write').querySelectorAll('.edit');
  if (undo !== undefined) {
    const element = button.closest('.edit, .entry');
    set(element, !element.hasAttribute('data-undone'));
  }
  if (kept !== undefined) keep(button.closest('.edit'));
  if (undoAll !== undefined) for (const edit of edits()) set(edit, true);
  if (keepAll !== undefined) for (const edit of edits()) keep(edit);
});
