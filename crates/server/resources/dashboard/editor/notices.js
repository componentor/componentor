// Something that somebody is told about the entry, above it, until it's no longer true or they have read it.

/** Say it in `root`, which has the template and the place for it. `kind` names it, `quote` is what somebody else wrote, `link`
 * leads to the history, and `closed` hears that it was read. What is a `problem` goes away by itself. */
export function notice(root, { title, text, quote, link, kind, closed, problem = false }) {
  const all = root.querySelector('template[data-notice-line]').content.firstElementChild.cloneNode(true);
  all.dataset.notice = kind;
  all.classList.toggle('notice-danger', problem);
  all.querySelector('b').textContent = title ?? '';
  all.querySelector('p').textContent = text;
  const said = all.querySelector('blockquote');
  if (quote === undefined) said.remove();
  else said.textContent = quote;
  if (!link) all.querySelector('a').remove();
  const close = all.querySelector('button');
  if (problem) close.remove();
  else {
    close.addEventListener('click', () => {
      all.remove();
      closed?.();
    });
  }
  root.querySelector('[data-notices]').append(all);
  return all;
}
